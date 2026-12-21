use super::*;
use zestbay_ctl::Switch;

impl AppController {
    pub(super) fn subgraph_json(&self, def: &SubgraphDef) -> Value {
        let sgs = &self.rust().subgraphs;
        json!({
            "id": def.id,
            "name": def.name,
            "parent": def.parent.as_deref().and_then(|p| sgs.find(p)).map(|p| p.name.clone()),
            "inputs": def.inputs,
            "outputs": def.outputs,
            "bypassed": def.bypassed,
            "bypassedAbove": sgs.bypassed_above(&def.id),
            "off": def.off,
            "offAbove": sgs.off_above(&def.id),
            "plugins": sgs.tree_members(&def.id).len(),
            "nested": sgs.subtree(&def.id).len() - 1,
        })
    }

    pub(super) fn control_subgraphs(&self) -> Reply {
        let list: Vec<Value> = self.rust().subgraphs.defs.iter().map(|d| self.subgraph_json(d)).collect();
        Ok((json!(list), false))
    }

    pub(super) fn control_subgraph_bypass(mut self: Pin<&mut Self>, subgraph: String, state: Switch) -> Reply {
        let def = self.resolve_subgraph(&subgraph)?;
        self.as_mut()
            .set_subgraph_bypass(String::from(&def.id), state.apply(def.bypassed));
        let after = self.resolve_subgraph(&def.id)?;
        Ok((self.subgraph_json(&after), true))
    }

    pub(super) fn control_subgraph_off(mut self: Pin<&mut Self>, subgraph: String, state: Switch) -> Reply {
        let def = self.resolve_subgraph(&subgraph)?;
        self.as_mut().set_subgraph_off(String::from(&def.id), state.apply(def.off));
        let after = self.resolve_subgraph(&def.id)?;
        Ok((self.subgraph_json(&after), true))
    }
}
