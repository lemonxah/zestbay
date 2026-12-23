use super::*;
use crate::pipewire::quantum::{MARK_KEY, MAX_KEY, Risk, Step, worst};

impl Host {
    pub(super) fn watch_settings(&self, global: &GlobalObject<&DictRef>) {
        let is_settings = global
            .props
            .as_ref()
            .and_then(|p| p.prop("metadata.name"))
            .is_some_and(|name| name == "settings");
        if !is_settings {
            return;
        }
        let metadata = match self.registry.bind::<PwMetadata, _>(global) {
            Ok(metadata) => metadata,
            Err(e) => {
                log::debug!("Could not bind the PipeWire settings: {}", e);
                return;
            }
        };
        let clock = self.clock.clone();
        let listener = metadata
            .add_listener_local()
            .property(move |subject, key, _type, value| {
                if subject == pipewire::core::PW_ID_CORE {
                    clock.borrow_mut().set(key, value);
                }
                0
            })
            .register();
        *self.settings.borrow_mut() = Some((global.id, listener, metadata));
    }

    pub(super) fn forget_settings(&self, id: ObjectId) {
        let mut settings = self.settings.borrow_mut();
        if settings.as_ref().is_some_and(|(bound, ..)| *bound == id) {
            *settings = None;
            *self.clock.borrow_mut() = Default::default();
        }
    }

    pub(super) fn guard_quantum(&self, now: Instant) {
        if now.duration_since(self.last_quantum_check.get()) < QUANTUM_INTERVAL {
            return;
        }
        self.last_quantum_check.set(now);
        let on = crate::pipewire::GUARD_QUANTUM.load(std::sync::atomic::Ordering::Relaxed);
        let risk = {
            let rate = self.clock.borrow().rate.unwrap_or_else(|| self.default_rate.get());
            worst(&self.mix.timings.borrow(), rate)
        };
        let step =
            self.quantum_guard
                .borrow_mut()
                .step(now, on, &self.clock.borrow(), risk.as_ref());
        if let Some(step) = step {
            self.apply_quantum_step(step, risk);
        }
        self.probe_short_buffers(on);
    }

    fn apply_quantum_step(&self, step: Step, risk: Option<Risk>) {
        match step {
            Step::Limit(mark) => {
                let first = self.clock.borrow().mark.is_none();
                self.put_setting(MARK_KEY, Some(&mark.text()));
                self.put_setting(MAX_KEY, Some(&mark.limit.to_string()));
                let Some(risk) = risk else { return };
                log::info!(
                    "Maximum quantum limited to {} (was {}): {} cannot buffer more",
                    mark.limit,
                    mark.before,
                    risk.device
                );
                if first {
                    let _ = self.event_tx.send(PwEvent::QuantumLimited {
                        device: risk.device,
                        frames: mark.limit,
                    });
                }
            }
            Step::Restore(max) => {
                self.put_setting(MAX_KEY, Some(&max.to_string()));
                self.put_setting(MARK_KEY, None);
                log::info!("Maximum quantum restored to {}", max);
            }
            Step::Forget => {
                self.put_setting(MARK_KEY, None);
                log::info!("The maximum quantum was changed elsewhere; leaving it alone");
            }
        }
    }

    pub(super) fn put_setting(&self, key: &str, value: Option<&str>) {
        if let Some((_, _, metadata)) = self.settings.borrow().as_ref() {
            self.clock.borrow_mut().set(Some(key), value);
            metadata.set_property(pipewire::core::PW_ID_CORE, key, None, value);
        }
    }

    fn probe_short_buffers(&self, on: bool) {
        let mut probes = self.quantum_probes.borrow_mut();
        probes.clear();
        if !on {
            return;
        }
        let ids: Vec<ObjectId> = self
            .mix
            .timings
            .borrow()
            .iter()
            .filter(|(_, timing)| timing.short_buffer.is_some())
            .map(|(id, _)| *id)
            .collect();
        for id in ids {
            let global = GlobalObject::<&DictRef> {
                id,
                permissions: PermissionFlags::empty(),
                type_: ObjectType::Node,
                version: 0,
                props: None,
            };
            let Ok(proxy) = self.registry.bind::<PwNode, _>(&global) else {
                continue;
            };
            let ctx = self.mix.clone();
            let listener = proxy
                .add_listener_local()
                .info(move |info| ctx.note_timing(id, info))
                .register();
            probes.push((listener, proxy));
        }
    }
}
