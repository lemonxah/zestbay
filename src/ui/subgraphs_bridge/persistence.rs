use super::*;

const VDEV_START_DELAY: Duration = Duration::from_secs(2);

fn keep_pre_upgrade_copy(file: &str) {
    let src = config_path(file);
    let dst = config_path(&format!("{file}.pre-upgrade"));
    if src.exists() && !dst.exists() {
        match std::fs::copy(&src, &dst) {
            Ok(_) => log::info!("Kept the pre-upgrade {} as {}", file, dst.display()),
            Err(e) => log::warn!("Could not keep a copy of {}: {}", file, e),
        }
    }
}

fn name_taken_by_other_device(nodes: &[Node], vd: &VirtualDevice) -> bool {
    nodes.iter().any(|n| {
        n.ready
            && n.vdev_id.is_none()
            && n.subgraph.is_none()
            && n.display_name() == vd.name
            && n.node_type
                == Some(match vd.kind {
                    VirtualDeviceKind::Sink => crate::pipewire::NodeType::Sink,
                    VirtualDeviceKind::Source => crate::pipewire::NodeType::Source,
                })
    })
}

fn name_conflict_notes(dropped: &[VirtualDevice], skipped: &[String]) -> Vec<String> {
    let mut notes = Vec::new();
    if !dropped.is_empty() {
        let names: Vec<&str> = dropped.iter().map(|d| d.name.as_str()).collect();
        notes.push(format!(
            "Virtual devices from an older ZestBay version were not recreated because a device with the same name already exists (e.g. from your PipeWire config): {}. The old list is kept as virtual_devices.json.pre-upgrade.",
            names.join(", ")
        ));
    }
    if !skipped.is_empty() {
        notes.push(format!(
            "Not created because another device already uses the name: {}. Rename the other device or this one to use it.",
            skipped.join(", ")
        ));
    }
    notes
}

impl qobject::AppController {
    pub(in crate::ui::qobject_bridge) fn load_subgraphs(mut self: Pin<&mut Self>) {
        let mut defs: Vec<SubgraphDef> = load_config("subgraphs.json").ok().flatten().unwrap_or_default();
        let mut vdevs: Vec<VirtualDevice> =
            load_config("virtual_devices.json").ok().flatten().unwrap_or_default();
        let defs_upgraded = sg::upgrade_subgraphs(&mut defs);
        let legacy = sg::upgrade_vdevs(&mut vdevs);
        if defs_upgraded {
            keep_pre_upgrade_copy("subgraphs.json");
        }
        if !legacy.is_empty() {
            keep_pre_upgrade_copy("virtual_devices.json");
            log::info!("virtual_devices.json: upgraded {} entries from an older version", legacy.len());
        }
        if !defs.is_empty() || !vdevs.is_empty() {
            log::info!("Restoring {} subgraphs and {} virtual devices", defs.len(), vdevs.len());
        }
        for def in &defs {
            self.as_mut().sync_subgraph_nodes(def);
        }
        {
            let sgs = &mut self.as_mut().rust_mut().subgraphs;
            sgs.defs = defs;
            sgs.vdevs = vdevs;
            sgs.legacy_vdevs = legacy;
            sgs.vdev_start_at = (!sgs.vdevs.is_empty()).then(|| Instant::now() + VDEV_START_DELAY);
        }
        if defs_upgraded || !self.rust().subgraphs.legacy_vdevs.is_empty() {
            self.persist_subgraphs();
        }
        if self.rust().subgraphs.defs.iter().any(|d| d.off) {
            self.sync_subgraph_switches();
        }
    }

    pub(in crate::ui::qobject_bridge) fn start_virtual_devices(mut self: Pin<&mut Self>) {
        let Some(graph) = self.rust().graph.clone() else { return };
        let nodes = graph.get_all_nodes();
        if nodes.is_empty() {
            self.as_mut().rust_mut().subgraphs.vdev_start_at = Some(Instant::now() + VDEV_START_DELAY);
            return;
        }
        self.as_mut().rust_mut().subgraphs.vdev_start_at = None;
        let vdevs = self.rust().subgraphs.vdevs.clone();
        let legacy = std::mem::take(&mut self.as_mut().rust_mut().subgraphs.legacy_vdevs);
        let mut dropped = Vec::new();
        let mut skipped = Vec::new();
        for vd in &vdevs {
            if name_taken_by_other_device(&nodes, vd) {
                if legacy.contains(&vd.id) {
                    dropped.push(vd.clone());
                } else {
                    skipped.push(vd.name.clone());
                }
                continue;
            }
            self.send_owned(vd.key(), Some(vd.node_spec()));
        }
        if !dropped.is_empty() {
            self.as_mut()
                .rust_mut()
                .subgraphs
                .vdevs
                .retain(|v| !dropped.iter().any(|d| d.id == v.id));
            self.persist_subgraphs();
            self.as_mut().subgraphs_changed();
        }
        for n in name_conflict_notes(&dropped, &skipped) {
            log::warn!("{}", n);
            self.as_mut().error_occurred(QString::from(&n));
        }
    }

    pub(in crate::ui::qobject_bridge) fn persist_subgraphs(&self) {
        let sgs = &self.rust().subgraphs;
        let defs = serde_json::to_string_pretty(&sgs.defs).unwrap_or_default();
        write_config("subgraphs.json", defs.as_bytes(), sgs.defs.is_empty());
        let vdevs = serde_json::to_string_pretty(&sgs.vdevs).unwrap_or_default();
        write_config("virtual_devices.json", vdevs.as_bytes(), sgs.vdevs.is_empty());
    }
}
