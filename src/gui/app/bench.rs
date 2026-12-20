use std::pin::Pin;
use std::time::Instant;

use super::App;
use crate::gui::backend::engine::Engine;
use crate::gui::backend::Backend;
use crate::ui::controller::AppController;

impl App {
    pub fn with_controller(controller: AppController) -> Self {
        let (backend, mut bench) = Backend::inline(controller);
        let mut app = Self::new(backend);
        bench.engine.publish(Instant::now());
        app.bench = Some(bench);
        let _ = app.hear();
        app
    }

    pub fn engine(&mut self) -> &mut Engine {
        &mut self.bench.as_mut().expect("this app has a backend").engine
    }

    pub fn controller(&mut self) -> &mut AppController {
        self.engine().controller()
    }

    pub fn ctl(&mut self) -> Pin<&mut AppController> {
        Pin::new(self.controller())
    }

    pub fn settle(&mut self) {
        loop {
            self.follow_watch();
            self.follow_plans();
            let bench = self.bench.as_mut().expect("this app has a backend");
            while let Ok(order) = bench.orders.try_recv() {
                bench.engine.serve(order);
            }
            bench.engine.publish(Instant::now());
            bench.plan(&self.backend);
            if self.backend.is_quiet() {
                return;
            }
            let _ = self.hear();
        }
    }
}
