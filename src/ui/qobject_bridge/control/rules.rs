use super::*;

impl qobject::AppController {
    pub(super) fn control_rules(mut self: Pin<&mut Self>) -> Reply {
        let rules = Self::json_call(self.as_mut().get_rules_json());
        Ok((
            json!({
                "enabled": self.rust().patchbay_enabled,
                "exclusive": self.rust().patchbay_exclusive,
                "rules": rules,
            }),
            false,
        ))
    }

    pub(super) fn control_rules_set(mut self: Pin<&mut Self>, state: zestbay_ctl::Switch) -> Reply {
        let on = state.apply(self.rust().patchbay_enabled);
        self.as_mut().toggle_patchbay(on);
        if on {
            self.as_mut().apply_rules();
        }
        Ok((json!({ "enabled": on }), false))
    }

    pub(super) fn control_exclusive(mut self: Pin<&mut Self>, state: Option<zestbay_ctl::Switch>) -> Reply {
        match state {
            None => Ok((json!({ "exclusive": self.rust().patchbay_exclusive }), false)),
            Some(state) => {
                let on = state.apply(self.rust().patchbay_exclusive);
                self.as_mut().toggle_patchbay_exclusive(on);
                Ok((json!({ "exclusive": on }), false))
            }
        }
    }

    pub(super) fn control_rules_apply(mut self: Pin<&mut Self>) -> Reply {
        if !self.rust().patchbay_enabled {
            return Err("Patchbay rules are off; turn them on with: zbctl rules on".into());
        }
        self.as_mut().apply_rules();
        Ok((json!({ "applied": true }), false))
    }

    pub(super) fn control_rules_snapshot(mut self: Pin<&mut Self>) -> Reply {
        self.as_mut().snapshot_rules();
        let count = self.rust().patchbay.as_ref().map(|p| p.rules().len()).unwrap_or(0);
        Ok((json!({ "rules": count }), false))
    }

    pub(super) fn control_rule_set(mut self: Pin<&mut Self>, id: String, state: zestbay_ctl::Switch) -> Reply {
        let id = self.resolve_rule(&id)?;
        let current = self
            .rust()
            .patchbay
            .as_ref()
            .and_then(|p| p.rules().iter().find(|r| r.id == id).map(|r| r.enabled))
            .unwrap_or(false);
        let want = state.apply(current);
        if want != current {
            self.as_mut().toggle_rule(QString::from(&id));
        }
        Ok((json!({ "id": id, "enabled": want }), false))
    }

    pub(super) fn control_rule_remove(mut self: Pin<&mut Self>, id: String) -> Reply {
        let id = self.resolve_rule(&id)?;
        self.as_mut().remove_rule(QString::from(&id));
        Ok((json!({ "removed": id }), false))
    }
}
