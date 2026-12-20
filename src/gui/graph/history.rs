use std::collections::BTreeMap;

use super::GraphView;

pub fn plural(n: usize, one: &str, many: &str) -> String {
    if n == 1 { one.to_string() } else { format!("{n} {many}") }
}

pub fn counted(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

impl GraphView {
    pub fn selected_node_ids(&self) -> Vec<u32> {
        self.selected_nodes
            .iter()
            .filter(|(id, key)| self.find_node_data(**id).is_some_and(|n| n.key() == key.as_str()))
            .map(|(id, _)| *id)
            .collect()
    }

    pub fn select_all(&mut self) {
        let nodes: BTreeMap<u32, String> = self
            .nodes
            .iter()
            .filter(|n| !self.is_hidden_key(n.layout_key.as_deref()) && self.node_positions.contains_key(&n.id))
            .map(|n| (n.id, n.key().to_string()))
            .collect();
        let links = self
            .links
            .iter()
            .filter(|l| match (self.port_positions.get(&l.output_port_id), self.port_positions.get(&l.input_port_id)) {
                (Some(a), Some(b)) => !self.is_snap_internal(a, b),
                _ => false,
            })
            .map(|l| (l.id, super::types::LinkSig::of(l)))
            .collect();
        self.selected_nodes = nodes;
        self.selected_links = links;
        self.request_paint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plural_and_counted_follow_the_js_wording() {
        assert_eq!(plural(1, "node", "nodes"), "node");
        assert_eq!(plural(3, "node", "nodes"), "3 nodes");
        assert_eq!(counted(1, "wire", "wires"), "1 wire");
        assert_eq!(counted(2, "wire", "wires"), "2 wires");
    }
}
