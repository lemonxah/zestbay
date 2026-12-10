use super::*;

fn level_only(data: &Value) -> String {
    let mut text = pct(f(data, "volume").unwrap_or(0.0));
    if let Some(db) = f(data, "db") {
        text = format!("{text} ({} dB)", num(db));
    }
    if b(data, "muted") {
        text = format!("{text}, muted");
    }
    text
}

fn level_text(data: &Value) -> String {
    let param = s(data, "param");
    format!(
        "{}{}{}: {}",
        s(data, "node"),
        if b(data, "hw") { " (hardware)" } else { "" },
        if param.is_empty() { String::new() } else { format!(" [{param}]") },
        level_only(data)
    )
}

fn look_text(v: &Value) -> String {
    let letter = match s(v, "letter").as_str() {
        "" => String::new(),
        "auto" => ", first letter".to_string(),
        l => format!(", letter {l}"),
    };
    format!("{} {}{}", s(v, "color"), s(v, "style"), letter)
}

pub(super) fn level(data: &Value) {
    println!("{}", level_text(data));
}

pub(super) fn mute(data: &Value) {
    println!(
        "{}{}: {}",
        s(data, "node"),
        if b(data, "hw") { " (hardware)" } else { "" },
        if b(data, "muted") { "muted" } else { "unmuted" }
    );
}

pub(super) fn master_target(data: &Value) {
    let node = s(data, "node");
    let state = if f(data, "volume").is_some() { format!(" ({})", level_only(data)) } else { String::new() };
    match (b(data, "fallback"), node.is_empty()) {
        (false, false) => println!("Master volume: {node}{state}"),
        (false, true) => println!("Master volume: {} (not here right now)", s(data, "key")),
        (true, false) => println!("Master volume: {node}{state}, the default node (none marked)"),
        (true, true) => println!("No master volume: none marked and no default node"),
    }
}

pub(super) fn plugin_volume(data: &Value) {
    let p = &data["param"];
    if p.is_null() {
        println!("{}: no volume parameter", s(data, "plugin"));
    } else {
        let name = s(p, "name");
        println!(
            "{}: volume is {}{} ({} scale){}",
            s(data, "plugin"),
            s(p, "symbol"),
            if name.is_empty() { String::new() } else { format!(" \"{name}\"") },
            s(p, "scale"),
            if f(data, "volume").is_some() { format!(", now {}", level_only(data)) } else { String::new() }
        );
        if let Some(top) = f(p, "top") {
            let unit = if s(p, "scale") == "db" { " dB" } else { "" };
            let note = if p["ceiling"].is_null() { " (default)" } else { "" };
            println!("  100% is {top}{unit}{note}");
        }
        let mute = s(data, "mute");
        if !mute.is_empty() {
            let how = match mute.as_str() {
                "off" => "switches the plugin off",
                "both" => "lowers the volume and switches the plugin off",
                _ => "lowers the volume",
            };
            let switch = s(data, "muteSwitch");
            if switch.is_empty() {
                println!("  Mute {how}");
            } else {
                println!("  Mute {how} and flips {switch}");
            }
        }
    }
}

pub(super) fn tray_list(data: &Value) {
    for n in data["nodes"].as_array().into_iter().flatten() {
        let name = s(n, "node");
        println!(
            "{}  ({})  {}",
            if name.is_empty() { "not here right now".into() } else { name },
            s(n, "key"),
            look_text(n)
        );
    }
    if !b(data, "trayAvailable") {
        eprintln!("ZestBay was started with --no-tray, so these icons are not shown.");
    }
}

pub(super) fn tray_node(data: &Value) {
    println!(
        "{}: {}, {}",
        s(data, "node"),
        if b(data, "tray") { "in the tray" } else { "not in the tray" },
        look_text(data)
    );
    if b(data, "tray") && !b(data, "trayAvailable") {
        eprintln!("ZestBay was started with --no-tray, so the icon is not shown.");
    }
}
