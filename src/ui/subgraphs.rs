use std::collections::{HashMap, HashSet};
use std::time::Instant;

use crate::pipewire::{
    GraphState, MediaType, Node, NodeType, Port, PortDirection, SubgraphRole, SubgraphSide,
};
use crate::subgraph::{NamedLink, PlanEnd, PlanLink, PlanMedia, SubgraphDef, VirtualDevice};

const VIEW_ID_BASE: u32 = 2_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewNodeKind {
    Card,
    Input,
    Output,
}

#[derive(Debug, Clone)]
pub struct ViewNode {
    pub kind: ViewNodeKind,
    pub subgraph: String,
    pub ports: Vec<Port>,
}

#[derive(Debug, Default)]
pub struct ViewModel {
    pub nodes: HashMap<u32, ViewNode>,
    pub port_owner: HashMap<u32, u32>,
    pub real_owner: HashMap<u32, u32>,
    pub visible_real: HashSet<u32>,
    pub loopbacks: HashMap<u32, u32>,
}

impl ViewModel {
    fn pair_loopbacks(&mut self, nodes: &[Node]) {
        let mut groups: HashMap<String, Vec<&Node>> = HashMap::new();
        for n in nodes.iter().filter(|n| n.ready && self.visible_real.contains(&n.id)) {
            let key = match (&n.vdev_id, &n.link_group) {
                (Some(v), _) => format!("vdev:{v}"),
                (None, Some(g)) => format!("group:{g}"),
                _ => continue,
            };
            groups.entry(key).or_default().push(n);
        }
        for members in groups.values() {
            let [a, b] = members.as_slice() else {
                continue;
            };
            let (Some((a_in, a_rank)), Some((b_in, b_rank))) = (loopback_side(a), loopback_side(b))
            else {
                continue;
            };
            if a_in == b_in {
                continue;
            }
            if a_rank <= b_rank {
                self.loopbacks.insert(a.id, b.id);
            } else {
                self.loopbacks.insert(b.id, a.id);
            }
        }
    }
}

fn loopback_side(n: &Node) -> Option<(bool, u8)> {
    match n.node_type? {
        NodeType::Sink => Some((true, 0)),
        NodeType::Source => Some((false, 1)),
        NodeType::StreamInput => Some((true, 2)),
        NodeType::StreamOutput => Some((false, 2)),
        _ => None,
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct Edges {
    pub in_ext: Option<u32>,
    pub in_int: Option<u32>,
    pub out_ext: Option<u32>,
    pub out_int: Option<u32>,
}

impl Edges {
    pub fn all(&self) -> Vec<u32> {
        let mut v: Vec<u32> = [self.in_ext, self.in_int, self.out_ext, self.out_int]
            .into_iter()
            .flatten()
            .collect();
        v.sort_unstable();
        v.dedup();
        v
    }
}

#[derive(Debug)]
pub struct Job {
    pub connects: Vec<NamedLink>,
    pub disconnects: Vec<(u32, u32)>,
    pub remove_keys: Vec<String>,
    pub started: Instant,
}

pub struct Subgraphs {
    pub defs: Vec<SubgraphDef>,
    pub vdevs: Vec<VirtualDevice>,
    pub view: Option<String>,
    ids: HashMap<String, u32>,
    next_id: u32,
    pub vm: ViewModel,
    pub jobs: Vec<Job>,
    pub vdev_start_at: Option<Instant>,
    pub legacy_vdevs: Vec<String>,
}

impl Default for Subgraphs {
    fn default() -> Self {
        Self {
            defs: Vec::new(),
            vdevs: Vec::new(),
            view: None,
            ids: HashMap::new(),
            next_id: VIEW_ID_BASE,
            vm: ViewModel::default(),
            jobs: Vec::new(),
            vdev_start_at: None,
            legacy_vdevs: Vec::new(),
        }
    }
}

impl Subgraphs {
    fn view_id(&mut self, key: String) -> u32 {
        if let Some(&id) = self.ids.get(&key) {
            return id;
        }
        let id = self.next_id;
        self.next_id += 1;
        self.ids.insert(key, id);
        id
    }

    pub fn find(&self, id: &str) -> Option<&SubgraphDef> {
        self.defs.iter().find(|d| d.id == id)
    }

    pub fn find_mut(&mut self, id: &str) -> Option<&mut SubgraphDef> {
        self.defs.iter_mut().find(|d| d.id == id)
    }

    pub fn owner_of(&self, stable_id: &str) -> Option<&SubgraphDef> {
        self.defs.iter().find(|d| d.members.iter().any(|m| m == stable_id))
    }

    pub fn edges(nodes: &[Node], id: &str) -> Edges {
        let mut e = Edges::default();
        for n in nodes {
            let Some(tag) = n.subgraph.as_ref().filter(|t| t.id == id) else {
                continue;
            };
            match (tag.role, tag.side) {
                (SubgraphRole::In, SubgraphSide::Both) => {
                    e.in_ext = Some(n.id);
                    e.in_int = Some(n.id);
                }
                (SubgraphRole::In, SubgraphSide::External) => e.in_ext = Some(n.id),
                (SubgraphRole::In, SubgraphSide::Internal) => e.in_int = Some(n.id),
                (SubgraphRole::Out, SubgraphSide::Both) => {
                    e.out_ext = Some(n.id);
                    e.out_int = Some(n.id);
                }
                (SubgraphRole::Out, SubgraphSide::External) => e.out_ext = Some(n.id),
                (SubgraphRole::Out, SubgraphSide::Internal) => e.out_int = Some(n.id),
            }
        }
        e
    }

    pub fn children(&self, parent: Option<&str>) -> Vec<&SubgraphDef> {
        self.defs.iter().filter(|d| d.parent.as_deref() == parent).collect()
    }

    pub fn subtree(&self, id: &str) -> Vec<&SubgraphDef> {
        let below = crate::subgraph::descendants(&self.defs, id);
        self.defs.iter().filter(|d| d.id == id || below.contains(&d.id)).collect()
    }

    pub fn tree_members(&self, id: &str) -> Vec<String> {
        self.subtree(id).into_iter().flat_map(|d| d.members.iter().cloned()).collect()
    }

    pub fn bypasses(&self, stable_id: &str) -> bool {
        self.owner_of(stable_id).is_some_and(|d| self.chain_has(&d.id, |d| d.bypassed))
    }

    pub fn bypassed_above(&self, id: &str) -> bool {
        self.find(id).and_then(|d| d.parent.as_deref()).is_some_and(|p| self.chain_has(p, |d| d.bypassed))
    }

    pub fn stops(&self, stable_id: &str) -> bool {
        self.owner_of(stable_id).is_some_and(|d| self.chain_has(&d.id, |d| d.off))
    }

    pub fn off_above(&self, id: &str) -> bool {
        self.find(id).and_then(|d| d.parent.as_deref()).is_some_and(|p| self.chain_has(p, |d| d.off))
    }

    fn chain_has(&self, id: &str, flag: impl Fn(&SubgraphDef) -> bool) -> bool {
        let mut seen: Vec<&str> = Vec::new();
        let mut cur = self.find(id);
        while let Some(d) = cur {
            if flag(d) {
                return true;
            }
            if seen.contains(&d.id.as_str()) {
                return false;
            }
            seen.push(&d.id);
            cur = d.parent.as_deref().and_then(|p| self.find(p));
        }
        false
    }

    pub fn is_nested(&self, id: &str) -> bool {
        self.find(id).is_some_and(|d| d.parent.is_some())
    }

    pub fn adopt(&mut self, mut def: SubgraphDef) {
        if def.parent.as_deref().is_some_and(|p| self.find(p).is_none()) {
            def.parent = None;
        }
        if def.parent.is_some() {
            def.as_sink = false;
            def.as_source = false;
        }
        for d in self.defs.iter_mut() {
            d.members.retain(|m| !def.members.contains(m));
        }
        self.defs.push(def);
    }

    pub fn dissolve(&mut self, id: &str) -> Option<SubgraphDef> {
        let at = self.defs.iter().position(|d| d.id == id)?;
        let def = self.defs.remove(at);
        for d in self.defs.iter_mut() {
            if d.parent.as_deref() == Some(id) {
                d.parent = def.parent.clone();
            }
        }
        if let Some(parent) = def.parent.as_deref().and_then(|p| self.defs.iter_mut().find(|d| d.id == p)) {
            for m in &def.members {
                if !parent.members.contains(m) {
                    parent.members.push(m.clone());
                }
            }
        }
        if self.view.as_deref() == Some(id) {
            self.view = def.parent.clone();
        }
        Some(def)
    }

    pub fn remove_tree(&mut self, id: &str) -> Vec<SubgraphDef> {
        let Some(root) = self.find(id) else { return Vec::new() };
        let parent = root.parent.clone();
        let gone: Vec<String> = self.subtree(id).into_iter().map(|d| d.id.clone()).collect();
        let (removed, kept): (Vec<SubgraphDef>, Vec<SubgraphDef>) =
            std::mem::take(&mut self.defs).into_iter().partition(|d| gone.contains(&d.id));
        self.defs = kept;
        if self.view.as_ref().is_some_and(|v| gone.contains(v)) {
            self.view = parent;
        }
        removed
    }

    fn add_cards(&mut self, vm: &mut ViewModel, graph: &GraphState, nodes: &[Node], parent: Option<&str>) {
        let ids: Vec<String> = self.children(parent).into_iter().map(|d| d.id.clone()).collect();
        for id in ids {
            let vid = self.view_id(format!("card:{id}"));
            let e = Self::edges(nodes, &id);
            let mut ports = ports_of(graph, e.in_ext, PortDirection::Input);
            ports.extend(ports_of(graph, e.out_ext, PortDirection::Output));
            for p in &ports {
                vm.port_owner.insert(p.id, vid);
            }
            for node in [e.in_ext, e.out_ext].into_iter().flatten() {
                vm.real_owner.insert(node, vid);
            }
            vm.nodes.insert(vid, ViewNode { kind: ViewNodeKind::Card, subgraph: id, ports });
        }
    }

    fn add_edge(&mut self, vm: &mut ViewModel, graph: &GraphState, id: &str, kind: ViewNodeKind, node: Option<u32>) {
        let (key, dir) = match kind {
            ViewNodeKind::Output => (format!("out:{id}"), PortDirection::Input),
            _ => (format!("in:{id}"), PortDirection::Output),
        };
        let vid = self.view_id(key);
        let ports = ports_of(graph, node, dir);
        for p in &ports {
            vm.port_owner.insert(p.id, vid);
        }
        if let Some(n) = node {
            vm.real_owner.insert(n, vid);
        }
        vm.nodes.insert(vid, ViewNode { kind, subgraph: id.to_string(), ports });
    }

    pub fn build_view(
        &mut self,
        graph: &GraphState,
        nodes: &[Node],
        member_node: &dyn Fn(&str) -> Option<u32>,
    ) {
        if let Some(v) = &self.view
            && self.find(v).is_none()
        {
            self.view = None;
        }
        let mut vm = ViewModel::default();
        let view = self.view.clone();
        match view.as_deref().and_then(|id| self.find(id)).cloned() {
            None => {
                let all_members: HashSet<u32> = self
                    .defs
                    .iter()
                    .flat_map(|d| d.members.iter())
                    .filter_map(|m| member_node(m))
                    .collect();
                for n in nodes.iter().filter(|n| n.ready) {
                    if n.subgraph.is_none() && !all_members.contains(&n.id) {
                        vm.visible_real.insert(n.id);
                    }
                }
                vm.pair_loopbacks(nodes);
            }
            Some(def) => {
                for m in &def.members {
                    if let Some(n) = member_node(m) {
                        vm.visible_real.insert(n);
                    }
                }
                let e = Self::edges(nodes, &def.id);
                if def.has_in() {
                    self.add_edge(&mut vm, graph, &def.id, ViewNodeKind::Input, e.in_int);
                }
                if def.has_out() {
                    self.add_edge(&mut vm, graph, &def.id, ViewNodeKind::Output, e.out_int);
                }
            }
        }
        self.add_cards(&mut vm, graph, nodes, view.as_deref());
        self.vm = vm;
    }
}

fn ports_of(graph: &GraphState, node: Option<u32>, dir: PortDirection) -> Vec<Port> {
    let mut ports: Vec<Port> = node
        .map(|id| graph.get_ports_for_node(id))
        .unwrap_or_default()
        .into_iter()
        .filter(|p| p.direction == dir)
        .collect();
    ports.sort_by_key(|p| (p.media_type == Some(MediaType::Midi), p.id));
    ports
}

pub fn plan_links(graph: &GraphState, members: &HashSet<u32>) -> Vec<PlanLink> {
    let mut out = Vec::new();
    for l in graph.get_all_links() {
        let om = members.contains(&l.output_node_id);
        let im = members.contains(&l.input_node_id);
        if !om && !im {
            continue;
        }
        let (Some(on), Some(inn), Some(op), Some(ip)) = (
            graph.get_node(l.output_node_id),
            graph.get_node(l.input_node_id),
            graph.get_port(l.output_port_id),
            graph.get_port(l.input_port_id),
        ) else {
            continue;
        };
        let midi = op.media_type == Some(MediaType::Midi) || ip.media_type == Some(MediaType::Midi);
        out.push(PlanLink {
            id: l.id,
            out: PlanEnd::new(on.display_name(), op.name.clone()),
            inp: PlanEnd::new(inn.display_name(), ip.name.clone()),
            media: if midi { PlanMedia::Midi } else { PlanMedia::Audio },
            out_member: om,
            in_member: im,
        });
    }
    out
}

pub fn named_links_touching(graph: &GraphState, nodes: &[u32]) -> Vec<(u32, NamedLink)> {
    let set: HashSet<u32> = nodes.iter().copied().collect();
    graph
        .get_all_links()
        .into_iter()
        .filter(|l| set.contains(&l.output_node_id) || set.contains(&l.input_node_id))
        .filter_map(|l| {
            let on = graph.get_node(l.output_node_id)?;
            let inn = graph.get_node(l.input_node_id)?;
            let op = graph.get_port(l.output_port_id)?;
            let ip = graph.get_port(l.input_port_id)?;
            Some((
                l.id,
                NamedLink {
                    out: PlanEnd::new(on.display_name(), op.name),
                    inp: PlanEnd::new(inn.display_name(), ip.name),
                },
            ))
        })
        .collect()
}

pub fn named_link_live(graph: &GraphState, nodes: &[Node], l: &NamedLink) -> bool {
    let find = |end: &PlanEnd, dir: PortDirection| -> Vec<u32> {
        nodes
            .iter()
            .filter(|n| n.display_name() == end.node)
            .flat_map(|n| graph.get_ports_for_node(n.id))
            .filter(|p| p.name == end.port && p.direction == dir)
            .map(|p| p.id)
            .collect()
    };
    let outs = find(&l.out, PortDirection::Output);
    let ins = find(&l.inp, PortDirection::Input);
    outs.iter().any(|o| ins.iter().any(|i| graph.find_link(*o, *i).is_some()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipewire::SubgraphTag;

    fn node(id: u32, name: &str, node_type: NodeType) -> Node {
        Node {
            id,
            name: name.to_string(),
            description: name.to_string(),
            media_type: Some(MediaType::Audio),
            node_type: Some(node_type),
            is_virtual: false,
            is_jack: false,
            is_bridge: false,
            ready: true,
            subgraph: None,
            vdev_id: None,
            link_group: None,
            media_name: String::new(),
            volume: None,
            hw_volume: None,
            device_id: None,
        }
    }

    fn port(id: u32, node_id: u32, name: &str, direction: PortDirection) -> Port {
        Port {
            id,
            node_id,
            name: name.to_string(),
            direction,
            media_type: Some(MediaType::Audio),
            channel: None,
            physical_index: None,
            port_group: None,
            port_alias: None,
        }
    }

    fn def(id: &str, parent: Option<&str>, members: &[&str]) -> SubgraphDef {
        SubgraphDef {
            id: id.into(),
            name: id.into(),
            inputs: 1,
            outputs: 1,
            midi_in: false,
            midi_out: false,
            as_sink: false,
            as_source: false,
            members: members.iter().map(|m| m.to_string()).collect(),
            parent: parent.map(String::from),
            bypassed: false,
            off: false,
            view: serde_json::Value::Null,
        }
    }

    fn edge(graph: &GraphState, id: u32, sg: &str, role: SubgraphRole) {
        let mut n = node(id, &format!("{sg} {role:?}"), NodeType::Duplex);
        n.subgraph = Some(SubgraphTag { id: sg.into(), role, side: SubgraphSide::Both });
        graph.insert_node(n);
        graph.insert_port(port(id * 10, id, "in_MONO", PortDirection::Input));
        graph.insert_port(port(id * 10 + 1, id, "out_MONO", PortDirection::Output));
    }

    fn world() -> (std::sync::Arc<GraphState>, Subgraphs, HashMap<String, u32>) {
        let graph = GraphState::new();
        graph.insert_node(node(1, "Mic", NodeType::Source));
        graph.insert_node(node(2, "Free", NodeType::Plugin));
        graph.insert_node(node(3, "Gate", NodeType::Plugin));
        graph.insert_node(node(4, "Comp", NodeType::Plugin));
        graph.insert_node(node(5, "Eq", NodeType::Plugin));
        edge(&graph, 10, "outer", SubgraphRole::In);
        edge(&graph, 11, "outer", SubgraphRole::Out);
        edge(&graph, 12, "inner", SubgraphRole::In);
        edge(&graph, 13, "inner", SubgraphRole::Out);
        edge(&graph, 14, "deep", SubgraphRole::In);
        edge(&graph, 15, "deep", SubgraphRole::Out);
        edge(&graph, 16, "other", SubgraphRole::In);
        edge(&graph, 17, "other", SubgraphRole::Out);
        let sgs = Subgraphs {
            defs: vec![
                def("outer", None, &["gate"]),
                def("inner", Some("outer"), &["comp"]),
                def("deep", Some("inner"), &["eq"]),
                def("other", None, &[]),
            ],
            ..Default::default()
        };
        let members: HashMap<String, u32> =
            [("gate", 3), ("comp", 4), ("eq", 5)].into_iter().map(|(k, v)| (k.to_string(), v)).collect();
        (graph, sgs, members)
    }

    fn show(sgs: &mut Subgraphs, graph: &GraphState, members: &HashMap<String, u32>, view: Option<&str>) {
        sgs.view = view.map(String::from);
        let nodes = graph.get_all_nodes();
        sgs.build_view(graph, &nodes, &|m| members.get(m).copied());
    }

    fn shown(sgs: &Subgraphs, kind: ViewNodeKind) -> Vec<String> {
        let mut v: Vec<String> =
            sgs.vm.nodes.values().filter(|n| n.kind == kind).map(|n| n.subgraph.clone()).collect();
        v.sort();
        v
    }

    fn real(sgs: &Subgraphs) -> Vec<u32> {
        let mut v: Vec<u32> = sgs.vm.visible_real.iter().copied().collect();
        v.sort_unstable();
        v
    }

    #[test]
    fn main_view_shows_only_top_level_cards() {
        let (graph, mut sgs, members) = world();
        show(&mut sgs, &graph, &members, None);
        assert_eq!(real(&sgs), vec![1, 2]);
        assert_eq!(shown(&sgs, ViewNodeKind::Card), vec!["other", "outer"]);
        assert!(shown(&sgs, ViewNodeKind::Input).is_empty());
        assert!(shown(&sgs, ViewNodeKind::Output).is_empty());
        assert!(!sgs.vm.port_owner.contains_key(&120));
        assert!(!sgs.vm.real_owner.contains_key(&12));
    }

    #[test]
    fn each_level_shows_its_plugins_edges_and_child_cards() {
        let (graph, mut sgs, members) = world();
        show(&mut sgs, &graph, &members, Some("outer"));
        assert_eq!(real(&sgs), vec![3]);
        assert_eq!(shown(&sgs, ViewNodeKind::Card), vec!["inner"]);
        assert_eq!(shown(&sgs, ViewNodeKind::Input), vec!["outer"]);
        assert_eq!(shown(&sgs, ViewNodeKind::Output), vec!["outer"]);
        let card = sgs.vm.port_owner[&120];
        assert_eq!(sgs.vm.port_owner[&131], card);
        assert_eq!(sgs.vm.nodes[&card].kind, ViewNodeKind::Card);
        assert!(!sgs.vm.port_owner.contains_key(&121));
        assert!(!sgs.vm.port_owner.contains_key(&130));
        let input = sgs.vm.port_owner[&101];
        assert_eq!(sgs.vm.nodes[&input].kind, ViewNodeKind::Input);
        assert!(!sgs.vm.port_owner.contains_key(&100));
        assert_eq!(sgs.vm.nodes[&sgs.vm.port_owner[&110]].kind, ViewNodeKind::Output);

        show(&mut sgs, &graph, &members, Some("inner"));
        assert_eq!(real(&sgs), vec![4]);
        assert_eq!(shown(&sgs, ViewNodeKind::Card), vec!["deep"]);
        assert_eq!(shown(&sgs, ViewNodeKind::Input), vec!["inner"]);

        show(&mut sgs, &graph, &members, Some("deep"));
        assert_eq!(real(&sgs), vec![5]);
        assert!(shown(&sgs, ViewNodeKind::Card).is_empty());
        assert_eq!(shown(&sgs, ViewNodeKind::Output), vec!["deep"]);
    }

    #[test]
    fn empty_subgraph_shows_only_its_edges() {
        let (graph, mut sgs, members) = world();
        show(&mut sgs, &graph, &members, Some("other"));
        assert!(real(&sgs).is_empty());
        assert!(shown(&sgs, ViewNodeKind::Card).is_empty());
        assert_eq!(shown(&sgs, ViewNodeKind::Input), vec!["other"]);
        assert_eq!(shown(&sgs, ViewNodeKind::Output), vec!["other"]);
    }

    #[test]
    fn a_view_that_no_longer_exists_falls_back_to_main() {
        let (graph, mut sgs, members) = world();
        show(&mut sgs, &graph, &members, Some("gone"));
        assert_eq!(sgs.view, None);
        assert_eq!(shown(&sgs, ViewNodeKind::Card), vec!["other", "outer"]);
    }

    #[test]
    fn card_ids_stay_the_same_across_views() {
        let (graph, mut sgs, members) = world();
        show(&mut sgs, &graph, &members, Some("outer"));
        let first = sgs.vm.port_owner[&120];
        show(&mut sgs, &graph, &members, None);
        show(&mut sgs, &graph, &members, Some("outer"));
        assert_eq!(sgs.vm.port_owner[&120], first);
    }

    #[test]
    fn adopting_a_nested_subgraph_takes_plugins_from_the_parent() {
        let (_, mut sgs, _) = world();
        sgs.find_mut("outer").unwrap().members.push("extra".into());
        let mut new = def("fresh", Some("outer"), &["gate"]);
        new.as_sink = true;
        sgs.adopt(new);
        assert_eq!(sgs.find("outer").unwrap().members, vec!["extra"]);
        let fresh = sgs.find("fresh").unwrap();
        assert_eq!(fresh.members, vec!["gate"]);
        assert_eq!(fresh.parent.as_deref(), Some("outer"));
        assert!(!fresh.as_sink);
        assert!(sgs.is_nested("fresh"));
    }

    #[test]
    fn adopting_an_empty_subgraph_changes_nothing_else() {
        let (_, mut sgs, _) = world();
        let before = sgs.defs.clone();
        sgs.adopt(def("blank", None, &[]));
        assert_eq!(sgs.defs[..before.len()], before[..]);
        let blank = sgs.find("blank").unwrap();
        assert!(blank.members.is_empty());
        assert_eq!(blank.parent, None);
        sgs.adopt(def("orphan", Some("missing"), &[]));
        assert_eq!(sgs.find("orphan").unwrap().parent, None);
    }

    #[test]
    fn ungrouping_moves_plugins_and_children_up_one_level() {
        let (_, mut sgs, _) = world();
        sgs.view = Some("inner".into());
        let gone = sgs.dissolve("inner").unwrap();
        assert_eq!(gone.id, "inner");
        assert!(sgs.find("inner").is_none());
        assert_eq!(sgs.find("outer").unwrap().members, vec!["gate", "comp"]);
        assert_eq!(sgs.find("deep").unwrap().parent.as_deref(), Some("outer"));
        assert_eq!(sgs.view.as_deref(), Some("outer"));
    }

    #[test]
    fn ungrouping_a_top_level_subgraph_frees_plugins_and_children() {
        let (_, mut sgs, _) = world();
        sgs.view = Some("outer".into());
        sgs.dissolve("outer").unwrap();
        assert_eq!(sgs.find("inner").unwrap().parent, None);
        assert_eq!(sgs.find("deep").unwrap().parent.as_deref(), Some("inner"));
        assert!(sgs.owner_of("gate").is_none());
        assert_eq!(sgs.view, None);
        assert!(sgs.dissolve("outer").is_none());
    }

    #[test]
    fn deleting_removes_the_whole_tree() {
        let (_, mut sgs, _) = world();
        let mut members = sgs.tree_members("outer");
        members.sort();
        assert_eq!(members, vec!["comp", "eq", "gate"]);
        assert_eq!(sgs.tree_members("inner").len(), 2);
        sgs.view = Some("deep".into());
        let mut removed: Vec<String> = sgs.remove_tree("outer").into_iter().map(|d| d.id).collect();
        removed.sort();
        assert_eq!(removed, vec!["deep", "inner", "outer"]);
        assert_eq!(sgs.defs.len(), 1);
        assert_eq!(sgs.defs[0].id, "other");
        assert_eq!(sgs.view, None);
        assert!(sgs.remove_tree("outer").is_empty());
    }

    #[test]
    fn deleting_a_nested_tree_returns_to_its_parent() {
        let (_, mut sgs, _) = world();
        sgs.view = Some("deep".into());
        let removed = sgs.remove_tree("inner");
        assert_eq!(removed.len(), 2);
        assert_eq!(sgs.view.as_deref(), Some("outer"));
        assert_eq!(sgs.find("outer").unwrap().members, vec!["gate"]);
    }

    #[test]
    fn children_are_listed_per_level() {
        let (_, sgs, _) = world();
        assert_eq!(sgs.children(None).len(), 2);
        assert_eq!(sgs.children(Some("outer")).len(), 1);
        assert!(sgs.children(Some("deep")).is_empty());
        assert_eq!(sgs.subtree("inner").len(), 2);
    }

    #[test]
    fn bypass_reaches_plugins_in_nested_subgraphs() {
        let (_, mut sgs, _) = world();
        assert!(!sgs.bypasses("gate") && !sgs.bypasses("comp") && !sgs.bypasses("eq"));
        sgs.find_mut("inner").unwrap().bypassed = true;
        assert!(sgs.bypassed_above("deep") && !sgs.bypassed_above("inner") && !sgs.bypassed_above("outer"));
        assert!(!sgs.bypasses("gate"));
        assert!(sgs.bypasses("comp"));
        assert!(sgs.bypasses("eq"));
        assert!(!sgs.bypasses("free"));
        sgs.find_mut("inner").unwrap().bypassed = false;
        sgs.find_mut("outer").unwrap().bypassed = true;
        assert!(sgs.bypasses("gate") && sgs.bypasses("comp") && sgs.bypasses("eq"));
        sgs.dissolve("outer");
        assert!(!sgs.bypasses("gate") && !sgs.bypasses("comp"));
    }

    #[test]
    fn off_reaches_plugins_in_nested_subgraphs_apart_from_bypass() {
        let (_, mut sgs, _) = world();
        sgs.find_mut("inner").unwrap().off = true;
        assert!(sgs.off_above("deep") && !sgs.off_above("inner"));
        assert!(!sgs.stops("gate") && sgs.stops("comp") && sgs.stops("eq") && !sgs.stops("free"));
        assert!(!sgs.bypasses("comp") && !sgs.bypassed_above("deep"));
        sgs.find_mut("inner").unwrap().off = false;
        sgs.find_mut("outer").unwrap().bypassed = true;
        assert!(!sgs.stops("gate") && !sgs.stops("eq"));
    }

    #[test]
    fn bypass_survives_a_parent_loop() {
        let (_, mut sgs, _) = world();
        sgs.find_mut("outer").unwrap().parent = Some("deep".into());
        assert!(!sgs.bypasses("eq"));
        sgs.find_mut("deep").unwrap().bypassed = true;
        assert!(sgs.bypasses("gate"));
    }
}
