use super::*;

pub(super) fn list(data: &Value) {
    println!(
        "Rules {}{}",
        on_off(b(data, "enabled")),
        if b(data, "exclusive") { ", exclusive" } else { "" }
    );
    if data["rules"].as_array().is_some_and(|a| a.is_empty()) {
        println!("  no rules yet");
    }
    for r in data["rules"].as_array().into_iter().flatten() {
        let id = s(r, "id");
        let short: String = id.chars().take(8).collect();
        println!(
            "  {short}  {:<8} {:<7} {} -> {}",
            if b(r, "enabled") { "enabled" } else { "disabled" },
            s(r, "action"),
            s(r, "sourceLabel"),
            s(r, "targetLabel")
        );
    }
}

pub(super) fn switched(data: &Value) {
    println!("Rules {}", on_off(b(data, "enabled")));
}

pub(super) fn exclusive(data: &Value) {
    println!("Exclusive mode {}", on_off(b(data, "exclusive")));
}

pub(super) fn snapshot(data: &Value) {
    println!("Replaced the rules with the current connections ({} rules)", s(data, "rules"));
}

pub(super) fn rule_switched(data: &Value) {
    println!(
        "Rule {} {}",
        s(data, "id"),
        if b(data, "enabled") { "enabled" } else { "disabled" }
    );
}

pub(super) fn rule_removed(data: &Value) {
    println!("Removed rule {}", s(data, "removed"));
}
