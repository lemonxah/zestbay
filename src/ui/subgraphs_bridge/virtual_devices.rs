use super::*;

impl qobject::AppController {
    fn device_names(&self) -> Vec<String> {
        let Some(graph) = self.rust().graph.as_ref() else { return Vec::new() };
        graph
            .get_all_nodes()
            .into_iter()
            .filter(|n| n.vdev_id.is_none() && n.subgraph.is_none())
            .filter(|n| {
                matches!(
                    n.node_type,
                    Some(crate::pipewire::NodeType::Sink) | Some(crate::pipewire::NodeType::Source)
                )
            })
            .map(|n| n.display_name().to_string())
            .collect()
    }

    pub fn get_virtual_devices_json(self: Pin<&mut Self>) -> QString {
        QString::from(&serde_json::to_string(&self.rust().subgraphs.vdevs).unwrap_or_else(|_| "[]".into()))
    }

    pub fn add_virtual_device(mut self: Pin<&mut Self>, name: QString, kind: QString, channels: u32) -> QString {
        let name = name.to_string().trim().replace(['"', '\\', '\n', '\r'], "");
        if name.is_empty() {
            return QString::default();
        }
        let mut taken: Vec<String> = self.rust().subgraphs.vdevs.iter().map(|v| v.name.clone()).collect();
        taken.extend(self.device_names());
        let vd = VirtualDevice {
            id: sg::new_id("vd"),
            name: sg::unique_name(&name, &taken),
            kind: if kind.to_string() == "source" { VirtualDeviceKind::Source } else { VirtualDeviceKind::Sink },
            channels: channels.clamp(1, sg::MAX_CHANNELS),
        };
        log::info!("Adding virtual device '{}' ({:?}, {} ch)", vd.name, vd.kind, vd.channels);
        self.send_owned(vd.key(), Some(vd.node_spec()));
        self.as_mut().rust_mut().forgotten_link_nodes.remove(&vd.name);
        let id = vd.id.clone();
        self.as_mut().rust_mut().subgraphs.vdevs.push(vd);
        self.persist_subgraphs();
        self.as_mut().subgraphs_changed();
        QString::from(&id)
    }

    pub fn update_virtual_device(mut self: Pin<&mut Self>, id: QString, name: QString, channels: u32) {
        let id = id.to_string();
        let name = name.to_string().trim().replace(['"', '\\', '\n', '\r'], "");
        let Some(old) = self.rust().subgraphs.vdevs.iter().find(|v| v.id == id).cloned() else { return };
        let mut vd = old.clone();
        if !name.is_empty() && name != old.name {
            let mut taken: Vec<String> = self
                .rust()
                .subgraphs
                .vdevs
                .iter()
                .filter(|v| v.id != id)
                .map(|v| v.name.clone())
                .collect();
            taken.extend(self.device_names());
            vd.name = sg::unique_name(&name, &taken);
        }
        vd.channels = channels.clamp(1, sg::MAX_CHANNELS);
        if vd == old {
            return;
        }
        if vd.name != old.name {
            self.as_mut().forget_plugin_links(&old.name);
        }
        self.send_owned(vd.key(), Some(vd.node_spec()));
        if let Some(v) = self.as_mut().rust_mut().subgraphs.vdevs.iter_mut().find(|v| v.id == id) {
            *v = vd;
        }
        self.persist_subgraphs();
        self.as_mut().subgraphs_changed();
    }

    pub fn remove_virtual_device(mut self: Pin<&mut Self>, id: QString) {
        let id = id.to_string();
        let Some(vd) = self.rust().subgraphs.vdevs.iter().find(|v| v.id == id).cloned() else { return };
        log::info!("Removing virtual device '{}'", vd.name);
        self.send_owned(vd.key(), None);
        self.as_mut().forget_plugin_links(&vd.name);
        self.as_mut().rust_mut().subgraphs.vdevs.retain(|v| v.id != id);
        self.persist_subgraphs();
        self.as_mut().subgraphs_changed();
    }
}
