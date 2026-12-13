use std::time::Duration;

use clap::{CommandFactory, Parser};
use zestbay_ctl::CallError;

mod cli;
mod print;
mod request;

use cli::{Cli, Command};
use print::{empty_note, print_human};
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
