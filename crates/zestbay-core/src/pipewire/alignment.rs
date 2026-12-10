use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use super::types::ObjectId;

const MAX_PASSES: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flow {
    Ends,
    Listens,
    Through,
    Plugin { latency: u32 },
}

impl Flow {
    fn passes_on(self) -> bool {
        matches!(self, Flow::Through | Flow::Plugin { .. })
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Wire {
    pub from: ObjectId,
    pub to: ObjectId,
}

#[derive(Debug, Clone)]
pub struct Stage {
    pub flow: Flow,
    pub inputs: Vec<ObjectId>,
    pub outputs: Vec<ObjectId>,
    pub feeds: Vec<ObjectId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PortPlace {
    pub node: ObjectId,
    pub pair: String,
}

#[derive(Debug, Default)]
pub struct Graph {
    pub stages: HashMap<ObjectId, Stage>,
    pub places: HashMap<ObjectId, PortPlace>,
    pub wires: Vec<Wire>,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct PortDelays {
    pub inputs: Vec<u32>,
    pub outputs: Vec<u32>,
}

impl PortDelays {
    pub fn is_zero(&self) -> bool {
        self.inputs.iter().chain(&self.outputs).all(|&d| d == 0)
    }

    pub fn largest(&self) -> u32 {
        let most = |list: &[u32]| list.iter().copied().max().unwrap_or(0);
        most(&self.inputs) + most(&self.outputs)
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Plan {
    pub delays: BTreeMap<ObjectId, PortDelays>,
    pub uneven: BTreeMap<ObjectId, u32>,
}

type Arrivals = BTreeMap<PortPlace, u32>;

pub fn plan(graph: &Graph, longest: u32) -> Plan {
    let mut plan = Plan::default();
    let late = |stage: &Stage| matches!(stage.flow, Flow::Plugin { latency } if latency > 0);
    if !graph.stages.values().any(late) {
        return plan;
    }
    let mut planner = Planner::new(graph, longest);
    let slack = planner.settle();
    for (&node, stage) in &graph.stages {
        if !matches!(stage.flow, Flow::Plugin { .. }) {
            continue;
        }
        let of = |ports: &[ObjectId]| ports.iter().map(|p| planner.delay(*p)).collect();
        let delays = PortDelays {
            inputs: of(&stage.inputs),
            outputs: of(&stage.outputs),
        };
        if !delays.is_zero() {
            plan.delays.insert(node, delays);
        }
    }
    for (index, missing) in slack.into_iter().enumerate() {
        if missing > 0
            && let Some(place) = graph.places.get(&planner.wires[index].to)
        {
            let worst = plan.uneven.entry(place.node).or_default();
            *worst = (*worst).max(missing);
        }
    }
    plan
}

struct Planner<'a> {
    graph: &'a Graph,
    wires: Vec<Wire>,
    onlookers: Vec<bool>,
    order: Vec<ObjectId>,
    delays: HashMap<ObjectId, u32>,
    longest: u32,
}

impl<'a> Planner<'a> {
    fn new(graph: &'a Graph, longest: u32) -> Self {
        let wires: Vec<Wire> = graph
            .wires
            .iter()
            .copied()
            .filter(|w| graph.places.contains_key(&w.from) && graph.places.contains_key(&w.to))
            .collect();
        let (order, looped) = flow_order(graph, &wires);
        let node_of = |port: &ObjectId| graph.places[port].node;
        let wires: Vec<Wire> = wires
            .into_iter()
            .filter(|w| !looped.contains(&(node_of(&w.from), node_of(&w.to))))
            .collect();
        let heard: HashSet<ObjectId> = wires.iter().map(|w| node_of(&w.from)).collect();
        let onlookers = wires
            .iter()
            .map(|w| {
                let node = node_of(&w.to);
                match graph.stages.get(&node).map(|s| s.flow) {
                    Some(Flow::Listens) => true,
                    Some(Flow::Plugin { .. }) => !heard.contains(&node),
                    _ => false,
                }
            })
            .collect();
        Self {
            graph,
            wires,
            onlookers,
            order,
            delays: HashMap::new(),
            longest,
        }
    }

    fn delay(&self, port: ObjectId) -> u32 {
        self.delays.get(&port).copied().unwrap_or(0)
    }

    fn settle(&mut self) -> Vec<u32> {
        let mut slack = self.slack();
        for _ in 0..MAX_PASSES {
            if !self.absorb(&mut slack) {
                break;
            }
            slack = self.slack();
        }
        slack
    }

    fn arrivals(&self) -> Vec<Arrivals> {
        let mut into: HashMap<ObjectId, Vec<usize>> = HashMap::new();
        let mut out_of: HashMap<ObjectId, Vec<usize>> = HashMap::new();
        for (index, wire) in self.wires.iter().enumerate() {
            into.entry(self.graph.places[&wire.to].node).or_default().push(index);
            out_of.entry(self.graph.places[&wire.from].node).or_default().push(index);
        }
        let mut at: Vec<Arrivals> = vec![Arrivals::new(); self.wires.len()];
        let mut handed: HashMap<ObjectId, Arrivals> = HashMap::new();
        for node in &self.order {
            let flow = self.graph.stages.get(node).map_or(Flow::Ends, |s| s.flow);
            let mut inside = handed.remove(node).unwrap_or_default();
            if flow.passes_on() {
                for &index in into.get(node).into_iter().flatten() {
                    keep_latest(&mut inside, &at[index]);
                }
            }
            let latency = match flow {
                Flow::Plugin { latency } => latency,
                _ => 0,
            };
            for &index in out_of.get(node).into_iter().flatten() {
                let wire = self.wires[index];
                let before = self.delay(wire.from) + self.delay(wire.to) + latency;
                at[index] = if inside.is_empty() {
                    let origin = PortPlace {
                        node: *node,
                        pair: String::new(),
                    };
                    Arrivals::from([(origin, before)])
                } else {
                    inside.iter().map(|(o, t)| (o.clone(), t + before)).collect()
                };
            }
            if let Some(stage) = self.graph.stages.get(node) {
                for next in &stage.feeds {
                    keep_latest(handed.entry(*next).or_default(), &inside);
                }
            }
        }
        at
    }

    fn slack(&self) -> Vec<u32> {
        let at = self.arrivals();
        let mut meeting: BTreeMap<PortPlace, Vec<usize>> = BTreeMap::new();
        for (index, wire) in self.wires.iter().enumerate() {
            let place = &self.graph.places[&wire.to];
            let plugin = matches!(
                self.graph.stages.get(&place.node).map(|s| s.flow),
                Some(Flow::Plugin { .. })
            );
            let pair = if plugin { String::new() } else { place.pair.clone() };
            meeting
                .entry(PortPlace { node: place.node, pair })
                .or_default()
                .push(index);
        }
        let mut slack = vec![0; self.wires.len()];
        for wires in meeting.values() {
            let mut latest: BTreeMap<&PortPlace, (u32, usize)> = BTreeMap::new();
            for &index in wires {
                for (origin, &time) in &at[index] {
                    let entry = latest.entry(origin).or_insert((time, 0));
                    entry.0 = entry.0.max(time);
                    entry.1 += 1;
                }
            }
            for &index in wires {
                slack[index] = at[index]
                    .iter()
                    .filter(|(origin, _)| latest[origin].1 > 1)
                    .map(|(origin, &time)| latest[origin].0 - time)
                    .min()
                    .unwrap_or(0);
            }
        }
        slack
    }

    fn absorb(&mut self, slack: &mut [u32]) -> bool {
        let mut changed = false;
        for side in [|w: &Wire| w.from, |w: &Wire| w.to] {
            let mut shared: BTreeMap<ObjectId, (bool, u32)> = BTreeMap::new();
            for (index, (wire, &left)) in self.wires.iter().zip(slack.iter()).enumerate() {
                let onlooker = self.onlookers[index];
                let (soft, least) = shared.entry(side(wire)).or_insert((onlooker, left));
                match (*soft, onlooker) {
                    (false, true) => {}
                    (true, false) => (*soft, *least) = (false, left),
                    _ => *least = (*least).min(left),
                }
            }
            for (port, (_, extra)) in shared {
                let node = self.graph.places[&port].node;
                let delays_audio = matches!(
                    self.graph.stages.get(&node).map(|s| s.flow),
                    Some(Flow::Plugin { .. })
                );
                let now = self.delay(port);
                let extra = extra.min(self.longest.saturating_sub(now));
                if !delays_audio || extra == 0 {
                    continue;
                }
                self.delays.insert(port, now + extra);
                for (wire, left) in self.wires.iter().zip(slack.iter_mut()) {
                    if side(wire) == port {
                        *left = left.saturating_sub(extra);
                    }
                }
                changed = true;
            }
        }
        changed
    }
}

fn keep_latest(into: &mut Arrivals, from: &Arrivals) {
    for (origin, &time) in from {
        let entry = into.entry(origin.clone()).or_insert(time);
        *entry = (*entry).max(time);
    }
}

fn flow_order(
    graph: &Graph,
    wires: &[Wire],
) -> (Vec<ObjectId>, HashSet<(ObjectId, ObjectId)>) {
    let mut next: BTreeMap<ObjectId, BTreeSet<ObjectId>> = BTreeMap::new();
    for wire in wires {
        let from = graph.places[&wire.from].node;
        let to = graph.places[&wire.to].node;
        let onward = next.entry(from).or_default();
        if graph.stages.get(&to).is_some_and(|s| s.flow.passes_on()) {
            onward.insert(to);
        }
        next.entry(to).or_default();
    }
    for (node, after) in next.iter_mut() {
        if let Some(stage) = graph.stages.get(node) {
            after.extend(stage.feeds.iter().copied());
        }
    }
    let nodes: Vec<ObjectId> = next.keys().copied().collect();
    let mut seen: HashMap<ObjectId, bool> = HashMap::new();
    let mut looped = HashSet::new();
    let mut order = Vec::new();
    for root in nodes {
        if seen.contains_key(&root) {
            continue;
        }
        seen.insert(root, true);
        let mut path = vec![(root, successors(&next, root))];
        while let Some((node, rest)) = path.last_mut() {
            let node = *node;
            match rest.pop() {
                Some(to) => match seen.get(&to) {
                    Some(true) => {
                        looped.insert((node, to));
                    }
                    Some(false) => {}
                    None => {
                        seen.insert(to, true);
                        path.push((to, successors(&next, to)));
                    }
                },
                None => {
                    seen.insert(node, false);
                    order.push(node);
                    path.pop();
                }
            }
        }
    }
    order.reverse();
    (order, looped)
}

fn successors(next: &BTreeMap<ObjectId, BTreeSet<ObjectId>>, node: ObjectId) -> Vec<ObjectId> {
    next.get(&node).into_iter().flatten().copied().collect()
}

pub fn stereo_pair(name: &str, channel: Option<&str>) -> String {
    let channel = channel.unwrap_or_else(|| name.rsplit('_').next().unwrap_or(name));
    let digits = channel.trim_start_matches(|c: char| !c.is_ascii_digit());
    if let Ok(number) = digits.parse::<u32>() {
        let from_zero = channel.starts_with("AUX") || name.starts_with("output_") || name.starts_with("input_");
        let index = if from_zero { number } else { number.saturating_sub(1) };
        return format!("#{}", index / 2);
    }
    match channel.strip_suffix(['L', 'R']) {
        Some(stem) => stem.to_string(),
        None => channel.to_string(),
    }
}

#[cfg(test)]
mod tests;
