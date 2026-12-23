use super::*;
use std::sync::atomic::Ordering;

use crate::pipewire::clock::{ClockStatus, publish_graph, read_profile};
use crate::pipewire::listen::{PROFILER_TYPE, bind_profiler, load_profiler_module};

const CLOCK_REPORT: Duration = Duration::from_millis(250);
const GRAPH_REPORT: Duration = Duration::from_secs(1);

impl Host {
    pub(super) fn note_profiler(&self, global: &GlobalObject<&DictRef>) {
        if matches!(&global.type_, ObjectType::Other(name) if name == PROFILER_TYPE) {
            self.profiler_id.set(Some(global.id));
        }
    }

    pub(super) fn forget_profiler(&self, id: ObjectId) {
        if self.profiler_id.get() == Some(id) {
            self.profiler_id.set(None);
            *self.profiler.borrow_mut() = None;
        }
        self.clock_watch.borrow_mut().forget(id);
    }

    pub(super) fn watch_clock(&self, now: Instant) {
        let graph = crate::pipewire::WATCH_GRAPH.load(Ordering::Relaxed);
        let want = graph || crate::pipewire::WATCH_CLOCK.load(Ordering::Relaxed);
        let bound = self.profiler.borrow().is_some();
        self.publish_graph(now, graph);
        if want && !bound {
            self.bind_clock_profiler();
        } else if !want && bound {
            *self.profiler.borrow_mut() = None;
            log::debug!("Stopped watching the PipeWire clock");
        }
        if now.duration_since(self.last_clock_report.get()) < CLOCK_REPORT {
            return;
        }
        self.last_clock_report.set(now);
        let status = self.clock_status(now);
        if self.sent_clock.borrow().as_ref() != Some(&status) {
            *self.sent_clock.borrow_mut() = Some(status.clone());
            let _ = self.event_tx.send(PwEvent::Clock(status));
            crate::wake::request();
        }
    }

    fn bind_clock_profiler(&self) {
        let Some(id) = self.profiler_id.get() else {
            return;
        };
        if !self.profiler_module.get() {
            if !load_profiler_module(&self.context) {
                log::warn!("Could not load the PipeWire profiler module");
                self.profiler_id.set(None);
                return;
            }
            self.profiler_module.set(true);
        }
        let watch = self.clock_watch.clone();
        let profiler = bind_profiler(&self.registry, id, move |pod| {
            let mut samples = Vec::new();
            read_profile(pod, crate::pipewire::WATCH_GRAPH.load(Ordering::Relaxed), &mut samples);
            let now = Instant::now();
            let mut watch = watch.borrow_mut();
            for sample in samples {
                watch.note(sample, now);
            }
        });
        if profiler.is_none() {
            log::warn!("Could not bind the PipeWire profiler");
            self.profiler_id.set(None);
            return;
        }
        log::debug!("Watching the PipeWire clock");
        *self.profiler.borrow_mut() = profiler;
    }

    fn publish_graph(&self, now: Instant, wanted: bool) {
        if !wanted {
            if self.graph_published.replace(false) {
                self.clock_watch.borrow_mut().clear_graph();
                publish_graph(Vec::new());
            }
            return;
        }
        if self.graph_published.get() && now.duration_since(self.last_graph_report.get()) < GRAPH_REPORT {
            return;
        }
        self.graph_published.set(true);
        self.last_graph_report.set(now);
        publish_graph(self.clock_watch.borrow_mut().graph(now));
    }

    fn clock_status(&self, now: Instant) -> ClockStatus {
        let watching = self.profiler.borrow().is_some();
        let mut watch = self.clock_watch.borrow_mut();
        let drivers = if watching { watch.drivers(now) } else { Vec::new() };
        let clock = self.clock.borrow();
        ClockStatus {
            drivers,
            xruns: watch.xruns(),
            watching,
            rate: clock.rate,
            quantum: clock.quantum,
            min_quantum: clock.min,
            max_quantum: clock.max,
            forced_quantum: clock.forced,
            forced_rate: clock.forced_rate,
            allowed_rates: clock.allowed_rates.clone(),
        }
    }

    pub(super) fn force_clock(&self, key: &str, value: u32) {
        if self.isolated {
            return;
        }
        log::info!("Setting {} to {}", key, value);
        self.put_setting(key, Some(&value.to_string()));
        self.last_clock_report.set(Instant::now() - CLOCK_REPORT);
    }

    pub(super) fn reset_xruns(&self) {
        self.clock_watch.borrow_mut().reset_xruns();
        self.last_clock_report.set(Instant::now() - CLOCK_REPORT);
    }
}
