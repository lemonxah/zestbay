use super::*;

impl Host {
    pub(super) fn queue_op(&self, op: InternalOp) {
        self.pending_ops.borrow_mut().push_back(op);
    }

    pub(super) fn handle_op(&self, op: InternalOp) {
        match op {
            InternalOp::Connect {
                output_port_id,
                input_port_id,
            } => self.create_requested_link(output_port_id, input_port_id),
            InternalOp::Disconnect {
                link_id,
                output_port_id,
                input_port_id,
            } => self.destroy_requested_link(link_id, output_port_id, input_port_id),
            InternalOp::AddPlugin(req) => self.load_plugin(req),
            InternalOp::RemovePlugin { instance_id } => self.unload_plugin(instance_id),
            InternalOp::OpenPluginUI { instance_id } => self.open_plugin_ui(instance_id),
            InternalOp::ClosePluginUI { instance_id } => self.close_plugin_ui(instance_id),
        }
    }

    fn create_requested_link(&self, output_port_id: ObjectId, input_port_id: ObjectId) {
        let now = Instant::now();
        let mut requested = self.requested_links.borrow_mut();
        requested.retain(|_, at| now.duration_since(*at) < LINK_REQUEST_GRACE);
        let ports = (output_port_id, input_port_id);
        if requested.contains_key(&ports)
            || self
                .graph
                .find_link(output_port_id, input_port_id)
                .is_some()
        {
            log::debug!(
                "Link {} -> {} already exists or is pending; not creating it again",
                output_port_id,
                input_port_id
            );
            return;
        }
        requested.insert(ports, now);
        drop(requested);
        create_link(&self.graph, &self.core, output_port_id, input_port_id);
    }

    fn destroy_requested_link(
        &self,
        link_id: ObjectId,
        output_port_id: ObjectId,
        input_port_id: ObjectId,
    ) {
        self.requested_links
            .borrow_mut()
            .remove(&(output_port_id, input_port_id));
        match self.graph.get_link(link_id) {
            Some(l)
                if l.output_port_id == output_port_id
                    && l.input_port_id == input_port_id =>
            {
                self.registry.destroy_global(link_id);
            }
            Some(_) => log::warn!(
                "Not destroying link {}: the ID now refers to a different link",
                link_id
            ),
            None => log::debug!("Link {} already gone", link_id),
        }
    }

    fn load_plugin(&self, req: Box<AddRequest>) {
        if self.runs_remotely(&req.plugin_uri) {
            let history = self
                .carried_history
                .borrow_mut()
                .remove(&req.instance_id)
                .unwrap_or_default();
            self.spawn_remote(*req, Vec::new(), history.deaths, history.lost);
            return;
        }
        self.add_plugin(&req);
    }

    fn unload_plugin(&self, instance_id: u64) {
        if let Some(r) = self.remote.borrow_mut().remove(&instance_id)
            && let Some(process) = r.process
        {
            process.quit();
        }
        crate::plugin::cpu_stats::global_cpu_tracker().unregister(instance_id);
        self.remote_states_done(instance_id);
        self.remove_plugin(instance_id);
        self.restart_guards.borrow_mut().remove(&instance_id);
        self.silenced.borrow_mut().remove(&instance_id);
        self.relinks.borrow_mut().retain(|r| {
            r.output.instance_id != Some(instance_id)
                && r.input.instance_id != Some(instance_id)
        });
        let _ = self
            .event_tx
            .send(PwEvent::Plugin(PluginEvent::PluginRemoved { instance_id }));
    }

    pub(super) fn take_quick_ops(&self) -> Vec<InternalOp> {
        let mut ops = self.pending_ops.borrow_mut();
        let mut quick = Vec::new();
        let mut rest = VecDeque::with_capacity(ops.len());
        let mut busy: HashSet<u64> = HashSet::new();
        for op in ops.drain(..) {
            match op {
                InternalOp::Connect { .. } | InternalOp::Disconnect { .. } => quick.push(op),
                InternalOp::OpenPluginUI { instance_id }
                | InternalOp::ClosePluginUI { instance_id }
                    if !busy.contains(&instance_id) =>
                {
                    quick.push(op)
                }
                InternalOp::AddPlugin(ref req) => {
                    busy.insert(req.instance_id);
                    rest.push_back(op);
                }
                InternalOp::RemovePlugin { instance_id } => {
                    busy.insert(instance_id);
                    rest.push_back(op);
                }
                other => rest.push_back(other),
            }
        }
        *ops = rest;
        quick
    }

    pub(super) fn run_next_op(&self, now: Instant) {
        if now.duration_since(self.last_op_time.get()) >= self.operation_cooldown {
            let ready = !self.pending_ops.borrow().is_empty();
            if ready {
                let op = self.pending_ops.borrow_mut().pop_front();
                if let Some(op) = op {
                    self.last_op_time.set(now);
                    self.handle_op(op);
                }
            }
        }
    }
}
