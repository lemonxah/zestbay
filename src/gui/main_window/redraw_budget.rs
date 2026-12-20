use std::time::{Duration, Instant};

use iced::Rectangle;

use super::{Sight, State};
use crate::gui::backend::desk::tests::Bench;
use crate::gui::screen::{Cx, with_cx};
use crate::gui::theme::Colors;

const NODE: u32 = 50;
const MINUTE: usize = 60;
const SETTLED: usize = 12;
const AT_REST: usize = 2;
const BUSY: usize = 35;

fn redraws_each_second(shown: Sight, set_up: impl FnOnce(&mut State, &mut Cx)) -> Vec<usize> {
    let colors = Colors::resolve("zest", true);
    let mut state = State::new(colors);
    state.graph.bounds = Rectangle { x: 0.0, y: 0.0, width: 1200.0, height: 800.0 };
    with_cx(|cx| set_up(&mut state, cx));
    let start = Instant::now();
    let end = start + Duration::from_secs(MINUTE as u64);
    let mut seconds = vec![0; MINUTE];
    let mut now = start;
    while let Some(wait) = state.next_beat(shown, now) {
        now += wait;
        if now >= end {
            break;
        }
        with_cx(|cx| state.beat(now, cx));
        seconds[now.duration_since(start).as_secs() as usize] += 1;
    }
    seconds
}

fn assert_settles(what: &str, seconds: &[usize]) {
    assert!(seconds.iter().all(|n| *n <= BUSY), "{what} redraws too often: {seconds:?}");
    assert!(seconds[SETTLED..].iter().all(|n| *n <= AT_REST), "{what} never comes to rest: {seconds:?}");
}

fn add_plugin(state: &mut State, cx: &mut Cx) {
    let mut backend = Bench::new();
    backend.add_gate(NODE);
    backend.publish(&mut state.graph, cx);
    assert!(state.graph.is_added(NODE));
}

#[test]
fn an_empty_window_rests() {
    assert_settles("an empty window", &redraws_each_second(Sight::Focused, |_, _| {}));
}

#[test]
fn a_new_plugin_comes_to_rest_even_if_nobody_touches_it() {
    let seconds = redraws_each_second(Sight::Focused, add_plugin);
    assert!(seconds[..SETTLED].iter().any(|n| *n > 20), "the new plugin did not pulse: {seconds:?}");
    assert_settles("a new plugin", &seconds);
}

#[test]
fn a_new_plugin_out_of_view_comes_to_rest() {
    let seconds = redraws_each_second(Sight::Background, |state, cx| {
        add_plugin(state, cx);
        state.graph.pan_x = -3000.0;
    });
    assert_settles("a new plugin out of view", &seconds);
}

#[test]
fn a_message_comes_to_rest() {
    assert_settles("a message", &redraws_each_second(Sight::Focused, |state, _| state.toast("Saved")));
}

#[test]
fn a_hidden_window_draws_no_animation() {
    let seconds = redraws_each_second(Sight::Hidden, add_plugin);
    assert!(seconds.iter().all(|n| *n <= 5), "{seconds:?}");
}
