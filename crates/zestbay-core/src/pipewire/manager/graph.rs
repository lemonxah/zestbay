use super::*;

mod parse;

pub(super) use parse::*;

impl Host {
    pub(super) fn on_global(&self, global: &GlobalObject<&DictRef>) {
        match global.type_ {
            ObjectType::Node => self.on_node_global(global),
            ObjectType::Device => {
                let audio = global
                    .props
                    .as_ref()
                    .and_then(|p| p.prop("media.class"))
                    .is_some_and(|c| c == "Audio/Device");
                if audio && !self.isolated {
                    self.watch_device(global);
                }
            }
            ObjectType::Port => self.on_port_global(global),
            ObjectType::Metadata if !self.isolated => self.watch_settings(global),
            ObjectType::Other(_) if !self.isolated => self.note_profiler(global),
            ObjectType::Link => {
                if let Some(link) = parse_link_from_props(global) {
                    self.graph.insert_link(link.clone());
                    let _ = self.event_tx.send(PwEvent::LinkChanged(link));
                    self.changes_pending.set(true);
                }
            }
            _ => {}
        }
    }

    fn on_node_global(&self, global: &GlobalObject<&DictRef>) {
        if let Some(node) = parse_node(global) {
            let hide = crate::pipewire::HIDE_UNNAMED_NODES
                .load(std::sync::atomic::Ordering::Relaxed);
            if hide && node.name.is_empty() {
                return;
            }

            if node.name == "PulseAudio Volume Control" {
                return;
            }

            let id = node.id;
            self.graph.insert_node(node.clone());
            let _ = self.event_tx.send(PwEvent::NodeChanged(node));
            self.changes_pending.set(true);
            if !self.isolated {
                self.watch_node(id);
            }
        }
    }

    fn on_port_global(&self, global: &GlobalObject<&DictRef>) {
        if let Some(port) = parse_port(global, &self.graph) {
            log::debug!(
                "Port registered: id={} node={} name={:?} dir={:?}",
                port.id,
                port.node_id,
                port.name,
                port.direction
            );
            self.graph.insert_port(port.clone());
            let _ = self.event_tx.send(PwEvent::PortChanged(port));
            self.changes_pending.set(true);
        } else {
            log::debug!(
                "Port global {} could not be parsed (props: {:?})",
                global.id,
                global.props.as_ref().map(|p| props_to_debug(p))
            );
        }
    }

    pub(super) fn watch_node(&self, id: ObjectId) {
        if self.node_proxies.borrow().contains_key(&id) {
            return;
        }
        let global = GlobalObject::<&DictRef> {
            id,
            permissions: PermissionFlags::empty(),
            type_: ObjectType::Node,
            version: 0,
            props: None,
        };
        let proxy = match self.registry.bind::<PwNode, _>(&global) {
            Ok(proxy) => proxy,
            Err(e) => {
                log::debug!("Could not bind node {}: {}", id, e);
                return;
            }
        };
        let proxy = Rc::new(proxy);
        let weak = Rc::downgrade(&proxy);
        let on_info = self.mix.clone();
        let on_param = self.mix.clone();
        let listener = proxy
            .add_listener_local()
            .info(move |info| node_info_changed(&on_info, id, &weak, info))
            .param(move |_seq, kind, _index, _next, pod| {
                node_props_changed(&on_param, id, kind, pod)
            })
            .register();
        proxy.subscribe_params(&[ParamType::Props]);
        self.node_proxies.borrow_mut().insert(id, (proxy, listener));
    }

    pub(super) fn watch_device(&self, global: &GlobalObject<&DictRef>) {
        let id = global.id;
        if self.device_proxies.borrow().contains_key(&id) {
            return;
        }
        let proxy = match self.registry.bind::<PwDevice, _>(global) {
            Ok(proxy) => proxy,
            Err(e) => {
                log::debug!("Could not bind device {}: {}", id, e);
                return;
            }
        };
        let name = global
            .props
            .as_ref()
            .and_then(|p| {
                p.prop("device.description")
                    .or_else(|| p.prop("device.nick"))
                    .or_else(|| p.prop("device.name"))
            })
            .unwrap_or("Audio device")
            .to_string();
        self.graph.insert_device(id, name);
        let proxy = Rc::new(proxy);
        let weak = Rc::downgrade(&proxy);
        let ctx = self.mix.clone();
        let listener = proxy
            .add_listener_local()
            .info(move |info| device_info_changed(&weak, info))
            .param(move |_seq, kind, index, _next, pod| {
                device_param_changed(&ctx, id, kind, index, pod)
            })
            .register();
        proxy.subscribe_params(&[ParamType::Profile, ParamType::EnumProfile, ParamType::Route]);
        self.device_proxies.borrow_mut().insert(id, (proxy, listener));
    }

    pub(super) fn set_media_names(&self, _enabled: bool) {
        let ids: Vec<ObjectId> = self.mix.mixer.borrow().nodes.keys().copied().collect();
        for id in ids {
            self.mix.refresh(id);
        }
        self.changes_pending.set(true);
    }

    pub(super) fn on_global_remove(&self, id: ObjectId) {
        self.node_proxies.borrow_mut().remove(&id);
        self.device_proxies.borrow_mut().remove(&id);
        self.hw_controls.borrow_mut().remove(&id);
        self.mix.timings.borrow_mut().remove(&id);
        self.forget_settings(id);
        self.forget_profiler(id);
        if self.graph.remove_device(id) {
            let _ = self.event_tx.send(PwEvent::DevicesChanged);
        }
        {
            let mut m = self.mix.mixer.borrow_mut();
            m.nodes.remove(&id);
            m.routes.remove(&id);
        }
        if self.graph.remove_node(id).is_some() {
            for link_id in self.graph.cleanup_node(id) {
                let _ = self.event_tx.send(PwEvent::LinkRemoved(link_id));
            }
            let _ = self.event_tx.send(PwEvent::NodeRemoved(id));
            self.changes_pending.set(true);
        } else if let Some(port) = self.graph.remove_port(id) {
            for link_id in self.graph.cleanup_port(id) {
                let _ = self.event_tx.send(PwEvent::LinkRemoved(link_id));
            }
            let _ = self.event_tx.send(PwEvent::PortRemoved {
                port_id: id,
                node_id: port.node_id,
            });
            self.changes_pending.set(true);
        } else if self.graph.remove_link(id).is_some() {
            let _ = self.event_tx.send(PwEvent::LinkRemoved(id));
            self.changes_pending.set(true);
        }
    }

    pub(super) fn set_owned_node(&self, key: String, spec: Option<OwnedNodeSpec>) {
        let mut owned = self.owned.borrow_mut();
        if let (Some(new), Some((old, _))) = (&spec, owned.get(&key))
            && new == old
        {
            return;
        }
        if owned.remove(&key).is_some() {
            log::info!("Owned node removed: {}", key);
        }
        let Some(spec) = spec else { return };
        match OwnedNode::create(&self.context, &self.core, &spec) {
            Ok(node) => {
                owned.insert(key, (spec, node));
            }
            Err(e) => {
                log::error!("Owned node {}: {}", key, e);
                let _ = self.event_tx.send(PwEvent::Error(e));
            }
        }
    }
}

fn node_info_changed(
    on_info: &MixCtx,
    id: ObjectId,
    weak: &std::rc::Weak<PwNode>,
    info: &pipewire::node::NodeInfoRef,
) {
    on_info.note_timing(id, info);
    if info.change_mask().contains(NodeChangeMask::PARAMS)
        && let Some(node) = weak.upgrade()
        && info.params().iter().any(|p| {
            p.id() == ParamType::Props
                && p.flags().contains(libspa::param::ParamInfoFlags::READ)
        })
    {
        node.enum_params(0, Some(ParamType::Props), 0, u32::MAX);
    }
    if !info.change_mask().contains(NodeChangeMask::PROPS) {
        return;
    }
    let Some(props) = info.props() else { return };
    let device = props
        .prop("device.id")
        .and_then(|d| d.parse::<ObjectId>().ok())
        .zip(
            props
                .prop("card.profile.device")
                .and_then(|d| d.parse::<i32>().ok()),
        );
    let title = props.prop("media.name").unwrap_or_default().to_string();
    let has_app = props.prop("application.name").is_some_and(|a| !a.is_empty());
    let link_group = props
        .prop("node.link-group")
        .filter(|g| !g.is_empty())
        .map(str::to_string);
    let class = props.prop("media.class").unwrap_or_default();
    let alsa = props
        .prop("alsa.card")
        .and_then(|c| c.parse::<u32>().ok())
        .zip(props.prop("alsa.device").and_then(|d| d.parse::<u32>().ok()))
        .filter(|_| class == "Audio/Sink")
        .map(|(card, dev)| (card, dev, false));
    {
        let mut m = on_info.mixer.borrow_mut();
        let n = m.nodes.entry(id).or_default();
        n.device = device;
        n.alsa = alsa;
        n.title = title;
        n.has_app = has_app;
        n.link_group = link_group;
    }
    on_info.refresh(id);
}

fn node_props_changed(
    on_param: &MixCtx,
    id: ObjectId,
    kind: ParamType,
    pod: Option<&libspa::pod::Pod>,
) {
    if kind != ParamType::Props {
        return;
    }
    let Some(volume) = pod.and_then(|p| mixer::parse_props(p.as_bytes())) else {
        return;
    };
    on_param.mixer.borrow_mut().nodes.entry(id).or_default().props = Some(volume);
    on_param.refresh(id);
}

fn device_info_changed(weak: &std::rc::Weak<PwDevice>, info: &pipewire::device::DeviceInfoRef) {
    if !info.change_mask().contains(DeviceChangeMask::PARAMS) {
        return;
    }
    let Some(device) = weak.upgrade() else { return };
    for kind in [ParamType::Profile, ParamType::EnumProfile, ParamType::Route] {
        let readable = info.params().iter().any(|p| {
            p.id() == kind && p.flags().contains(libspa::param::ParamInfoFlags::READ)
        });
        if readable {
            device.enum_params(0, Some(kind), 0, u32::MAX);
        }
    }
}

fn device_param_changed(
    ctx: &MixCtx,
    id: ObjectId,
    kind: ParamType,
    index: u32,
    pod: Option<&libspa::pod::Pod>,
) {
    let bytes = pod.map(|p| p.as_bytes());
    match kind {
        ParamType::EnumProfile => {
            if let Some(profile) = bytes.and_then(mixer::parse_profile)
                && ctx.graph.set_device_profile(id, index, profile)
            {
                let _ = ctx.event_tx.send(PwEvent::DevicesChanged);
            }
            return;
        }
        ParamType::Profile => {
            let current = bytes.and_then(mixer::parse_profile).map(|p| p.index);
            if ctx.graph.set_device_current(id, current) {
                let nodes = {
                    let mut m = ctx.mixer.borrow_mut();
                    m.routes.remove(&id);
                    m.nodes_on_device(id)
                };
                for node in nodes {
                    ctx.refresh(node);
                }
                let _ = ctx.event_tx.send(PwEvent::DevicesChanged);
            }
            return;
        }
        ParamType::Route => {}
        _ => return,
    }
    let Some(route) = bytes.and_then(mixer::parse_route) else {
        return;
    };
    let nodes = {
        let mut m = ctx.mixer.borrow_mut();
        m.set_route(id, index, route);
        m.nodes_on_device(id)
    };
    for node in nodes {
        ctx.refresh(node);
    }
}

pub(super) fn clear_graph(graph: &GraphState, event_tx: &Sender<PwEvent>) {
    for link in graph.get_all_links() {
        let _ = event_tx.send(PwEvent::LinkRemoved(link.id));
    }
    for node in graph.get_all_nodes() {
        for port in graph.get_ports_for_node(node.id) {
            let _ = event_tx.send(PwEvent::PortRemoved {
                port_id: port.id,
                node_id: port.node_id,
            });
        }
        let _ = event_tx.send(PwEvent::NodeRemoved(node.id));
    }
    graph.clear();
    let _ = event_tx.send(PwEvent::BatchComplete);
}
