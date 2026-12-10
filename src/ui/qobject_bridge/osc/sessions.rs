use super::*;

impl qobject::AppController {
    pub(super) fn osc_list_sessions(&self, from: SocketAddr) -> bool {
        let current = crate::session::current_name();
        for name in crate::session::list() {
            let is_current = current.as_deref() == Some(name.as_str());
            self.osc_reply(
                from,
                "/zestbay/session",
                vec![OscType::String(name), OscType::Int(is_current as i32)],
            );
        }
        false
    }

    pub(super) fn osc_load_session(mut self: Pin<&mut Self>, from: SocketAddr, name: String) -> bool {
        if let Err(e) = self.as_mut().begin_session_swap(&name) {
            log::warn!("OSC: could not load session \"{name}\": {e}");
            self.osc_reply(from, "/zestbay/error", vec![OscType::String(e)]);
        }
        false
    }
}
