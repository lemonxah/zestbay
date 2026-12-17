use super::*;

fn off_text(data: &Value) -> &'static str {
    if b(data, "enabled") && b(data, "subgraphOff") { ", off because its subgraph is" } else { "" }
}

fn bypass_text(data: &Value) -> &'static str {
    match (b(data, "bypassed"), b(data, "subgraphBypassed")) {
        (true, _) => ", bypassed",
        (false, true) => ", bypassed by its subgraph",
        (false, false) => "",
    }
}

pub(super) fn list(data: &Value) {
    for p in data.as_array().into_iter().flatten() {
        let by_subgraph = !b(p, "bypassed") && b(p, "subgraphBypassed");
        let state = if !b(p, "enabled") || b(p, "subgraphOff") {
            "off"
        } else if b(p, "bypassed") || by_subgraph {
            "bypassed"
        } else {
            "on"
        };
        let preset = s(p, "preset");
        println!(
            "{:<6} {:<9} {:<28} {}{}{}",
            s(p, "format"),
            state,
            s(p, "key"),
            s(p, "name"),
            if preset.is_empty() { String::new() } else { format!(" [{preset}]") },
            if by_subgraph && b(p, "enabled") { " (by its subgraph)" } else { "" }
        );
    }
}

pub(super) fn catalog(data: &Value) {
    for p in data["plugins"].as_array().into_iter().flatten() {
        println!(
            "{:<6} {:<40} {}{}",
            s(p, "format"),
            s(p, "name"),
            s(p, "uri"),
            if b(p, "compatible") { "" } else { " (unsupported)" }
        );
    }
    if b(data, "scanning") {
        eprintln!("The plugin scan is still running; the list may be incomplete.");
    }
}

pub(super) fn show(data: &Value) {
    println!("{} ({})", s(data, "name"), s(data, "key"));
    println!("  {} {}", s(data, "format"), s(data, "uri"));
    println!(
        "  {}{}{}, node {}",
        if b(data, "enabled") { "on" } else { "off" },
        off_text(data),
        bypass_text(data),
        if data["nodeId"].is_null() { "none".into() } else { s(data, "nodeId") }
    );
    if f(data, "latency").unwrap_or(0.0) > 0.0 {
        println!("  latency {}", duration(data, "latency"));
    }
    if f(data, "delay").unwrap_or(0.0) > 0.0 {
        println!("  held back {} to stay in time", duration(data, "delay"));
    }
    let overruns = data["overruns"].as_u64().unwrap_or(0);
    if overruns > 0 {
        println!("  took longer than its audio cycle {overruns} time(s)");
    }
    let presets = &data["presets"];
    if presets.is_object() {
        let names: Vec<String> = presets["presets"].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(str::to_string)).collect();
        if !names.is_empty() {
            println!("  presets: {}", names.join(", "));
        }
        let selected = s(presets, "selected");
        if !selected.is_empty() {
            println!("  preset:  {selected}");
        }
    }
    print_params(data);
}

pub(super) fn added(data: &Value) {
    println!("Added {} ({} {})", s(data, "name"), s(data, "format"), s(data, "uri"));
}

pub(super) fn removed(data: &Value) {
    println!("Removed {}", s(data, "removed"));
}

pub(super) fn state(data: &Value) {
    println!(
        "{}: {}{}{}{}",
        s(data, "name"),
        on_off(b(data, "enabled")),
        off_text(data),
        bypass_text(data),
        match s(data, "state").as_str() {
            "" | "running" => String::new(),
            state => format!(", {state}"),
        }
    );
}

pub(super) fn ui_opened(data: &Value) {
    println!("Opened {}", s(data, "opened"));
}

pub(super) fn learning(data: &Value) {
    println!(
        "Move a MIDI controller to assign it to {} of {}",
        s(&data["param"], "name"),
        s(data, "plugin")
    );
}

pub(super) fn print_params(data: &Value) {
    print_rows(&data["params"]);
    let outputs = &data["outputs"];
    if outputs.as_array().is_some_and(|o| !o.is_empty()) {
        println!("  outputs (read only):");
        print_rows(outputs);
    }
}

fn print_rows(params: &Value) {
    for p in params.as_array().into_iter().flatten() {
        println!(
            "  {:>4}  {:<24} {:>10}  {} .. {}  {}",
            s(p, "index"),
            s(p, "symbol"),
            num(f(p, "value").unwrap_or(0.0)),
            num(f(p, "min").unwrap_or(0.0)),
            num(f(p, "max").unwrap_or(0.0)),
            s(p, "name")
        );
    }
}

pub(super) fn param(data: &Value) {
    let p = &data["param"];
    if b(p, "output") {
        println!(
            "{} = {}  (output, {} .. {})",
            s(p, "symbol"),
            num(f(p, "value").unwrap_or(0.0)),
            num(f(p, "min").unwrap_or(0.0)),
            num(f(p, "max").unwrap_or(0.0))
        );
        return;
    }
    println!(
        "{} = {}  ({} .. {}, default {})",
        s(p, "symbol"),
        num(f(p, "value").unwrap_or(0.0)),
        num(f(p, "min").unwrap_or(0.0)),
        num(f(p, "max").unwrap_or(0.0)),
        num(f(p, "default").unwrap_or(0.0))
    );
}

pub(super) fn presets(data: &Value) {
    let selected = s(data, "selected");
    let default = s(data, "default");
    for name in data["presets"].as_array().into_iter().flatten().filter_map(Value::as_str) {
        println!(
            "{} {}{}",
            if name == selected { "*" } else { " " },
            name,
            if name == default { " (default)" } else { "" }
        );
    }
}

pub(super) fn preset_loaded(data: &Value) {
    println!("{}: loaded preset \"{}\"", s(data, "plugin"), s(data, "preset"));
}

pub(super) fn preset_saved(data: &Value) {
    println!("{}: saved preset \"{}\"", s(data, "plugin"), s(data, "preset"));
}
