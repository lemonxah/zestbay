use super::*;

fn channel_rank(p: &Port) -> u32 {
    const ORDER: [&str; 12] = ["MONO", "FL", "FR", "FC", "LFE", "RL", "RR", "SL", "SR", "RC", "FLC", "FRC"];
    let name = p.channel.as_deref().unwrap_or(&p.name).to_ascii_uppercase();
    let tail = name.rsplit('_').next().unwrap_or(&name).to_string();
    if let Some(i) = ORDER.iter().position(|c| *c == tail) {
        return i as u32;
    }
    if let Some(n) = tail.strip_prefix("AUX").and_then(|n| n.parse::<u32>().ok()) {
        return 100 + n;
    }
    if let Ok(n) = tail.parse::<u32>() {
        return 1000 + n;
    }
    u32::MAX
}

pub(in crate::ui::qobject_bridge) fn sorted_ports(mut ports: Vec<Port>) -> Vec<Port> {
    ports.sort_by(|a, b| {
        a.physical_index
            .unwrap_or(u32::MAX)
            .cmp(&b.physical_index.unwrap_or(u32::MAX))
            .then(channel_rank(a).cmp(&channel_rank(b)))
            .then_with(|| crate::pipewire::state::natural_cmp(&a.name, &b.name))
            .then(a.id.cmp(&b.id))
    });
    ports
}
