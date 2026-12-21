use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use iced::keyboard::{Key, Modifiers};

use super::desk::Desk;
use super::engine::{Engine, Watch};
use super::{Backend, Inline, Item, News, Order};
use crate::gui::graph::GraphView;
use crate::gui::screen::{Cx, with_cx};
use crate::gui::theme::Colors;
use crate::ui::controller::{AppController, UiSignal};

fn bench() -> (Backend, Engine, Receiver<Order>) {
    let (backend, Inline { mut engine, orders, .. }) = Backend::inline(AppController::default());
    engine.publish(Instant::now());
    backend.news();
    (backend, engine, orders)
}

fn work(engine: &mut Engine, orders: &Receiver<Order>) {
    while let Ok(order) = orders.try_recv() {
        engine.serve(order);
    }
    engine.publish(Instant::now());
}

fn signals(news: &News) -> Vec<&UiSignal> {
    news.items
        .iter()
        .filter_map(|item| match item {
            Item::Signal(signal) => Some(signal),
            Item::Reply(_) => None,
        })
        .collect()
}

#[test]
fn nothing_is_published_when_nothing_changed() {
    let (backend, mut engine, orders) = bench();
    backend.order(|_| {});
    work(&mut engine, &orders);
    let news = backend.news();
    assert!(news.shown.is_none() && news.items.is_empty());
}

#[test]
fn a_change_is_in_the_copy_the_window_gets() {
    let (backend, mut engine, orders) = bench();
    backend.order(|engine| engine.ctl().set_plugins_scanning(true));
    assert!(backend.news().shown.is_none());
    work(&mut engine, &orders);
    assert!(backend.news().shown.unwrap().status.plugins_scanning);
}

#[test]
fn only_the_last_graph_change_is_handled_and_the_rest_keeps_its_order() {
    let (backend, mut engine, orders) = bench();
    for name in ["first", "second"] {
        backend.order(move |engine| {
            engine.ctl().graph_changed();
            engine.ctl().notice(name.into());
        });
        work(&mut engine, &orders);
    }
    let news = backend.news();
    let notice = |name: &str| UiSignal::Notice(name.into());
    assert_eq!(signals(&news), [&notice("first"), &UiSignal::GraphChanged, &notice("second")]);
}

#[test]
fn what_the_window_saves_for_a_closed_session_is_dropped() {
    let (backend, mut engine, orders) = bench();
    let ours = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let save = |backend: &Backend| {
        let saved = ours.clone();
        backend.save(move |_| {
            saved.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        });
    };
    let saves = || ours.load(std::sync::atomic::Ordering::Relaxed);
    save(&backend);
    work(&mut engine, &orders);
    assert_eq!(saves(), 1);
    backend.order(|engine| engine.ctl().session_changed());
    work(&mut engine, &orders);
    save(&backend);
    work(&mut engine, &orders);
    assert_eq!(saves(), 1);
    backend.news();
    save(&backend);
    work(&mut engine, &orders);
    assert_eq!(saves(), 2);
}

#[test]
fn slow_work_does_not_hold_up_the_window() {
    let slow = Duration::from_millis(300);
    let (backend, engine, orders) = bench();
    let worker = std::thread::spawn(move || engine.run(&orders));
    let started = Instant::now();
    backend.order(move |_| std::thread::sleep(slow));
    backend.order(|engine| engine.ctl().notice("done".into()));
    assert!(backend.news().items.is_empty());
    assert!(started.elapsed() < slow);
    while signals(&backend.news()).is_empty() {
        assert!(started.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(started.elapsed() >= slow);
    drop(backend);
    worker.join().unwrap();
}

#[test]
fn undo_is_answered_by_the_backend() {
    let (backend, mut engine, orders) = bench();
    let mut graph = GraphView::new(Colors::resolve("zest", true));
    for (key, shift, answer) in [("z", false, "Nothing to undo"), ("z", true, "Nothing to redo"), ("y", false, "Nothing to redo")] {
        let modifiers = if shift { Modifiers::CTRL | Modifiers::SHIFT } else { Modifiers::CTRL };
        with_cx(|cx| {
            let mut cx = Cx { backend: &backend, shown: cx.shown, colors: cx.colors, actions: cx.actions };
            graph.key_pressed(&Key::Character(key.into()), modifiers, false, &mut cx);
        });
        assert!(graph.toast.is_none());
        while let Ok(order) = orders.try_recv() {
            engine.serve(order);
        }
        let remarks = engine.desk(Desk::finish);
        with_cx(|cx| remarks.into_iter().for_each(|remark| remark(&mut graph, cx)));
        assert_eq!(graph.toast.take().map(|t| t.text).as_deref(), Some(answer));
    }
}

#[test]
fn the_plugin_list_is_only_sent_when_it_changed() {
    let (backend, mut engine, _orders) = bench();
    let sent = |engine: &mut Engine, at: Instant| {
        engine.publish(at);
        backend.news().items.len()
    };
    let start = Instant::now();
    let later = |ms: u64| start + Duration::from_millis(ms);
    engine.watch(Watch { plugins: true, ..Watch::default() });
    assert_eq!(sent(&mut engine, start), 1);
    assert_eq!(sent(&mut engine, later(600)), 0);
    assert_eq!(sent(&mut engine, later(1200)), 0);
    engine.forget_plugins();
    assert_eq!(sent(&mut engine, later(1300)), 0);
    assert_eq!(sent(&mut engine, later(1800)), 1);
}

#[test]
fn cpu_use_is_sent_while_its_window_is_open() {
    let (backend, mut engine, _orders) = bench();
    let start = Instant::now();
    let sent = |engine: &mut Engine, ms: u64| {
        engine.publish(start + Duration::from_millis(ms));
        backend.news().items.len()
    };
    engine.watch(Watch { usage: true, ..Watch::default() });
    assert_eq!([0, 100, 260, 520].map(|ms| sent(&mut engine, ms)), [1, 0, 1, 1]);
    engine.watch(Watch::default());
    assert_eq!(sent(&mut engine, 2000), 0);
}
