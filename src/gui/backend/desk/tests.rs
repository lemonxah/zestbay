use iced::Rectangle;

use super::edits::Moved;
use super::*;
use crate::gui::backend::board::{Board, DefaultRole};
use crate::gui::backend::planner::Planner;
use crate::gui::backend::landing::{Aim, Drag, Drawn, Obstacle};
use crate::gui::graph::types::{BlockedPair, LinkData, NodeData, PortData};
use crate::gui::screen::with_cx;
use crate::gui::theme::Colors;

const PLUGIN: u32 = 50;
const CLICK: Point = Point::new(480.0, 240.0);

pub struct Bench {
    pub desk: Desk,
    controller: AppController,
}

pub fn plugin(id: u32, name: &str, key: &str) -> NodeData {
    NodeData {
        id,
        name: name.into(),
        kind: "Plugin".into(),
        layout_key: Some(key.into()),
        ready: true,
        ..NodeData::default()
    }
}

impl Desk {
    fn looks_of(&self) -> Vec<u32> {
        self.board.looks.keys().copied().collect()
    }
}

impl Bench {
    pub fn new() -> Self {
        let mut desk = Desk::default();
        desk.look_from(View { left: 0.0, top: 0.0, right: 1200.0, bottom: 800.0, zoom: 1.0 });
        Self { desk, controller: AppController::default() }
    }

    pub fn with(nodes: Vec<NodeData>) -> Self {
        let mut bench = Self::new();
        bench.show(nodes);
        bench
    }

    pub fn act<R>(&mut self, work: impl FnOnce(&mut Desk, &mut Ctl) -> R) -> R {
        work(&mut self.desk, &mut Pin::new(&mut self.controller))
    }

    pub fn show_graph(&mut self, graph: Graph) {
        self.act(|desk, ctl| desk.refresh(graph, ctl));
    }

    pub fn show(&mut self, nodes: Vec<NodeData>) {
        self.show_graph(Graph { nodes, ..Graph::default() });
    }

    pub fn add_gate(&mut self, id: u32) {
        self.desk.expect_plugin("Gate".into(), CLICK);
        let mut nodes = self.desk.nodes.clone();
        nodes.push(plugin(id, "Gate", "LV2:Gate"));
        self.show(nodes);
    }

    pub fn publish(&mut self, graph: &mut GraphView, cx: &mut Cx) {
        self.desk.board.look += 1;
        graph.adopt(self.desk.board.clone(), cx);
        for remark in std::mem::take(&mut self.desk.remarks) {
            remark(graph, cx);
        }
    }

    fn place(&self, id: u32) -> Point {
        self.desk.node_positions[&id]
    }

    fn overlaps(&self, id: u32) -> bool {
        let Obstacle { x, y, w, h } = self.spot(id);
        !Board::spot_is_free(x, y, w, h, &self.desk.placement_obstacles(id), 0.0)
    }

    fn spot(&self, id: u32) -> Obstacle {
        let node = self.desk.find_node_data(id).expect("the node is shown");
        let p = self.place(id);
        Obstacle { x: p.x, y: p.y, w: self.desk.get_node_width(id), h: self.desk.calculate_node_height(node) }
    }
}

#[test]
fn a_plugin_lands_on_the_click_and_not_where_an_old_one_was() {
    let mut b = Bench::new();
    b.desk.saved_layout.insert("LV2:Gate".into(), [-4000.0, 3000.0]);
    b.add_gate(PLUGIN);
    assert_eq!(b.place(PLUGIN), CLICK);
    assert_eq!(b.desk.saved_layout["LV2:Gate"], [CLICK.x, CLICK.y]);
}

#[test]
fn learning_the_plugin_format_later_does_not_move_it() {
    let mut b = Bench::new();
    b.desk.saved_layout.insert("LV2:Gate".into(), [-4000.0, 3000.0]);
    b.desk.expect_plugin("Gate".into(), CLICK);
    b.show(vec![plugin(PLUGIN, "Gate", "Plugin:Gate")]);
    b.show(vec![plugin(PLUGIN, "Gate", "LV2:Gate")]);
    assert_eq!(b.place(PLUGIN), CLICK);
    assert_eq!(b.desk.saved_layout["LV2:Gate"], [CLICK.x, CLICK.y]);
}

#[test]
fn a_taken_spot_gives_the_closest_free_one() {
    let mut b = Bench::new();
    let mut nodes = Vec::new();
    for i in 0..25u32 {
        let (name, key) = (format!("Busy {i}"), format!("LV2:Busy {i}"));
        b.desk.saved_layout.insert(key.clone(), [(i % 5) as f32 * 216.0, (i / 5) as f32 * 120.0]);
        nodes.push(plugin(i + 1, &name, &key));
    }
    b.show(nodes);
    b.add_gate(PLUGIN);
    assert!(!b.overlaps(PLUGIN));
    let Obstacle { x, y, w, h } = b.spot(PLUGIN);
    assert!(places::gap_to(CLICK, x, y, w, h) < 400.0, "{x} {y}");
}

#[test]
fn two_plugins_added_quickly_keep_their_own_spots() {
    let mut b = Bench::new();
    let second = Point::new(960.0, 480.0);
    b.desk.expect_plugin("Slow".into(), CLICK);
    b.desk.expect_plugin("Quick".into(), second);
    b.show(vec![plugin(2, "Quick", "LV2:Quick"), plugin(1, "Slow", "LV2:Slow")]);
    assert_eq!((b.place(1), b.place(2)), (CLICK, second));
}

#[test]
fn a_dropped_card_can_be_undone_and_done_again() {
    let mut b = Bench::new();
    b.add_gate(PLUGIN);
    let to = Point::new(720.0, 480.0);
    b.desk.drop_nodes(&[Moved { id: PLUGIN, from: CLICK, to }]);
    assert_eq!(b.place(PLUGIN), to);
    assert_eq!(b.desk.saved_layout["LV2:Gate"], [to.x, to.y]);
    b.act(|desk, ctl| desk.undo(ctl));
    assert_eq!(b.place(PLUGIN), CLICK);
    b.act(|desk, ctl| desk.redo(ctl));
    assert_eq!(b.place(PLUGIN), to);
}

#[test]
fn a_card_dropped_on_another_one_is_moved_off_it() {
    let mut b = Bench::with(vec![plugin(1, "Busy", "LV2:Busy")]);
    b.add_gate(PLUGIN);
    let to = b.place(1);
    b.desk.drop_nodes(&[Moved { id: PLUGIN, from: CLICK, to }]);
    assert!(!b.overlaps(PLUGIN));
}

#[test]
fn arrow_keys_in_a_row_are_one_undo_step_and_one_save() {
    let mut b = Bench::new();
    b.add_gate(PLUGIN);
    b.desk.unsaved = Unsaved::default();
    for _ in 0..3 {
        b.desk.nudge(&[PLUGIN], 1.0, 0.0, false);
    }
    assert!(!b.desk.unsaved.layout);
    let wake = b.desk.next_deadline().expect("the move is saved later");
    b.act(|desk, ctl| desk.tick(wake, ctl));
    assert!(b.desk.unsaved.layout && b.desk.next_deadline().is_none());
    assert_eq!(b.place(PLUGIN), Point::new(CLICK.x + 72.0, CLICK.y));
    b.act(|desk, ctl| desk.undo(ctl));
    assert_eq!(b.place(PLUGIN), CLICK);
}

#[test]
fn hidden_cards_come_back_with_undo() {
    let mut b = Bench::new();
    b.add_gate(PLUGIN);
    b.desk.hide(vec!["LV2:Gate".into()]);
    assert!(b.desk.node_id_is_hidden(PLUGIN) && b.desk.unsaved.hidden);
    b.act(|desk, ctl| desk.undo(ctl));
    assert!(!b.desk.node_id_is_hidden(PLUGIN));
}

#[test]
fn hidden_cards_are_listed_and_come_back_one_at_a_time() {
    let card = |id, name: &str| plugin(id, name, &format!("LV2:{name}"));
    let mut meter = card(4, "Meter");
    meter.meter_channels = Some(1);
    let mut b = Bench::with(vec![card(1, "gate"), card(2, "Echo"), card(3, "Shown"), meter]);
    b.desk.docked_meters.insert("LV2:Meter".into(), "source".into());
    b.desk.hide(["LV2:gate", "LV2:Echo", "LV2:Meter", "LV2:Unplugged"].map(String::from).into());
    let names = |b: &Bench| b.desk.hidden_cards().iter().map(|n| n.name.clone()).collect::<Vec<_>>();
    assert_eq!(names(&b), ["Echo", "gate"]);
    b.desk.unsaved.hidden = false;
    b.desk.unhide("LV2:Echo");
    assert_eq!(names(&b), ["gate"]);
    assert!(b.desk.unsaved.hidden && !b.desk.node_id_is_hidden(2) && b.desk.docked_meters.contains_key("LV2:Meter"));
}

#[test]
fn a_new_session_starts_with_its_own_places() {
    let mut b = Bench::new();
    b.add_gate(PLUGIN);
    b.desk.drop_nodes(&[Moved { id: PLUGIN, from: CLICK, to: Point::ORIGIN }]);
    let places = BTreeMap::from([("LV2:Gate".to_string(), [96.0, 48.0])]);
    b.desk.open(Layout { places, ..Layout::default() }, 1);
    b.show(vec![plugin(PLUGIN, "Gate", "LV2:Gate")]);
    assert_eq!((b.desk.session, b.place(PLUGIN)), (1, Point::new(96.0, 48.0)));
    b.act(|desk, ctl| desk.undo(ctl));
    assert_eq!(b.place(PLUGIN), Point::new(96.0, 48.0));
}

#[test]
fn a_card_in_the_hand_stays_there_until_the_drop_is_answered() {
    with_cx(|cx| {
        let mut b = Bench::new();
        let mut g = GraphView::new(Colors::resolve("zest", true));
        g.bounds = Rectangle { x: 0.0, y: 0.0, width: 1200.0, height: 800.0 };
        b.add_gate(PLUGIN);
        b.publish(&mut g, cx);
        let on = |p: Point| Point::new(p.x + 60.0, p.y + 12.0);
        let to = Point::new(720.0, 480.0);
        g.press_node(PLUGIN, on(CLICK));
        g.drag_cards(on(to));
        Planner::default().answer(g.take_asks().into_iter(), |news| g.show_landing(news.landing.unwrap(), cx));
        let mut nodes = b.desk.nodes.clone();
        nodes.push(plugin(1, "Busy", "LV2:Busy"));
        b.show(nodes);
        b.publish(&mut g, cx);
        assert_eq!(g.node_positions[&PLUGIN], to);
        g.finish_drag(cx);
        b.publish(&mut g, cx);
        assert_eq!(g.node_positions[&PLUGIN], to);
        b.desk.drop_nodes(&[Moved { id: PLUGIN, from: CLICK, to }]);
        b.desk.remark(|graph, _| graph.drop_settled(&[PLUGIN]));
        b.desk.node_positions.insert(PLUGIN, Point::new(744.0, 480.0));
        b.publish(&mut g, cx);
        assert_eq!(g.node_positions[&PLUGIN], Point::new(744.0, 480.0));
        assert!(g.held.is_empty());
    });
}

#[test]
fn deleting_asks_before_a_node_is_removed_or_hidden() {
    let device = NodeData { id: 3, name: "Speakers".into(), kind: "Sink".into(), layout_key: Some("Sink:Out".into()), ..NodeData::default() };
    let mut bench = Bench::with(vec![plugin(1, "Gate", "LV2:Gate"), device.clone(), plugin(2, "Echo", "LV2:Echo")]);
    let link = |id, from, to| LinkData { id, output_node_id: from, input_node_id: to, ..LinkData::default() };
    let nodes = bench.desk.nodes.clone();
    bench.show_graph(Graph { nodes, links: vec![link(10, 1, 3), link(11, 2, 3)], ..Graph::default() });
    let pair = |target, rule: &str| BlockedPair { source: 1, target, rule_id: rule.into(), label: rule.into() };
    let blocked = [pair(3, "a"), pair(2, "a"), pair(3, "b")];
    let chosen = Chosen { nodes: vec![1, 3, 99], links: vec![10, 11, 98], rules: vec![blocked[0].clone()] };

    let plan = bench.desk.plan_delete(&chosen, &blocked);
    assert_eq!((plan.plugins, plan.hide, plan.links), (vec![1], vec!["Sink:Out".to_string()], vec![11]));
    assert_eq!((plan.rules.len(), plan.also_unblocked), (1, 1));
    assert_eq!(plan.lines.first().map(String::as_str), Some("Remove 1 plugin"));
    assert_eq!(plan.lines.len(), 4);

    let chosen = Chosen { nodes: vec![1], ..Chosen::default() };
    assert!(matches!(bench.act(|desk, ctl| desk.delete_chosen(&chosen, ctl)), Deletion::Confirm(_)));
    let chosen = Chosen { nodes: vec![3], ..Chosen::default() };
    let Deletion::Confirm(plan) = bench.act(|desk, ctl| desk.delete_chosen(&chosen, ctl)) else {
        panic!("a device was hidden without asking");
    };
    assert!(plan.only_hides() && plan.lines[0].starts_with("Hide \u{201c}Speakers\u{201d}"));
    assert!(!bench.desk.is_hidden_key(Some("Sink:Out")));
    bench.act(|desk, ctl| desk.delete(*plan, ctl));
    assert!(bench.desk.is_hidden_key(Some("Sink:Out")));
    let chosen = Chosen { links: vec![10], ..Chosen::default() };
    assert_eq!(bench.act(|desk, ctl| desk.delete_chosen(&chosen, ctl)), Deletion::Done);
    assert_eq!(bench.act(|desk, ctl| desk.delete_chosen(&Chosen::default(), ctl)), Deletion::Nothing);
}

fn pull(id: u32, from: Point, x: f32, y: f32) -> Drag {
    let on = Point::new(from.x + 20.0, from.y + 10.0);
    let seen = Rectangle { x: 0.0, y: 0.0, width: 1200.0, height: 800.0 };
    let pointer = Point::new(on.x + x, on.y + y);
    Drag { turn: 1, cards: [(id, from)].into(), from: on, pointer, guides: true, seen, moved: true }
}

#[test]
fn the_backend_decides_where_a_dropped_card_lands() {
    let mut b = Bench::new();
    b.add_gate(PLUGIN);
    b.act(|desk, ctl| desk.drop_cards(&pull(PLUGIN, CLICK, 50.0, 10.0), &[], ctl));
    assert_eq!(b.place(PLUGIN), Point::new(528.0, 240.0));
    b.act(|desk, ctl| desk.undo(ctl));
    assert_eq!(b.place(PLUGIN), CLICK);

    let off_grid = Point::new(485.0, 243.0);
    b.desk.node_positions.insert(PLUGIN, off_grid);
    let click = Drag { moved: false, ..pull(PLUGIN, off_grid, 0.0, 0.0) };
    b.act(|desk, ctl| desk.drop_cards(&click, &[], ctl));
    assert_eq!(b.place(PLUGIN), off_grid);
}

#[test]
fn guides_line_a_card_up_with_the_ones_in_view() {
    let mut b = Bench::with(vec![plugin(1, "Busy", "LV2:Busy")]);
    b.add_gate(PLUGIN);
    b.desk.snap_to_grid = false;
    b.desk.node_positions.insert(1, Point::new(100.0, 500.0));
    let start = Point::new(400.0, 100.0);
    let near = b.desk.land(&pull(PLUGIN, start, -297.0, 40.0), &[]);
    assert_eq!((near.places[&PLUGIN], near.lines.len()), (Point::new(100.0, 140.0), 1));
    let free = b.desk.land(&Drag { guides: false, ..pull(PLUGIN, start, -297.0, 40.0) }, &[]);
    assert_eq!((free.places[&PLUGIN], free.lines.len()), (Point::new(103.0, 140.0), 0));
    let hidden = Drag { seen: Rectangle::default(), ..pull(PLUGIN, start, -297.0, 40.0) };
    assert!(b.desk.land(&hidden, &[]).lines.is_empty());
}

#[test]
fn connecting_all_pairs_the_ports_below_the_drop() {
    let port = |id, direction: &str, media: &str| PortData {
        id,
        name: format!("port {id}"),
        direction: direction.into(),
        media_type: media.into(),
        ..PortData::default()
    };
    let outs = vec![port(10, "Output", "Audio"), port(11, "Output", "Audio"), port(12, "Output", "Midi")];
    let ins = vec![port(20, "Input", "Audio"), port(21, "Input", "Audio"), port(22, "Input", "Audio")];
    let mut b = Bench::new();
    let nodes = vec![plugin(1, "A", "LV2:A"), plugin(2, "B", "LV2:B")];
    b.show_graph(Graph { nodes, ports: [(1, outs), (2, ins)].into(), ..Graph::default() });
    assert_eq!(b.desk.connect_all_pairs(10, 20), [(10, 20), (11, 21)]);
    assert_eq!(b.desk.connect_all_pairs(10, 22), [(10, 22)]);
    assert_eq!(b.desk.connect_all_pairs(21, 10), [(20, 10), (21, 11)]);
    assert!(b.desk.connect_all_pairs(10, 11).is_empty());
    let reach = b.desk.reach(10);
    assert_eq!((reach.sources, reach.targets), (vec![10, 11], [20, 21, 22].into()));
    b.act(|desk, ctl| {
        let aim = desk.aim(10, 20, true, ctl);
        assert_eq!(aim.pairs.iter().map(|p| (p.from, p.to, p.blocked)).collect::<Vec<_>>(), [(10, 20, false), (11, 21, false)]);
        assert_eq!(desk.aim(10, 20, false, ctl), Aim::default());
    });
    assert_eq!(b.desk.wire_between(20, 10).map(|w| (w.from, w.to)), Some((10, 20)));
    assert_eq!(b.desk.wire_between(10, 11), None);
}

#[test]
fn a_plugin_lands_on_the_audio_wire_under_it() {
    let link = |id, out, inp| LinkData { id, output_node_id: 1, input_node_id: 2, output_port_id: out, input_port_id: inp, ..LinkData::default() };
    let mut b = Bench::new();
    b.add_gate(PLUGIN);
    let mut nodes = b.desk.nodes.clone();
    nodes.extend([plugin(1, "A", "LV2:A"), plugin(2, "B", "LV2:B")]);
    b.show_graph(Graph { nodes, links: vec![link(7, 10, 20), link(8, 11, 21)], ..Graph::default() });
    b.desk.port_media_types = [(10, "Audio"), (20, "Audio"), (11, "Midi"), (21, "Midi")].map(|(id, kind)| (id, kind.to_string())).into();
    let line = |link, y| Drawn { link, cards: [1, 2], line: vec![[0.0, y], [1200.0, y]] };
    let wires = [line(7, 420.0), line(8, 410.0)];
    let drag = Drag { guides: false, ..pull(PLUGIN, Point::ORIGIN, 480.0, 384.0) };
    let over = b.desk.land(&drag, &wires);
    assert_eq!((over.places[&PLUGIN], over.link), (Point::new(480.0, 384.0), Some(7)));
    let away = Drag { pointer: drag.from, ..drag.clone() };
    assert_eq!(b.desk.land(&away, &wires).link, None);
    let own = [Drawn { cards: [PLUGIN, 2], ..line(7, 420.0) }];
    assert_eq!(b.desk.land(&drag, &own).link, None);
}

#[test]
fn a_new_drag_puts_back_the_card_of_one_that_never_ended() {
    with_cx(|cx| {
        let mut b = Bench::with(vec![plugin(1, "Busy", "LV2:Busy")]);
        b.add_gate(PLUGIN);
        let mut g = GraphView::new(Colors::resolve("zest", true));
        g.bounds = Rectangle { x: 0.0, y: 0.0, width: 1200.0, height: 800.0 };
        b.publish(&mut g, cx);
        let home = g.node_positions[&1];
        g.press_node(1, home);
        g.drag_cards(Point::new(home.x + 240.0, home.y + 240.0));
        Planner::default().answer(g.take_asks().into_iter(), |news| g.show_landing(news.landing.unwrap(), cx));
        assert_ne!(g.node_positions[&1], home);
        g.press_node(PLUGIN, CLICK);
        assert_eq!(g.node_positions[&1], home);
        g.finish_drag(cx);
        assert_eq!(g.held.keys().copied().collect::<Vec<_>>(), [PLUGIN]);
    });
}

fn group(id: u32, sg: &str, name: &str) -> NodeData {
    NodeData {
        id,
        name: name.into(),
        kind: "Subgraph".into(),
        layout_key: Some(format!("Subgraph:{sg}")),
        subgraph_id: Some(sg.into()),
        ready: true,
        ..NodeData::default()
    }
}

fn wired_group() -> Graph {
    let port = |id: u32, direction: &str| PortData {
        id,
        node_id: 1,
        name: format!("port {id}"),
        direction: direction.into(),
        media_type: "Audio".into(),
        ..PortData::default()
    };
    Graph {
        nodes: vec![group(1, "sg-a", "group a"), group(2, "sg-b", "group b")],
        ports: HashMap::from([(1, vec![port(10, "Input"), port(11, "Output")])]),
        ..Graph::default()
    }
}

fn cards(json: &str) -> Vec<(String, zestbay_ctl::Card)> {
    vec![("chains".into(), serde_json::from_str(json).unwrap())]
}

const GROUP_CARD: &str = r#"{"subgraph":"sg-a","width":336,"inputs":["IN"],"outputs":["OUT"],
    "header":[{"id":"power","label":"ON","tip":"Turn it off"}],
    "center":[{"id":"next","label":"Choice 0"},{"kind":"text","label":"hint"}],
    "rows":[[{"id":"a","label":"A"},{"id":"b","label":"B","enabled":false}]],
    "footer":[{"label":"Open","action":"open"}],"click":"card","hide":["pin","tags"]}"#;

#[test]
fn an_extension_card_changes_only_its_own_node_and_goes_away_again() {
    let mut b = Bench::new();
    b.show_graph(wired_group());
    let plain = b.desk.board.clone();
    b.desk.set_cards(cards(GROUP_CARD));
    assert_eq!(b.desk.looks_of(), [1]);
    assert_eq!(b.desk.get_node_width(1), 336.0);
    assert_eq!(b.desk.node_layouts[&1].inputs[0].name, "IN");
    assert_eq!(b.desk.port_by_id(10).unwrap().name, "port 10");
    assert!(b.desk.node_heights[&1] > plain.node_heights[&1]);
    assert_eq!(b.desk.node_heights[&2], plain.node_heights[&2]);
    b.show_graph(wired_group());
    assert_eq!(b.desk.looks_of(), [1]);
    b.desk.set_cards(Vec::new());
    assert!(b.desk.board.looks_like(&plain));
}

#[test]
fn a_card_for_one_node_wins_over_a_card_for_its_kind() {
    let mut b = Bench::new();
    b.show_graph(wired_group());
    let mut both = cards(r#"{"nodes":["subgraph"],"title":"any"}"#);
    both.extend(cards(r#"{"node":"Subgraph:sg-b","title":"this one"}"#));
    b.desk.set_cards(both);
    let title = |id| b.desk.card_title(b.desk.find_node_data(id).unwrap());
    assert_eq!((title(1), title(2)), ("any".into(), "this one".into()));
}

#[test]
fn card_parts_stay_inside_the_card_and_answer_to_the_mouse() {
    use crate::gui::graph::types::Button;
    let mut b = Bench::new();
    b.show_graph(wired_group());
    b.desk.set_cards(cards(GROUP_CARD));
    let mut graph = GraphView::new(Colors::resolve("zest", true));
    with_cx(|cx| {
        b.publish(&mut graph, cx);
        graph.prepare();
        let node = graph.find_node_data(1).unwrap().clone();
        let at = graph.node_positions[&1];
        let lay = graph.node_layout(&node);
        let card = Rectangle { x: at.x, y: at.y, width: graph.get_node_width(1), height: lay.height };
        let placed: Vec<_> = graph.placed_parts(&node, &lay, at.x, at.y).into_iter().map(|p| (p.spot, p.rect, p.part.clone())).collect();
        assert_eq!(placed.len(), 6);
        for (i, (spot, r, part)) in placed.iter().enumerate() {
            let inside = r.x >= card.x && r.y >= card.y && r.x + r.width <= card.x + card.width && r.y + r.height <= card.y + card.height;
            assert!(inside, "{part:?} {r:?} {card:?}");
            assert!(placed[i + 1..].iter().all(|(_, other, _)| !r.intersects(other)), "{part:?}");
            let mid = graph.to_screen(r.center_x(), r.center_y());
            let hit = graph.find_button_at(mid.x, mid.y).map(|h| h.button);
            let works = part.enabled && part.kind == zestbay_ctl::CardPartKind::Button;
            assert_eq!(hit, works.then_some(Button::Card(*spot)), "{part:?}");
        }
        assert!(graph.card_clicks(1) && !graph.card_clicks(2));
        assert_eq!(graph.card_tip(1, placed[0].0).unwrap().0, "Turn it off");
    });
}

#[test]
fn a_midi_device_becomes_the_midi_default_and_leaves_the_audio_one() {
    let port = |id: u32, node_id: u32, direction: &str, media: &str| PortData {
        id,
        node_id,
        direction: direction.into(),
        media_type: media.into(),
        ..PortData::default()
    };
    let card = |id: u32, kind: &str, media: &str, key: &str| NodeData {
        kind: kind.into(),
        media_type: media.into(),
        ..plugin(id, key, key)
    };
    let nodes = vec![
        card(1, "Duplex", "Midi", "MidiBridge:Piano"),
        card(2, "Sink", "Midi", "MidiBridge:Module"),
        card(3, "Sink", "Audio", "Sink:Speakers"),
        card(4, "Plugin", "", "LV2:Synth"),
    ];
    let ports = HashMap::from([
        (1, vec![port(10, 1, "Input", "Midi"), port(11, 1, "Output", "Midi")]),
        (2, vec![port(20, 2, "Input", "Midi")]),
        (3, vec![port(30, 3, "Input", "Audio")]),
        (4, vec![port(40, 4, "Input", "Midi"), port(41, 4, "Output", "Audio")]),
    ]);
    let mut b = Bench::new();
    b.show_graph(Graph { nodes, ports, ..Graph::default() });
    let roles = [1, 2, 3, 4].map(|id| b.desk.default_role(b.desk.find_node_data(id).unwrap()));
    assert_eq!(roles, [Some(DefaultRole::Midi), None, Some(DefaultRole::Audio), None]);
}

fn drag_to(to: Point, steps: impl FnOnce(&mut GraphView, &mut Cx, Instant)) {
    with_cx(|cx| {
        let mut b = Bench::new();
        let mut g = GraphView::new(Colors::resolve("zest", true));
        g.bounds = Rectangle { x: 0.0, y: 0.0, width: 1200.0, height: 800.0 };
        b.add_gate(PLUGIN);
        b.publish(&mut g, cx);
        g.press_node(PLUGIN, CLICK);
        g.drag_cards(to);
        steps(&mut g, cx, Instant::now());
    });
}

#[test]
fn a_card_held_at_the_edge_scrolls_the_canvas() {
    drag_to(Point::new(1195.0, 400.0), |g, cx, now| {
        assert!(g.edge_scrolling());
        let held = g.drag.pointer;
        for step in 0..10 {
            g.tick(now + Duration::from_millis(16 * step), cx);
        }
        assert!(g.pan_x < -50.0, "{}", g.pan_x);
        assert_eq!(g.pan_y, 0.0);
        assert!((g.drag.pointer.x - held.x + g.pan_x / g.zoom).abs() < 0.01);
        g.finish_drag(cx);
        assert!(!g.edge_scrolling());
    });
    drag_to(Point::new(-300.0, -300.0), |g, cx, now| {
        g.tick(now, cx);
        g.tick(now + Duration::from_secs(5), cx);
        assert!(g.pan_x > 0.0 && g.pan_x < 60.0 && g.pan_y > 0.0, "{} {}", g.pan_x, g.pan_y);
        g.focus_lost();
        assert!(!g.edge_scrolling());
    });
    drag_to(Point::new(600.0, 400.0), |g, _, _| assert!(!g.edge_scrolling()));
}
