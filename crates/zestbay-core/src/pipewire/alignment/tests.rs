use super::*;

const LONGEST: u32 = 1 << 17;

#[derive(Default)]
struct Rig {
    graph: Graph,
    ports: HashMap<String, ObjectId>,
    nodes: HashMap<String, ObjectId>,
}

impl Rig {
    fn node(&mut self, name: &str, flow: Flow, inputs: &[&str], outputs: &[&str]) -> &mut Self {
        let node = 1000 + self.nodes.len() as ObjectId;
        self.nodes.insert(name.into(), node);
        let mut add = |port: &&str| {
            let id = 1 + self.ports.len() as ObjectId;
            self.ports.insert(format!("{name}.{port}"), id);
            let place = PortPlace { node, pair: stereo_pair(port, None) };
            self.graph.places.insert(id, place);
            id
        };
        let inputs = inputs.iter().map(&mut add).collect();
        let outputs = outputs.iter().map(&mut add).collect();
        let stage = Stage { flow, inputs, outputs, feeds: Vec::new() };
        self.graph.stages.insert(node, stage);
        self
    }

    fn source(&mut self, name: &str) -> &mut Self {
        self.node(name, Flow::Ends, &[], &["FL", "FR"])
    }

    fn sink(&mut self, name: &str) -> &mut Self {
        self.node(name, Flow::Ends, &["FL", "FR", "RL", "RR"], &[])
    }

    fn plugin(&mut self, name: &str, latency: u32) -> &mut Self {
        self.node(name, Flow::Plugin { latency }, &["in_1", "in_2"], &["out_1", "out_2"])
    }

    fn wire(&mut self, from: &str, to: &str) -> &mut Self {
        let wire = Wire { from: self.ports[from], to: self.ports[to] };
        self.graph.wires.push(wire);
        self
    }

    fn stereo(&mut self, from: &str, to: &str) -> &mut Self {
        let pick = |rig: &Rig, name: &str, plugin: [&str; 2]| {
            let ours = rig.ports.contains_key(&format!("{name}.{}", plugin[0]));
            let names = if ours { plugin } else { ["FL", "FR"] };
            names.map(|port| format!("{name}.{port}"))
        };
        let [fl, fr] = pick(self, from, ["out_1", "out_2"]);
        let [tl, tr] = pick(self, to, ["in_1", "in_2"]);
        self.wire(&fl, &tl).wire(&fr, &tr)
    }

    fn plan(&self) -> Plan {
        plan(&self.graph, LONGEST)
    }

    fn delays(&self, name: &str) -> (Vec<u32>, Vec<u32>) {
        let found = self.plan().delays.get(&self.nodes[name]).cloned().unwrap_or_default();
        (found.inputs, found.outputs)
    }
}

#[test]
fn a_single_chain_is_left_alone() {
    let mut rig = Rig::default();
    rig.source("app").plugin("eq", 512).plugin("comp", 64).sink("out");
    rig.stereo("app", "eq").stereo("eq", "comp").stereo("comp", "out");
    assert_eq!(rig.plan(), Plan::default());
}

#[test]
fn the_quicker_of_two_branches_waits_at_its_outputs() {
    let mut rig = Rig::default();
    rig.source("app").plugin("slow", 512).plugin("quick", 100).sink("out");
    rig.stereo("app", "slow").stereo("app", "quick");
    rig.stereo("slow", "out").stereo("quick", "out");
    assert_eq!(rig.delays("quick"), (vec![0, 0], vec![412, 412]));
    assert_eq!(rig.delays("slow"), (vec![], vec![]));
    assert!(rig.plan().uneven.is_empty());
}

#[test]
fn a_dry_side_chain_input_waits_inside_the_plugin_it_enters() {
    let mut rig = Rig::default();
    rig.source("app").plugin("slow", 300);
    rig.node("duck", Flow::Plugin { latency: 0 }, &["in_1", "in_2", "key"], &["out_1", "out_2"]);
    rig.stereo("app", "slow").stereo("slow", "duck").wire("app.FL", "duck.key");
    assert_eq!(rig.delays("duck"), (vec![0, 0, 300], vec![0, 0]));
}

#[test]
fn a_dry_wire_to_a_device_is_reported_because_nothing_can_hold_it_back() {
    let mut rig = Rig::default();
    rig.source("app").plugin("slow", 300).sink("out");
    rig.stereo("app", "slow").stereo("slow", "out").stereo("app", "out");
    let plan = rig.plan();
    assert!(plan.delays.is_empty());
    assert_eq!(plan.uneven, BTreeMap::from([(rig.nodes["out"], 300)]));
}

#[test]
fn unrelated_sources_on_one_device_never_slow_each_other() {
    let mut rig = Rig::default();
    rig.source("music").source("mic").plugin("slow", 8192).plugin("strip", 0).sink("out");
    rig.stereo("music", "slow").stereo("slow", "out");
    rig.stereo("mic", "strip").stereo("strip", "out");
    assert_eq!(rig.plan(), Plan::default());
}

#[test]
fn a_headphone_mix_on_other_channels_keeps_its_low_latency() {
    let mut rig = Rig::default();
    rig.source("mic").plugin("slow", 4096).plugin("strip", 0).sink("out");
    rig.stereo("mic", "slow").stereo("slow", "out").stereo("mic", "strip");
    rig.wire("strip.out_1", "out.RL").wire("strip.out_2", "out.RR");
    assert_eq!(rig.plan(), Plan::default());
}

#[test]
fn left_and_right_through_different_plugins_stay_together() {
    let mut rig = Rig::default();
    rig.source("app").plugin("left", 200).plugin("right", 0).sink("out");
    rig.wire("app.FL", "left.in_1").wire("left.out_1", "out.FL");
    rig.wire("app.FR", "right.in_1").wire("right.out_1", "out.FR");
    assert_eq!(rig.delays("right"), (vec![0, 0], vec![200, 0]));
}

#[test]
fn an_output_that_also_goes_somewhere_else_is_not_held_back() {
    let mut rig = Rig::default();
    rig.source("app").plugin("slow", 256).plugin("quick", 0).sink("out").sink("phones");
    rig.stereo("app", "slow").stereo("app", "quick");
    rig.stereo("slow", "out").stereo("quick", "out").stereo("quick", "phones");
    let plan = rig.plan();
    assert!(plan.delays.is_empty());
    assert_eq!(plan.uneven, BTreeMap::from([(rig.nodes["out"], 256)]));
}

#[test]
fn a_long_branch_is_matched_across_several_plugins() {
    let mut rig = Rig::default();
    rig.source("app").plugin("a", 100).plugin("b", 50).plugin("c", 30).plugin("mix", 10).sink("out");
    rig.stereo("app", "a").stereo("a", "b").stereo("b", "mix");
    rig.stereo("app", "c").stereo("c", "mix").stereo("mix", "out");
    assert_eq!(rig.delays("c"), (vec![0, 0], vec![120, 120]));
    assert!(rig.delays("mix").0.is_empty());
}

#[test]
fn branches_that_meet_twice_are_each_matched() {
    let mut rig = Rig::default();
    rig.source("app").plugin("a", 100).plugin("b", 0).plugin("bus", 40).plugin("par", 0).sink("out");
    rig.stereo("app", "a").stereo("app", "b").stereo("app", "par");
    rig.stereo("a", "bus").stereo("b", "bus").stereo("bus", "out").stereo("par", "out");
    assert_eq!(rig.delays("b").1, vec![100, 100]);
    assert_eq!(rig.delays("par").1, vec![140, 140]);
    assert!(rig.plan().uneven.is_empty());
}

#[test]
fn a_feedback_loop_neither_hangs_nor_grows() {
    let mut rig = Rig::default();
    rig.source("app").plugin("a", 100).plugin("b", 50).sink("out");
    rig.stereo("app", "a").stereo("a", "b").stereo("b", "a").stereo("b", "out");
    let plan = rig.plan();
    assert!(plan.delays.values().all(|d| d.largest() <= 150), "{plan:?}");
}

#[test]
fn latency_is_followed_through_virtual_devices_and_groups() {
    let mut rig = Rig::default();
    rig.source("app").plugin("slow", 80).plugin("quick", 0).sink("out");
    rig.node("sub", Flow::Through, &["in_1", "in_2"], &["out_1", "out_2"]);
    rig.node("cap", Flow::Ends, &["in_1", "in_2"], &[]);
    rig.node("play", Flow::Through, &[], &["out_1", "out_2"]);
    let play = rig.nodes["play"];
    let cap = rig.nodes["cap"];
    let stage = rig.graph.stages.get_mut(&cap).unwrap();
    stage.flow = Flow::Through;
    stage.feeds.push(play);
    rig.stereo("app", "slow").stereo("slow", "sub").stereo("sub", "cap").stereo("play", "out");
    rig.stereo("app", "quick").stereo("quick", "out");
    assert_eq!(rig.delays("quick").1, vec![80, 80]);
}

#[test]
fn a_meter_or_a_recorder_never_stops_a_branch_from_waiting() {
    let mut rig = Rig::default();
    rig.source("app").plugin("slow", 256).plugin("quick", 0).plugin("meter", 0).sink("out");
    rig.node("rec", Flow::Listens, &["FL", "FR"], &[]);
    rig.stereo("app", "slow").stereo("app", "quick");
    rig.stereo("slow", "out").stereo("quick", "out");
    rig.stereo("quick", "meter").stereo("quick", "rec");
    assert_eq!(rig.delays("quick").1, vec![256, 256]);
    assert!(rig.plan().uneven.is_empty());
}

#[test]
fn every_microphone_of_one_interface_stays_together() {
    let mut rig = Rig::default();
    rig.node("card", Flow::Ends, &[], &["AUX0", "AUX5"]);
    rig.plugin("slow", 256).plugin("quick", 0).sink("out");
    rig.wire("card.AUX0", "slow.in_1").wire("slow.out_1", "out.FL");
    rig.wire("card.AUX5", "quick.in_1").wire("quick.out_1", "out.FL");
    assert_eq!(rig.delays("quick").1, vec![256, 0]);
}

#[test]
fn an_app_that_plays_and_records_is_not_taken_for_a_loop() {
    let mut rig = Rig::default();
    rig.node("daw", Flow::Ends, &["in_1", "in_2"], &["out_1", "out_2"]);
    rig.plugin("slow", 256).plugin("quick", 0);
    rig.stereo("daw", "slow").stereo("daw", "quick");
    rig.stereo("slow", "daw").stereo("quick", "daw");
    assert_eq!(rig.delays("quick").1, vec![256, 256]);
}

#[test]
fn a_delay_never_passes_the_limit() {
    let mut rig = Rig::default();
    rig.source("app").plugin("slow", 900).plugin("quick", 0).sink("out");
    rig.stereo("app", "slow").stereo("app", "quick");
    rig.stereo("slow", "out").stereo("quick", "out");
    let plan = plan(&rig.graph, 500);
    assert_eq!(plan.delays[&rig.nodes["quick"]].outputs, vec![500, 500]);
    assert_eq!(plan.uneven[&rig.nodes["out"]], 400);
}

#[test]
fn stereo_partners_share_a_pair() {
    let pair = |name: &str, channel: Option<&str>| stereo_pair(name, channel);
    assert_eq!(pair("playback_FL", Some("FL")), pair("playback_FR", Some("FR")));
    assert_ne!(pair("playback_FL", Some("FL")), pair("playback_RL", Some("RL")));
    assert_eq!(pair("playback_AUX0", Some("AUX0")), pair("playback_AUX1", Some("AUX1")));
    assert_ne!(pair("playback_AUX1", Some("AUX1")), pair("playback_AUX2", Some("AUX2")));
    assert_eq!(pair("playback_1", None), pair("playback_2", None));
    assert_ne!(pair("playback_2", None), pair("playback_3", None));
    assert_eq!(pair("output_0", None), pair("output_1", None));
    assert_eq!(pair("output_FL", None), pair("output_FR", None));
    assert_ne!(pair("playback_FC", Some("FC")), pair("playback_FL", Some("FL")));
    assert_eq!(pair("playback_MONO", Some("MONO")), pair("playback_MONO", Some("MONO")));
}
