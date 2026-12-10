use super::*;

impl qobject::AppController {
    pub(in crate::ui::qobject_bridge) fn poll_custom_themes(mut self: Pin<&mut Self>) {
        if self
            .rust()
            .themes_checked_at
            .is_some_and(|t| t.elapsed() < Duration::from_secs(1))
        {
            return;
        }
        self.as_mut().rust_mut().themes_checked_at = Some(Instant::now());
        let stamp: Vec<(String, Option<std::time::SystemTime>, u64)> =
            crate::theme_css::list_files()
                .into_iter()
                .map(|(name, _, modified, len)| (name, modified, len))
                .collect();
        if stamp != self.rust().themes_stamp {
            self.as_mut().rust_mut().themes_stamp = stamp;
            let rev = self.rust().custom_themes_rev.wrapping_add(1);
            self.as_mut().set_custom_themes_rev(rev);
        }
    }

    pub fn get_custom_themes_json(self: Pin<&mut Self>) -> QString {
        let themes: Vec<serde_json::Value> = crate::theme_css::load_all()
            .into_iter()
            .map(|(name, theme)| {
                serde_json::json!({
                    "id": format!("custom:{name}"),
                    "name": name,
                    "dark": theme.dark,
                    "light": theme.light,
                })
            })
            .collect();
        QString::from(&serde_json::Value::Array(themes).to_string())
    }

    pub fn themes_folder(self: Pin<&mut Self>) -> QString {
        let dir = crate::theme_css::themes_dir();
        if let Err(e) = std::fs::create_dir_all(&dir) {
            log::warn!("Could not create {}: {}", dir.display(), e);
        }
        QString::from(&dir.to_string_lossy().to_string())
    }
}
