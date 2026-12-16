use std::time::Duration;

use clap::{CommandFactory, Parser};
use zestbay_ctl::CallError;

mod cli;
mod print;
mod request;

use cli::{Cli, Command};
use print::{empty_note, print_event, print_human};
use request::request_for;

fn wait_until_restarted(path: &std::path::Path) -> bool {
    let started = std::time::Instant::now();
    while zestbay_ctl::is_running(path) {
        if started.elapsed() > Duration::from_secs(15) {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    while started.elapsed() < Duration::from_secs(30) {
        if zestbay_ctl::is_running(path) {
            println!("ZestBay is back");
            return true;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    false
}

fn follow(path: &std::path::Path, request: &zestbay_ctl::Request, json: bool) -> ! {
    let mut last: Option<serde_json::Value> = None;
    loop {
        match zestbay_ctl::call(path, request, Duration::from_secs(5)) {
            Ok(reply) if reply.ok => {
                let value = reply.data["param"]["value"].clone();
                if last.as_ref() != Some(&value) {
                    if json {
                        println!("{}", serde_json::to_string(&reply.data).unwrap_or_default());
                    } else {
                        print_human(request, &reply.data);
                    }
                    last = Some(value);
                }
            }
            Ok(reply) => {
                eprintln!("zbctl: {}", reply.error.unwrap_or_else(|| "ZestBay refused the command".into()));
                std::process::exit(1);
            }
            Err(e @ CallError::NotRunning(_)) => {
                eprintln!("zbctl: {e}");
                std::process::exit(3);
            }
            Err(e) => {
                eprintln!("zbctl: {e}");
                std::process::exit(1);
            }
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn watch(path: &std::path::Path, events: &[String], json: bool) -> ! {
    let mut watch = match zestbay_ctl::ext::Watch::open(path, events) {
        Ok(w) => w,
        Err(e @ CallError::NotRunning(_)) => {
            eprintln!("zbctl: {e}");
            eprintln!("zbctl: looked for {}", path.display());
            std::process::exit(3);
        }
        Err(e) => {
            eprintln!("zbctl: {e}");
            std::process::exit(1);
        }
    };
    loop {
        match watch.next_event() {
            Ok(event) if json => println!("{}", serde_json::to_string(&event).unwrap_or_default()),
            Ok(event) => print_event(&event),
            Err(e) => {
                eprintln!("zbctl: {e}");
                std::process::exit(1);
            }
        }
    }
}

fn call_or_exit(path: &std::path::Path, request: &zestbay_ctl::Request) -> serde_json::Value {
    match zestbay_ctl::call(path, request, Duration::from_secs(25)) {
        Ok(reply) if reply.ok => reply.data,
        Ok(reply) => {
            eprintln!("zbctl: {}", reply.error.unwrap_or_else(|| "ZestBay refused the command".into()));
            std::process::exit(1);
        }
        Err(e @ CallError::NotRunning(_)) => {
            eprintln!("zbctl: {e}");
            eprintln!("zbctl: looked for {}", path.display());
            std::process::exit(3);
        }
        Err(e) => {
            eprintln!("zbctl: {e}");
            std::process::exit(1);
        }
    }
}

fn wait_for_market(path: &std::path::Path, request: &zestbay_ctl::Request, json: bool) -> ! {
    use zestbay_ctl::Request;
    let installing = match request {
        Request::ExtensionInstall { extension } => Some(extension.clone()),
        _ => None,
    };
    let query = match request {
        Request::ExtensionMarket { query, .. } => query.clone(),
        _ => None,
    };
    let mut data = call_or_exit(path, request);
    let poll = Request::ExtensionMarket { query, refresh: false };
    let started = std::time::Instant::now();
    loop {
        if installing.is_some() || data["state"] == "loading" {
            data = call_or_exit(path, &poll);
        }
        let busy = !data["busy"].is_null() || data["state"] == "loading";
        if !busy || started.elapsed() > Duration::from_secs(120) {
            break;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    if json {
        println!("{}", serde_json::to_string_pretty(&data).unwrap_or_default());
    }
    if let Some(id) = installing {
        let last = &data["last"];
        if last["id"].as_str() != Some(id.as_str()) || !data["busy"].is_null() {
            eprintln!("zbctl: {id} is still installing; check zbctl ext later");
            std::process::exit(1);
        }
        if !json {
            print_human(request, &data);
        }
        std::process::exit(if last["ok"].as_bool() == Some(true) { 0 } else { 1 });
    }
    if data["state"] == "failed" {
        eprintln!("zbctl: {}", data["error"].as_str().unwrap_or("could not load the extension list"));
        std::process::exit(1);
    }
    if !json {
        print_human(request, &data);
        if let Some(note) = empty_note(request, &data) {
            println!("{note}");
        }
    }
    std::process::exit(0);
}

fn main() {
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
    }
    let cli = Cli::parse();
    if let Command::Completions { shell } = cli.command {
        clap_complete::generate(shell, &mut Cli::command(), "zbctl", &mut std::io::stdout());
        return;
    }
    let path = zestbay_ctl::resolve_socket(cli.socket.as_deref(), cli.config_dir.as_deref());
    let json = cli.json;
    let wait_for_restart = matches!(cli.command, Command::Restart { no_wait: false });
    let following = matches!(cli.command, Command::Param { follow: true, .. });
    let request = match request_for(cli.command) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("zbctl: {e}");
            std::process::exit(2);
        }
    };
    if following {
        follow(&path, &request, json);
    }
    if let zestbay_ctl::Request::Subscribe { events } = &request {
        watch(&path, events, json);
    }
    if matches!(request, zestbay_ctl::Request::ExtensionMarket { .. } | zestbay_ctl::Request::ExtensionInstall { .. }) {
        wait_for_market(&path, &request, json);
    }
    match zestbay_ctl::call(&path, &request, Duration::from_secs(25)) {
        Ok(reply) if reply.ok => {
            if json {
                println!("{}", serde_json::to_string_pretty(&reply.data).unwrap_or_default());
            } else {
                print_human(&request, &reply.data);
                if let Some(note) = empty_note(&request, &reply.data) {
                    println!("{note}");
                }
            }
            if wait_for_restart && !wait_until_restarted(&path) {
                eprintln!("zbctl: ZestBay did not come back within 30 seconds; check its log");
                std::process::exit(1);
            }
        }
        Ok(reply) => {
            eprintln!("zbctl: {}", reply.error.unwrap_or_else(|| "ZestBay refused the command".into()));
            std::process::exit(1);
        }
        Err(e @ CallError::NotRunning(_)) => {
            eprintln!("zbctl: {e}");
            eprintln!("zbctl: looked for {}", path.display());
            std::process::exit(3);
        }
        Err(e) => {
            eprintln!("zbctl: {e}");
            std::process::exit(1);
        }
    }
}
