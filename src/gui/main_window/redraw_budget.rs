use std::time::{Duration, Instant};

use iced::{Point, Rectangle};

use super::{Shown, State};
use crate::gui::graph::types::NodeData;
use crate::gui::screen::Cx;
use crate::gui::theme::Colors;
use crate::ui::controller::AppController;
use crate::wake;

const NODE: u32 = 50;
const MINUTE: usize = 60;
const SETTLED: usize = 12;
const AT_REST: usize = 2;
const BUSY: usize = 35;

fn redraws_each_second(shown: Shown, set_up: impl FnOnce(&mut State, &mut Cx)) -> Vec<usize> {
    let colors = Colors::resolve("zest", true);
    let mut controller = AppController::default();
    let mut actions = Vec::new();
    let mut cx = Cx { controller: &mut controller, colors, actions: &mut actions };
    let mut state = State::new(colors);
    state.graph.bounds = Rectangle { x: 0.0, y: 0.0, width: 1200.0, height: 800.0 };
    state.graph.layout_loaded = true;
    state.graph.defer_save_depth = 1;
    set_up(&mut state, &mut cx);
    let start = Instant::now();
    let end = start + Duration::from_secs(MINUTE as u64);
    let mut seconds = vec![0; MINUTE];
    let (mut now, mut check_at) = (start, start + wake::IDLE);
    loop {
        let beat_at = state.next_beat(shown, now).map(|wait| now + wait);
        now = beat_at.map_or(check_at, |at| at.min(check_at));
        if now >= end {
            return seconds;
        }
        if now == check_at {
            state.check(now, shown, &mut cx);
            check_at = now + wake::IDLE;
        } else {
            state.beat(now, &mut cx);
        }
        seconds[now.duration_since(start).as_secs() as usize] += 1;
    }
}

fn assert_settles(what: &str, seconds: &[usize]) {
    assert!(seconds.iter().all(|n| *n <= BUSY), "{what} redraws too often: {seconds:?}");
    assert!(seconds[SETTLED..].iter().all(|n| *n <= AT_REST), "{what} never comes to rest: {seconds:?}");
}

fn add_plugin(state: &mut State, cx: &mut Cx) {
    let g = &mut state.graph;
    g.pending_plugin_position = Some(Point::new(480.0, 240.0));
    g.expect_plugin("Gate".into());
    g.nodes = vec![NodeData {
        id: NODE,
        name: "Gate".into(),
        kind: "Plugin".into(),
        layout_key: Some("LV2:Gate".into()),
        ready: true,
        ..NodeData::default()
    }];
    g.node_index = [(NODE, 0)].into_iter().collect();
    g.rebuild_node_layouts();
    g.unique_key_by_id = g.build_unique_layout_keys();
    g.calculate_node_widths();
    g.place_appeared_nodes(cx);
    assert!(g.is_added(NODE));
}

#[test]
fn an_empty_window_rests() {
    assert_settles("an empty window", &redraws_each_second(Shown::Focused, |_, _| {}));
}

#[test]
fn a_new_plugin_comes_to_rest_even_if_nobody_touches_it() {
    let seconds = redraws_each_second(Shown::Focused, add_plugin);
    assert!(seconds[..SETTLED].iter().any(|n| *n > 20), "the new plugin did not pulse: {seconds:?}");
    assert_settles("a new plugin", &seconds);
}

#[test]
fn a_new_plugin_out_of_view_comes_to_rest() {
    let seconds = redraws_each_second(Shown::Background, |state, cx| {
        add_plugin(state, cx);
        state.graph.pan_x = -3000.0;
    });
    assert_settles("a new plugin out of view", &seconds);
}

#[test]
fn a_message_comes_to_rest() {
    assert_settles("a message", &redraws_each_second(Shown::Focused, |state, _| state.toast("Saved")));
}

#[test]
fn a_hidden_window_draws_no_animation() {
    let seconds = redraws_each_second(Shown::Hidden, add_plugin);
    assert!(seconds.iter().all(|n| *n <= 5), "{seconds:?}");
}
