use super::*;
use crate::osc::slug;

impl qobject::AppController {
    pub(super) fn osc_list_nodes(&self, from: SocketAddr) -> bool {
        let Some(graph) = self.rust().graph.clone() else {
            return false;
        };
        let mut nodes: Vec<Node> = graph.get_all_nodes().into_iter().filter(|n| n.ready).collect();
        nodes.sort_by_key(|n| n.id);
        for n in nodes {
            let Some((level, muted)) = self.volume_state(&n) else {
                continue;
            };
            self.osc_reply(
                from,
                "/zestbay/node",
                vec![
                    OscType::String(slug(&self.volume_key(&n))),
                    OscType::String(self.volume_name(&n)),
                    OscType::Float(level as f32),
                    OscType::Int(muted as i32),
                ],
            );
        }
        false
    }

    pub(super) fn osc_node_volume(
        mut self: Pin<&mut Self>,
        from: SocketAddr,
        node: String,
        value: Option<f32>,
    ) -> bool {
        let Some(n) = self.find_osc_node(&node) else {
            log::debug!("OSC: no node with a volume called \"{node}\"");
            return false;
        };
        match value {
            Some(v) => {
                self.as_mut().set_target_level(n.id, v.clamp(0.0, 1.0) as f64);
                true
            }
            None => {
                if let Some((level, muted)) = self.volume_state(&n) {
                    self.osc_reply(
                        from,
                        "/zestbay/volume",
                        vec![
                            OscType::String(slug(&self.volume_key(&n))),
                            OscType::Float(level as f32),
                            OscType::Int(muted as i32),
                        ],
                    );
                }
                false
            }
        }
    }

    pub(super) fn osc_node_mute(mut self: Pin<&mut Self>, node: String, muted: Option<bool>) -> bool {
        let Some(n) = self.find_osc_node(&node) else {
            log::debug!("OSC: no node with a volume called \"{node}\"");
            return false;
        };
        let current = self.volume_state(&n).map(|s| s.1).unwrap_or(false);
        self.as_mut().set_target_muted(n.id, muted.unwrap_or(!current));
        true
    }

    pub(super) fn osc_master_volume(mut self: Pin<&mut Self>, from: SocketAddr, value: Option<f32>) -> bool {
        let Some(n) = self.master_node() else {
            log::debug!("OSC: no master volume node");
            return false;
        };
        match value {
            Some(v) => {
                self.as_mut().set_target_level(n.id, v.clamp(0.0, 1.0) as f64);
                self.show_volume_osd(&n);
                true
            }
            None => {
                if let Some((level, muted)) = self.volume_state(&n) {
                    self.osc_reply(
                        from,
                        "/zestbay/master",
                        vec![
                            OscType::String(self.volume_name(&n)),
                            OscType::Float(level as f32),
                            OscType::Int(muted as i32),
                        ],
                    );
                }
                false
            }
        }
    }

    pub(super) fn osc_master_mute(mut self: Pin<&mut Self>, muted: Option<bool>) -> bool {
        match muted {
            None => {
                self.as_mut().toggle_master_mute();
                true
            }
            Some(m) => {
                let Some(n) = self.master_node() else {
                    return false;
                };
                self.as_mut().set_target_muted(n.id, m);
                self.show_volume_osd(&n);
                true
            }
        }
    }
}
