use super::*;

pub(super) fn version(data: &Value) {
    println!("ZestBay {}", s(data, "version"));
}

pub(super) fn status(data: &Value) {
    println!("ZestBay {}", s(data, "version"));
    let session = s(data, "session");
    println!(
        "Session   {} ({})",
        if session.is_empty() { "opened from a folder".into() } else { session },
        s(data, "sessionPath")
    );
    println!(
        "Rules     {}{}",
        on_off(b(data, "rulesEnabled")),
        if b(data, "exclusive") { ", exclusive" } else { "" }
    );
    println!(
        "Plugins   {} loaded ({} on, {} bypassed); {} installed{}",
        s(data, "plugins"),
        s(data, "pluginsEnabled"),
        s(data, "pluginsBypassed"),
        s(data, "catalog"),
        if b(data, "scanning") { ", scanning" } else { "" }
    );
    println!("Graph     {} nodes, {} links", s(data, "nodes"), s(data, "links"));
    for place in data["uneven"].as_array().into_iter().flatten() {
        println!("Timing    sound reaches {} up to {} apart", s(place, "node"), duration(place, "samples"));
    }
    let default = s(data, "defaultNode");
    println!("Default   {}", if default.is_empty() { "none".into() } else { default });
    if !data["tempo"].is_null() {
        println!("Tempo     {}", meter_text(&data["tempo"]));
    }
    println!("CPU       {}%", num(f(data, "cpu").unwrap_or(0.0)));
    println!("Window    {}", if b(data, "windowVisible") { "shown" } else { "hidden" });
    if b(data, "readOnly") {
        println!("Saving    off (--no-save)");
    }
    let manager = s(data, "sessionManager");
    if !manager.is_empty() {
        println!("Managed   by {manager} as {}", s(data, "nsmClientId"));
    }
    if b(data, "switchingSession") {
        println!("Note      switching sessions");
    }
}

pub(super) fn sessions(data: &Value) {
    let current = s(data, "current");
    for name in data["sessions"].as_array().into_iter().flatten().filter_map(Value::as_str) {
        println!("{} {}", if name == current { "*" } else { " " }, name);
    }
    if current.is_empty() {
        println!("Open: {} (a folder)", s(data, "path"));
    }
}

pub(super) fn session_switching(data: &Value) {
    println!("Switching to session \"{}\"", s(data, "switching"));
}

pub(super) fn session_created(data: &Value) {
    println!("Created session \"{}\"", s(data, "created"));
}

pub(super) fn session_renamed(data: &Value) {
    let verb = if b(data, "reloading") { "Renaming" } else { "Renamed" };
    println!("{verb} session \"{}\" to \"{}\"", s(data, "renamed"), s(data, "to"));
}

pub(super) fn session_duplicated(data: &Value) {
    println!("Duplicating session \"{}\" as \"{}\"", s(data, "duplicated"), s(data, "to"));
}

pub(super) fn session_deleted(data: &Value) {
    println!("Deleted session \"{}\"", s(data, "deleted"));
}

pub(super) fn window(data: &Value) {
    println!("Window {}", if b(data, "visible") { "shown" } else { "hidden" });
}

fn meter_text(v: &Value) -> String {
    format!("{} BPM, {}/{}", num(f(v, "bpm").unwrap_or(0.0)), s(v, "beatsPerBar"), s(v, "beatUnit"))
}

pub(super) fn tempo(data: &Value) {
    let graph = &data["graph"];
    let follow = b(data, "followGraph");
    if graph.is_null() {
        println!("Tempo     {}", meter_text(data));
    } else if follow {
        println!("Tempo     {} (from the PipeWire graph)", meter_text(graph));
        println!("Own       {}", meter_text(data));
    } else {
        println!("Tempo     {}", meter_text(data));
        println!("Graph     {} (not followed)", meter_text(graph));
    }
    if let Some(state) = data["transport"].as_str() {
        let followed = if follow { "" } else { " (not followed)" };
        println!("Transport {state}{followed}");
    }
    println!("Follow    {}", on_off(follow));
}
