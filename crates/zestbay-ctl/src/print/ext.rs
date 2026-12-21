use super::*;

fn state_text(e: &Value) -> String {
    let state = s(e, "state");
    let error = s(e, "error");
    if error.is_empty() { state } else { format!("{state}: {error}") }
}

pub(super) fn list(data: &Value) {
    for e in data.as_array().into_iter().flatten() {
        let version = s(e, "version");
        let title = if version.is_empty() {
            format!("{} ({})", s(e, "name"), s(e, "id"))
        } else {
            format!("{} {} ({})", s(e, "name"), version, s(e, "id"))
        };
        println!("{title}");
        println!("  {}", state_text(e));
        let description = s(e, "description");
        if !description.is_empty() {
            println!("  {description}");
        }
        let held = s(e, "held");
        if !held.is_empty() {
            println!("  {held}");
        }
        if b(e, "control") {
            println!("  can change your setup");
        } else {
            println!("  read only");
        }
        for a in e["actions"].as_array().into_iter().flatten() {
            let label = s(a, "label");
            if label.is_empty() {
                println!("  action {}", s(a, "id"));
            } else {
                println!("  action {}  {}", s(a, "id"), label);
            }
        }
    }
}

pub(super) fn market(data: &Value) {
    for e in data["entries"].as_array().into_iter().flatten() {
        let mut status = String::new();
        if b(e, "update") {
            status = format!("  [update: {} \u{2192} {}]", s(e, "installedVersion"), s(e, "version"));
        } else if b(e, "installed") {
            status = "  [installed]".into();
        }
        println!("{} {} ({}){status}", s(e, "name"), s(e, "version"), s(e, "id"));
        let description = s(e, "description");
        if !description.is_empty() {
            println!("  {description}");
        }
        let author = s(e, "author");
        if !author.is_empty() {
            println!("  by {author}");
        }
        if b(e, "control") {
            println!("  can change your setup");
        }
        let unmet = s(e, "unmet");
        if !unmet.is_empty() {
            println!("  {unmet}");
        }
        let missing: Vec<String> = e["missing"].as_array().into_iter().flatten().filter_map(|m| m.as_str().map(str::to_string)).collect();
        if !missing.is_empty() {
            println!("  needs {}, which is not installed", missing.join(", "));
        }
    }
}

pub(super) fn installed(data: &Value) {
    let id = s(&data["last"], "id");
    let message = s(&data["last"], "message");
    println!("{id}: {}", if message.is_empty() { "installed".into() } else { message });
    let off = data["entries"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|e| s(e, "id") == id && b(e, "installed") && !b(e, "enabled"));
    if b(&data["last"], "ok") && off {
        println!("It is off. Switch it on with: zbctl ext enable {id}");
    }
}

pub(super) fn switched(data: &Value) {
    let name = s(data, "name");
    if b(data, "enabled") {
        println!("{name} is on ({})", state_text(data));
    } else {
        println!("{name} is off");
    }
}

pub(super) fn restarted(data: &Value) {
    println!("Restarting {}", s(data, "name"));
}

pub(super) fn ran(data: &Value) {
    println!("Sent {} to {}", s(data, "action"), s(data, "name"));
}

fn subject(e: &Value) -> String {
    for key in ["node", "plugin", "subgraph"] {
        let v = &e[key];
        if v.is_object() {
            return format!("{} ({})", s(v, "name"), s(v, "id"));
        }
    }
    let link = &e["link"];
    if link.is_object() {
        return format!("{} \u{2192} {}", port_text(&link["output"]), port_text(&link["input"]));
    }
    let status = &e["status"];
    if status.is_object() {
        let changed: Vec<String> = e["changed"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|k| k.as_str().map(|k| format!("{k}={}", status[k])))
            .collect();
        return changed.join(" ");
    }
    String::new()
}

pub(crate) fn event(e: &Value) {
    println!("{:<18} {}", s(e, "event"), subject(e));
}
