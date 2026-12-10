use super::*;

const JOB_TIMEOUT: Duration = Duration::from_secs(5);

impl qobject::AppController {
    pub(in crate::ui::qobject_bridge) fn process_subgraph_jobs(mut self: Pin<&mut Self>) {
        let Some(graph) = self.rust().graph.clone() else { return };
        let nodes = graph.get_all_nodes();
        let jobs = std::mem::take(&mut self.as_mut().rust_mut().subgraphs.jobs);
        let mut keep = Vec::new();
        let mut disconnects = Vec::new();
        let mut removes = Vec::new();
        for job in jobs {
            let up = job.connects.iter().all(|l| sgui::named_link_live(&graph, &nodes, l));
            if up || job.started.elapsed() >= JOB_TIMEOUT {
                if !up {
                    log::warn!("Subgraph reroute: not all new links came up; finishing anyway");
                }
                disconnects.extend(job.disconnects);
                removes.extend(job.remove_keys);
            } else {
                keep.push(job);
            }
        }
        self.as_mut().rust_mut().subgraphs.jobs = keep;
        if let Some(ref tx) = self.rust().cmd_tx {
            for (out_port, in_port) in disconnects {
                if let Some(link) = graph.find_link(out_port, in_port) {
                    let _ = tx.send(PwCommand::Disconnect { link_id: link.id });
                }
            }
        }
        for key in removes {
            self.send_owned(key, None);
        }
    }

    pub(in crate::ui::qobject_bridge) fn send_owned(&self, key: String, spec: Option<OwnedNodeSpec>) {
        if let Some(ref tx) = self.rust().cmd_tx {
            let _ = tx.send(PwCommand::SetOwnedNode { key, spec });
        }
    }

    pub(super) fn sync_subgraph_nodes(mut self: Pin<&mut Self>, def: &SubgraphDef) {
        for name in sg::edge_node_names(def) {
            self.as_mut().rust_mut().forgotten_link_nodes.remove(&name);
        }
        for (key, spec) in def.node_specs() {
            self.send_owned(key, spec);
        }
    }

    pub(super) fn queue_links(mut self: Pin<&mut Self>, links: &[NamedLink]) {
        {
            let mut rust = self.as_mut().rust_mut();
            for l in links {
                let saved = SavedPluginLink {
                    output_node_name: l.out.node.clone(),
                    output_port_name: l.out.port.clone(),
                    input_node_name: l.inp.node.clone(),
                    input_port_name: l.inp.port.clone(),
                };
                if !rust.pending_links.iter().any(|p| p.link == saved) {
                    rust.pending_links.push(PendingLink::new(saved));
                }
            }
            rust.links_retry_due = true;
        }
        self.as_mut().mark_links_dirty();
    }
}
