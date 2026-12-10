use super::*;

pub(super) fn grouping_endpoint_maps(
    def: &SubgraphDef,
    plan: &sg::GroupPlan,
    member_names: &HashSet<String>,
) -> (EndpointMap, EndpointMap) {
    let mut targets = EndpointMap::default();
    for (from, to) in &plan.port_map_in {
        targets.add((&from.node, &from.port), (&to.node, &to.port));
    }
    let mut sources = EndpointMap::default();
    for (from, to) in &plan.port_map_out {
        sources.add((&from.node, &from.port), (&to.node, &to.port));
    }
    for name in member_names {
        if def.has_in() {
            targets.nodes.entry(name.clone()).or_insert_with(|| vec![def.in_ext_node()]);
        }
        if def.has_out() {
            sources.nodes.entry(name.clone()).or_insert_with(|| vec![def.out_ext_node()]);
        }
    }
    (targets, sources)
}

pub(super) fn updated_endpoint_map(
    old: &SubgraphDef,
    new: &SubgraphDef,
    pairs: &HashMap<PlanEnd, PlanEnd>,
) -> EndpointMap {
    let mut rules_map = EndpointMap::default();
    for (a, b) in pairs {
        rules_map.ports.entry((a.node.clone(), a.port.clone())).or_default().push((b.node.clone(), b.port.clone()));
    }
    rules_map.nodes.insert(old.in_ext_node(), vec![new.in_ext_node()]);
    rules_map.nodes.insert(old.out_ext_node(), vec![new.out_ext_node()]);
    rules_map
}

pub(super) fn ungrouping_endpoint_maps(def: &SubgraphDef, links: &[NamedLink]) -> (EndpointMap, EndpointMap) {
    let mut targets = EndpointMap::default();
    let mut sources = EndpointMap::default();
    for (ext, int, is_in) in sg::edge_port_pairs(def) {
        if is_in {
            for l in links.iter().filter(|l| l.out == int) {
                targets.add((&ext.node, &ext.port), (&l.inp.node, &l.inp.port));
            }
        } else {
            for l in links.iter().filter(|l| l.inp == int) {
                sources.add((&ext.node, &ext.port), (&l.out.node, &l.out.port));
            }
        }
    }
    (targets, sources)
}

impl qobject::AppController {
    pub(super) fn remap_rules_with(mut self: Pin<&mut Self>, targets: &EndpointMap, sources: &EndpointMap, skip: &HashSet<String>) {
        let changed = match self.as_mut().rust_mut().patchbay.as_mut() {
            Some(pb) => {
                let a = pb.remap_rules(targets, true, skip);
                let b = pb.remap_rules(sources, false, skip);
                a || b
            }
            None => false,
        };
        if changed {
            log::info!("Subgraph: rules updated for the new endpoints");
            save_rules(self.rust().patchbay.as_ref());
            self.as_mut().rules_changed();
        }
    }
}
