use std::task::{Context, Poll, Waker};

use iced::futures::StreamExt;
use iced::{Size, Task, window};
use iced_runtime::{Action, task};

use super::{App, Message};
use crate::gui::backend::Backend;

fn closed_by(task: Task<Message>) -> Vec<window::Id> {
    let mut closed = Vec::new();
    let Some(mut stream) = task::into_stream(task) else {
        return closed;
    };
    while let Poll::Ready(Some(action)) = stream.poll_next_unpin(&mut Context::from_waker(Waker::noop())) {
        if let Action::Window(iced_runtime::window::Action::Close(id)) = action {
            closed.push(id);
        }
    }
    closed
}

fn opened(app: &mut App, id: window::Id) -> Vec<window::Id> {
    let event = window::Event::Opened { position: None, size: Size::new(800.0, 600.0) };
    closed_by(app.window_event(id, event))
}

#[test]
fn a_window_hidden_while_it_opens_is_closed_once_it_is_there() {
    let mut app = App::new(Backend::nowhere());
    let _ = app.open_main_window();
    let id = app.main_window().expect("a window is asked for");
    assert!(closed_by(app.close_main_window()).is_empty());
    assert_eq!(opened(&mut app, id), [id]);
    assert_eq!(app.main_window(), None);
}

#[test]
fn only_the_last_request_counts_while_a_window_opens() {
    let mut app = App::new(Backend::nowhere());
    let _ = app.open_main_window();
    let id = app.main_window().expect("a window is asked for");
    for _ in 0..50 {
        assert!(closed_by(app.close_main_window()).is_empty());
        let _ = app.open_main_window();
        assert_eq!(app.main_window(), Some(id));
    }
    assert!(opened(&mut app, id).is_empty());
    assert_eq!(app.main_window(), Some(id));
    assert_eq!(closed_by(app.close_main_window()), [id]);
    assert_eq!(app.main_window(), None);
}

#[test]
fn a_window_nobody_wants_any_more_is_closed_when_it_opens() {
    let mut app = App::new(Backend::nowhere());
    let _ = app.open_main_window();
    let old = app.main_window().expect("a window is asked for");
    let _ = app.reopen_windows();
    let new = app.main_window().expect("the window is opened again");
    assert_ne!(old, new);
    assert_eq!(opened(&mut app, old), [old]);
    assert!(opened(&mut app, new).is_empty());
    let _ = app.close_main_window();
    let _ = app.open_main_window();
    let last = app.main_window().expect("a window is asked for");
    let _ = app.close_main_window();
    let _ = app.reopen_windows();
    assert_eq!(app.main_window(), None);
    assert_eq!(opened(&mut app, last), [last]);
}
