use super::*;

impl Host {
    pub(super) fn set_node_level(&self, id: ObjectId, volume: Option<f32>, mute: Option<bool>) {
        let Some((target, mut level)) = self.mix.mixer.borrow().effective(id) else {
            return;
        };
        if let Some(v) = volume {
            level.channels = mixer::scaled(&level, v);
        }
        if let Some(m) = mute {
            level.mute = m;
        }
        match target {
            mixer::VolumeTarget::Node(node_id) => {
                let Some(bytes) = mixer::props_pod(&level) else { return };
                let Some(pod) = libspa::pod::Pod::from_bytes(&bytes) else { return };
                if let Some((proxy, _)) = self.node_proxies.borrow().get(&node_id) {
                    proxy.set_param(ParamType::Props, 0, pod);
                }
            }
            mixer::VolumeTarget::Route {
                device_id,
                index,
                device,
            } => {
                let Some(bytes) = mixer::route_pod(index, device, &level) else { return };
                let Some(pod) = libspa::pod::Pod::from_bytes(&bytes) else { return };
                if let Some((proxy, _)) = self.device_proxies.borrow().get(&device_id) {
                    proxy.set_param(ParamType::Route, 0, pod);
                }
            }
        }
    }

    pub(super) fn hw_control(&self, id: ObjectId) -> Option<HwControl> {
        if let Some(c) = self.hw_controls.borrow().get(&id) {
            return c.clone();
        }
        let (card, device, capture) = self.mix.mixer.borrow().nodes.get(&id)?.alsa?;
        let found = self.alsa_hw.borrow_mut().find(card, device, capture);
        self.hw_controls.borrow_mut().insert(id, found.clone());
        found
    }

    pub(super) fn refresh_hw(&self, id: ObjectId) {
        let hw = if self.mix.mixer.borrow().controls_hardware(id) {
            self.hw_control(id)
                .and_then(|c| self.alsa_hw.borrow_mut().read(&c))
        } else {
            None
        };
        if self.graph.set_node_hw_volume(id, hw)
            && let Some(node) = self.graph.get_node(id)
        {
            let _ = self.event_tx.send(PwEvent::NodeChanged(node));
        }
    }

    pub(super) fn poll_hw(&self, now: Instant) {
        let hw_nodes: Vec<(ObjectId, u32)> = {
            let m = self.mix.mixer.borrow();
            m.nodes
                .iter()
                .filter_map(|(id, n)| n.alsa.map(|(card, _, _)| (*id, card)))
                .collect()
        };
        let full = now.duration_since(self.last_hw_poll.get()) >= Duration::from_secs(1);
        if full {
            self.last_hw_poll.set(now);
            let cards: Vec<u32> = hw_nodes.iter().map(|(_, c)| *c).collect();
            self.alsa_hw.borrow_mut().retain_cards(&cards);
            for (id, _) in &hw_nodes {
                self.refresh_hw(*id);
            }
            return;
        }
        let changed = self.alsa_hw.borrow_mut().changed_cards();
        if changed.is_empty() {
            return;
        }
        for (id, card) in &hw_nodes {
            if changed.contains(card) {
                self.refresh_hw(*id);
            }
        }
    }

    pub(super) fn set_hw_level(&self, id: ObjectId, volume: Option<f32>, mute: Option<bool>) {
        if !self.mix.mixer.borrow().controls_hardware(id) {
            return;
        }
        let Some(control) = self.hw_control(id) else { return };
        {
            let mut hw = self.alsa_hw.borrow_mut();
            if let Some(v) = volume {
                hw.set_level(&control, v);
            }
            if let Some(m) = mute {
                hw.set_mute(&control, m);
            }
        }
        self.refresh_hw(id);
    }

    pub(super) fn resend_hw_level(&self, id: ObjectId) {
        if !self.mix.mixer.borrow().controls_hardware(id) {
            return;
        }
        let Some(control) = self.hw_control(id) else { return };
        self.alsa_hw.borrow_mut().resend_level(&control);
        self.refresh_hw(id);
    }

    pub(super) fn set_device_profile(&self, device_id: ObjectId, index: i32) {
        let Some(bytes) = mixer::profile_pod(index) else { return };
        let Some(pod) = libspa::pod::Pod::from_bytes(&bytes) else { return };
        if let Some((proxy, _)) = self.device_proxies.borrow().get(&device_id) {
            log::info!("Switching device {} to profile {}", device_id, index);
            proxy.set_param(ParamType::Profile, 0, pod);
        }
    }
}
