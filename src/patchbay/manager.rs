use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::rules::{AutoConnectRule, PortMapping, RuleAction, pattern_matches_node};
use crate::pipewire::{GraphState, Link, MediaType, Node, NodeType, ObjectId, Port, PwCommand};

mod blocks;
mod learn;
mod midi;
mod names;
mod remap;
mod routing;
mod scan;

pub use remap::EndpointMap;

const MAX_DESTROYS_PER_WINDOW: usize = 3;
const DESTROY_WINDOW: Duration = Duration::from_secs(30);

pub struct PatchbayManager {
    graph: Arc<GraphState>,
    rules: Vec<AutoConnectRule>,
    pub enabled: bool,
    pub exclusive: bool,
    pub hide_unnamed: bool,
    pub rules_dirty: bool,
    default_target: Option<String>,
    recent_destroys: HashMap<(ObjectId, ObjectId), Vec<Instant>>,
    redirects: HashMap<ObjectId, ObjectId>,
    redirect_origins: HashMap<ObjectId, ObjectId>,
    standby_ports: HashSet<ObjectId>,
    pass_through_nodes: HashSet<String>,
    awaited_nodes: HashSet<String>,
    midi: midi::DefaultMidi,
}

const MAX_REDIRECT_HOPS: usize = 8;
const MAX_PASS_THROUGH_HOPS: usize = 4;

impl PatchbayManager {
    pub fn new(graph: Arc<GraphState>) -> Self {
        Self {
            graph,
            rules: Vec::new(),
            enabled: true,
            exclusive: true,
            hide_unnamed: true,
            rules_dirty: false,
            default_target: None,
            recent_destroys: HashMap::new(),
            redirects: HashMap::new(),
            redirect_origins: HashMap::new(),
            standby_ports: HashSet::new(),
            pass_through_nodes: HashSet::new(),
            awaited_nodes: HashSet::new(),
            midi: midi::DefaultMidi::default(),
        }
    }

    pub fn set_pass_through_nodes(&mut self, names: HashSet<String>) {
        self.pass_through_nodes = names;
    }

    pub fn set_awaited_nodes(&mut self, names: HashSet<String>) {
        self.awaited_nodes = names;
    }

    pub fn set_port_redirects(
        &mut self,
        redirects: HashMap<ObjectId, ObjectId>,
        standby_ports: HashSet<ObjectId>,
    ) {
        self.redirect_origins = redirects.iter().map(|(from, to)| (*to, *from)).collect();
        self.redirects = redirects;
        self.standby_ports = standby_ports;
    }

    fn physical_port(&self, port_id: ObjectId) -> ObjectId {
        let mut id = port_id;
        for _ in 0..MAX_REDIRECT_HOPS {
            match self.redirects.get(&id) {
                Some(next) if *next != id => id = *next,
                _ => break,
            }
        }
        id
    }

    fn logical_port(&self, port_id: ObjectId) -> ObjectId {
        let mut id = port_id;
        for _ in 0..MAX_REDIRECT_HOPS {
            match self.redirect_origins.get(&id) {
                Some(prev) if *prev != id => id = *prev,
                _ => break,
            }
        }
        id
    }

    fn is_redirect_internal(&self, output_port_id: ObjectId, input_port_id: ObjectId) -> bool {
        let node_of = |port_id: ObjectId| self.graph.get_port(port_id).map(|p| p.node_id);
        let joins = |anchor: ObjectId, other: ObjectId| {
            self.redirects
                .get(&anchor)
                .and_then(|stand_in| node_of(*stand_in))
                .is_some_and(|meter_node| node_of(other) == Some(meter_node))
        };
        joins(output_port_id, input_port_id) || joins(input_port_id, output_port_id)
    }

    fn skips_redirect(&self, output_port_id: ObjectId, input_port_id: ObjectId) -> bool {
        (self.redirects.contains_key(&output_port_id)
            || self.redirects.contains_key(&input_port_id))
            && !self.is_redirect_internal(output_port_id, input_port_id)
    }

    pub fn set_rules(&mut self, rules: Vec<AutoConnectRule>) {
        self.rules = rules;
        self.rules_dirty = true;
    }

    pub fn add_rule(&mut self, rule: AutoConnectRule) {
        self.rules.push(rule);
        self.rules_dirty = true;
    }

    pub fn remove_rule(&mut self, id: &str) {
        self.rules.retain(|r| r.id != id);
        self.rules_dirty = true;
    }

    pub fn set_default_target(&mut self, name: Option<String>) {
        self.default_target = name;
    }

    pub fn rules(&self) -> &[AutoConnectRule] {
        &self.rules
    }

    pub fn toggle_rule(&mut self, id: &str) -> Option<bool> {
        if let Some(rule) = self.rules.iter_mut().find(|r| r.id == id) {
            rule.enabled = !rule.enabled;
            self.rules_dirty = true;
            Some(rule.enabled)
        } else {
            None
        }
    }

    fn is_subgraph_internal(source: &Node, target: &Node) -> bool {
        use crate::pipewire::SubgraphRole;
        source
            .subgraph
            .as_ref()
            .is_some_and(|t| t.role == SubgraphRole::In)
            || target
                .subgraph
                .as_ref()
                .is_some_and(|t| t.role == SubgraphRole::Out)
    }

    fn is_routable_node(node: &Node) -> bool {
        if node
            .subgraph
            .as_ref()
            .is_some_and(|t| t.side == crate::pipewire::SubgraphSide::Internal)
        {
            return false;
        }
        !matches!(node.media_type, Some(MediaType::Video))
    }
}

#[cfg(test)]
mod tests;
