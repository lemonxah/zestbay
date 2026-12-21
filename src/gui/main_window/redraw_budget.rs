use std::future::Future;
use std::pin::pin;
use std::task::{Context, Poll, Waker};
use std::time::{Duration, Instant};

use iced::advanced::renderer::Headless;
use iced::window::{Event as WindowEvent, RedrawRequest};
use iced::{Event, Rectangle, Size, mouse};
use iced_runtime::user_interface::{Cache, State as UiState, UserInterface};

use super::{BACKGROUND_FRAME, FLOW_FRAME, Sight, State};
use crate::gui::backend::desk::tests::Bench;
use crate::gui::backend::shown::Shown;
use crate::gui::graph::flow::{FlowStyle, tests::graph as flowing_graph};
use crate::gui::screen::{Cx, Vcx, with_cx};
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

const VIEW: Size = Size::new(1200.0, 800.0);

fn with_flow(flowing: bool) -> State {
    let mut state = State::new(Colors::resolve("zest", true));
    state.graph = flowing_graph(FlowStyle::Plasma);
    state.graph.bounds = Rectangle::with_size(VIEW);
    if flowing {
        state.graph.flowing.insert(7);
    }
    state
}

fn next_frame(state: &State, focused: bool, at: Instant) -> RedrawRequest {
    let mut future = pin!(crate::gui::Renderer::new(crate::gui::widgets::SANS, 16.0.into(), Some("tiny-skia")));
    let Poll::Ready(Some(mut renderer)) = future.as_mut().poll(&mut Context::from_waker(Waker::noop())) else {
        panic!("the software renderer could not start");
    };
    let shown = Shown::default();
    let view = state.view(&Vcx { colors: Colors::resolve("zest", true), shown: &shown, size: VIEW, focused });
    let mut window = UserInterface::build(view, VIEW, Cache::new(), &mut renderer);
    let (outcome, _) = window.update(
        &[Event::Window(WindowEvent::RedrawRequested(at))],
        mouse::Cursor::Unavailable,
        &mut renderer,
        &mut iced::advanced::clipboard::Null,
        &mut Vec::new(),
    );
    match outcome {
        UiState::Updated { redraw_request, .. } => redraw_request,
        UiState::Outdated => panic!("the window has to be built again"),
    }
}

#[test]
fn steady_flow_asks_for_its_own_frames_and_sends_no_messages() {
    let (state, now) = (with_flow(true), Instant::now());
    assert_eq!(state.frame_every(Sight::Focused, now), None);
    assert_eq!(next_frame(&state, true, now), RedrawRequest::At(now + FLOW_FRAME));
    assert_eq!(next_frame(&state, false, now), RedrawRequest::At(now + BACKGROUND_FRAME));
}

#[test]
fn fading_flow_is_stepped_by_messages_until_it_is_steady() {
    let now = Instant::now();
    let mut fading = with_flow(true);
    fading.graph.flow_levels.clear();
    assert_eq!(fading.frame_every(Sight::Focused, now), Some(FLOW_FRAME));
    assert_eq!(next_frame(&fading, true, now), RedrawRequest::Wait);
    let stopping = with_flow(false);
    assert_eq!(stopping.frame_every(Sight::Focused, now), Some(FLOW_FRAME));
    for mut state in [fading, stopping] {
        let mut now = now;
        let mut beats = 0;
        while let Some(wait) = state.frame_every(Sight::Focused, now) {
            now += wait;
            state.graph.step_flow(now);
            beats += 1;
            assert!(beats < 60, "the flow never comes to rest");
        }
        assert!(beats > 5, "{beats}");
    }
}

#[test]
fn flow_out_of_view_draws_nothing() {
    let (mut state, now) = (with_flow(true), Instant::now());
    state.graph.pan_y = -5000.0;
    assert_eq!(state.frame_every(Sight::Focused, now), None);
    assert_eq!(next_frame(&state, true, now), RedrawRequest::Wait);
}
