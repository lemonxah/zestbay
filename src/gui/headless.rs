use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use crate::ui::controller::{AppController, UiSignal};

pub fn run() {
    log::info!("No display found: running without a window");
    let mut controller = AppController::default();
    let main_thread = std::thread::current();
    controller.set_waker(Arc::new(move || main_thread.unpark()));
    Pin::new(&mut controller).init();
    Pin::new(&mut controller).set_window_visible(false);
    let interval = Pin::new(&mut controller).get_poll_interval_ms().max(16) as u64;
    let every = Duration::from_millis(interval);
    loop {
        Pin::new(&mut controller).poll_events();
        let graph_moved = controller.take_signals().iter().any(|s| {
            matches!(
                s,
                UiSignal::GraphChanged | UiSignal::SubgraphsChanged | UiSignal::SessionChanged
            )
        });
        if graph_moved {
            Pin::new(&mut controller).get_nodes_json();
            Pin::new(&mut controller).get_links_json();
        }
        controller.take_properties_changed();
        std::thread::park_timeout(every);
    }
}
