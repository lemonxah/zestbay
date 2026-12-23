use super::*;

pub(super) fn nodes(data: &Value) {
    println!("{:>5}  {:<12} {:<5} {:>6}  NAME", "ID", "TYPE", "MEDIA", "VOLUME");
    for n in data.as_array().into_iter().flatten() {
        let volume = f(n, "volume").map(pct).unwrap_or_default();
        let mut name = s(n, "name");
        if b(n, "default") {
            name = format!("{name} *");
        }
        if b(n, "muted") {
            name = format!("{name} [muted]");
        }
        let media_name = s(n, "mediaName");
        if !media_name.is_empty() {
            name = format!("{name} \u{2014} {media_name}");
        }
        println!(
            "{:>5}  {:<12} {:<5} {:>6}  {}",
            s(n, "id"),
            s(n, "type"),
            s(n, "media"),
            volume,
            name
        );
    }
}

pub(super) fn node(data: &Value) {
    println!("{} (id {})", s(data, "name"), s(data, "id"));
    println!("  key     {}", s(data, "key"));
    println!("  type    {} {}", s(data, "media"), s(data, "type"));
    if let Some(v) = f(data, "volume") {
        println!("  volume  {}{}", pct(v), if b(data, "muted") { " (muted)" } else { "" });
    }
    if let Some(v) = f(data, "hwVolume") {
        println!("  hw      {}{}", pct(v), if b(data, "hwMuted") { " (muted)" } else { "" });
    }
    if b(data, "default") {
        println!("  default node");
    }
    if !data["plugin"].is_null() {
        let p = &data["plugin"];
        println!("  plugin  {} {} ({})", s(p, "format"), s(p, "uri"), s(p, "key"));
    }
    for p in data["ports"].as_array().into_iter().flatten() {
        let arrow = if s(p, "direction") == "Output" { "->" } else { "<-" };
        let peers: Vec<String> = p["links"].as_array().into_iter().flatten().map(port_text).collect();
        println!(
            "  {:>5} {:<6} {:<5} {}{}",
            s(p, "id"),
            s(p, "direction"),
            s(p, "media"),
            s(p, "name"),
            if peers.is_empty() { String::new() } else { format!(" {arrow} {}", peers.join(", ")) }
        );
    }
}

pub(super) fn links(data: &Value) {
    for l in data.as_array().into_iter().flatten() {
        println!(
            "{:>5}  {} -> {}{}",
            s(l, "id"),
            port_text(&l["output"]),
            port_text(&l["input"]),
            if b(l, "active") { "" } else { " (inactive)" }
        );
    }
}

pub(super) fn connected(data: &Value) {
    for row in data["connected"].as_array().into_iter().flatten() {
        println!("Connected {} -> {}", port_text(&row["output"]), port_text(&row["input"]));
    }
    for row in data["alreadyConnected"].as_array().into_iter().flatten() {
        println!("Already connected {} -> {}", port_text(&row["output"]), port_text(&row["input"]));
    }
}

pub(super) fn disconnected(data: &Value) {
    for l in data["disconnected"].as_array().into_iter().flatten() {
        println!("Disconnected {} -> {}", port_text(&l["output"]), port_text(&l["input"]));
    }
}

pub(super) fn default_node(data: &Value) {
    let midi = s(data, "midi");
    if !midi.is_empty() {
        println!("Default MIDI device: {}", midi.split_once(':').map_or(midi.as_str(), |(_, name)| name));
    }
    if data["midiName"].is_string() {
        return;
    }
    let key = s(data, "key");
    if key.is_empty() {
        println!("No default node");
    } else {
        let name = s(data, "name");
        println!(
            "Default: {} ({key})",
            if name.is_empty() { "not present right now".into() } else { name }
        );
    }
}

pub(super) fn subgraphs(data: &Value) {
    for g in data.as_array().into_iter().flatten() {
        let plugins = g["plugins"].as_u64().unwrap_or(0);
        let parent = s(g, "parent");
        println!(
            "{:<9} {:>2} plugin{}  {}{}",
            if b(g, "off") || b(g, "offAbove") {
                "off"
            } else if b(g, "bypassed") || b(g, "bypassedAbove") {
                "bypassed"
            } else {
                "on"
            },
            plugins,
            if plugins == 1 { " " } else { "s" },
            s(g, "name"),
            if parent.is_empty() { String::new() } else { format!("  (inside {parent})") }
        );
    }
}

pub(super) fn subgraph_bypass(data: &Value) {
    let state = match (b(data, "bypassed"), b(data, "bypassedAbove")) {
        (true, _) => "bypassed",
        (false, true) => "not bypassed itself, but a subgraph it is in is",
        (false, false) => "not bypassed",
    };
    println!("{}: {state}", s(data, "name"));
}

pub(super) fn subgraph_off(data: &Value) {
    let state = match (b(data, "off"), b(data, "offAbove")) {
        (true, _) => "off",
        (false, true) => "on itself, but a subgraph it is in is off",
        (false, false) => "on",
    };
    println!("{}: {state}", s(data, "name"));
}

pub(super) fn vdevs(data: &Value) {
    for v in data.as_array().into_iter().flatten() {
        println!("{:<7} {:>2} ch  {}  ({})", s(v, "kind"), s(v, "channels"), s(v, "name"), s(v, "id"));
    }
}

pub(super) fn vdev(data: &Value) {
    println!("{} {} ({} ch, {})", s(data, "kind"), s(data, "name"), s(data, "channels"), s(data, "id"));
}

pub(super) fn vdev_removed(data: &Value) {
    println!("Removed {}", s(data, "removed"));
}
