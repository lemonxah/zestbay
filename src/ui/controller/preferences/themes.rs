use super::*;

impl AppController {
    pub fn get_custom_themes_json(self: Pin<&mut Self>) -> String {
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
        String::from(&serde_json::Value::Array(themes).to_string())
    }

    pub fn themes_folder(self: Pin<&mut Self>) -> String {
        let dir = crate::theme_css::themes_dir();
        if let Err(e) = std::fs::create_dir_all(&dir) {
            log::warn!("Could not create {}: {}", dir.display(), e);
        }
        String::from(&dir.to_string_lossy().to_string())
    }
}
