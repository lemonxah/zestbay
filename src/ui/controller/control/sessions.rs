use super::*;

impl AppController {
    pub(super) fn control_sessions() -> Reply {
        Ok((
            json!({
                "current": crate::session::current_name(),
                "path": crate::session::dir().to_string_lossy(),
                "sessions": crate::session::list(),
            }),
            false,
        ))
    }

    pub(super) fn control_session_switch(mut self: Pin<&mut Self>, name: String) -> Reply {
        self.as_mut().begin_session_swap(&name)?;
        Ok((json!({ "switching": name }), false))
    }

    pub(super) fn control_session_create(mut self: Pin<&mut Self>, name: String) -> Reply {
        crate::session::create(name.trim())?;
        self.as_mut().session_changed();
        Ok((json!({ "created": name.trim() }), false))
    }

    pub(super) fn control_session_rename(mut self: Pin<&mut Self>, name: String, new_name: String) -> Reply {
        let new_name = new_name.trim();
        let open = crate::session::current_name().as_deref() == Some(name.as_str());
        self.as_mut().begin_session_rename(&name, new_name)?;
        Ok((json!({ "renamed": name, "to": new_name, "reloading": open }), false))
    }

    pub(super) fn control_session_duplicate(mut self: Pin<&mut Self>, name: String, new_name: String) -> Reply {
        let new_name = new_name.trim();
        self.as_mut().begin_session_duplicate(&name, new_name)?;
        Ok((json!({ "duplicated": name, "to": new_name }), false))
    }

    pub(super) fn control_session_delete(mut self: Pin<&mut Self>, name: String) -> Reply {
        crate::session::delete(&name)?;
        self.as_mut().session_changed();
        Ok((json!({ "deleted": name }), false))
    }

    pub(super) fn control_vdevs(&self) -> Reply {
        Ok((json!(self.rust().subgraphs.vdevs), false))
    }

    pub(super) fn control_vdev_add(mut self: Pin<&mut Self>, name: String, kind: VdevKind, channels: u32) -> Reply {
        let kind = match kind {
            VdevKind::Sink => "sink",
            VdevKind::Source => "source",
        };
        let id = self
            .as_mut()
            .add_virtual_device(String::from(&name), String::from(kind), channels)
            .to_string();
        if id.is_empty() {
            return Err("Give the virtual device a name.".into());
        }
        let vd = self.resolve_vdev(&id)?;
        Ok((json!(vd), true))
    }

    pub(super) fn control_vdev_set(mut self: Pin<&mut Self>, vdev: String, name: Option<String>, channels: Option<u32>) -> Reply {
        let vd = self.resolve_vdev(&vdev)?;
        let new_name = name.unwrap_or_else(|| vd.name.clone());
        let new_channels = channels.unwrap_or(vd.channels);
        self.as_mut()
            .update_virtual_device(String::from(&vd.id), String::from(&new_name), new_channels);
        let after = self.resolve_vdev(&vd.id)?;
        Ok((json!(after), true))
    }

    pub(super) fn control_vdev_remove(mut self: Pin<&mut Self>, vdev: String) -> Reply {
        let vd = self.resolve_vdev(&vdev)?;
        self.as_mut().remove_virtual_device(String::from(&vd.id));
        Ok((json!({ "removed": vd.name }), true))
    }
}
