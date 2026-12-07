use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::RwLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Format {
    Lv2,
    Clap,
    Vst3,
    Vst2,
    Ladspa,
}

impl Format {
    pub const ALL: [Format; 5] = [
        Format::Lv2,
        Format::Clap,
        Format::Vst3,
        Format::Vst2,
        Format::Ladspa,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Format::Lv2 => "lv2",
            Format::Clap => "clap",
            Format::Vst3 => "vst3",
            Format::Vst2 => "vst2",
            Format::Ladspa => "ladspa",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Format::Lv2 => "LV2",
            Format::Clap => "CLAP",
            Format::Vst3 => "VST3",
            Format::Vst2 => "VST2",
            Format::Ladspa => "LADSPA",
        }
    }

    pub fn env_var(self) -> &'static str {
        match self {
            Format::Lv2 => "LV2_PATH",
            Format::Clap => "CLAP_PATH",
            Format::Vst3 => "VST3_PATH",
            Format::Vst2 => "VST_PATH",
            Format::Ladspa => "LADSPA_PATH",
        }
    }

    pub fn standard_dirs(self) -> &'static [&'static str] {
        match self {
            Format::Lv2 => &[
                "~/.lv2",
                "/usr/local/lib/lv2",
                "/usr/lib/lv2",
                "/usr/local/lib64/lv2",
                "/usr/lib64/lv2",
            ],
            Format::Clap => &[
                "~/.clap",
                "/usr/lib/clap",
                "/usr/local/lib/clap",
                "/usr/lib64/clap",
                "/usr/local/lib64/clap",
            ],
            Format::Vst3 => &[
                "~/.vst3",
                "/usr/lib/vst3",
                "/usr/local/lib/vst3",
                "/usr/lib64/vst3",
                "/usr/local/lib64/vst3",
            ],
            Format::Vst2 => &[
                "~/.vst",
                "~/.vst2",
                "/usr/lib/vst",
                "/usr/local/lib/vst",
                "/usr/lib64/vst",
                "/usr/local/lib64/vst",
                "/usr/lib/vst2",
                "/usr/local/lib/vst2",
                "/usr/lib64/vst2",
                "/usr/local/lib64/vst2",
            ],
            Format::Ladspa => &[
                "~/.ladspa",
                "/usr/lib/ladspa",
                "/usr/local/lib/ladspa",
                "/usr/lib64/ladspa",
                "/usr/local/lib64/ladspa",
            ],
        }
    }

    pub fn from_key(key: &str) -> Option<Format> {
        Format::ALL.into_iter().find(|f| f.key() == key)
    }

    fn index(self) -> usize {
        Format::ALL.iter().position(|f| *f == self).unwrap_or(0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FormatPaths {
    #[serde(default)]
    pub extra: Vec<String>,
    #[serde(default = "default_true")]
    pub standard: bool,
}

fn default_true() -> bool {
    true
}

impl Default for FormatPaths {
    fn default() -> Self {
        Self {
            extra: Vec::new(),
            standard: true,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PluginPaths {
    #[serde(default)]
    pub lv2: FormatPaths,
    #[serde(default)]
    pub clap: FormatPaths,
    #[serde(default)]
    pub vst3: FormatPaths,
    #[serde(default)]
    pub vst2: FormatPaths,
    #[serde(default)]
    pub ladspa: FormatPaths,
}

impl PluginPaths {
    pub fn get(&self, format: Format) -> &FormatPaths {
        match format {
            Format::Lv2 => &self.lv2,
            Format::Clap => &self.clap,
            Format::Vst3 => &self.vst3,
            Format::Vst2 => &self.vst2,
            Format::Ladspa => &self.ladspa,
        }
    }

    pub fn get_mut(&mut self, format: Format) -> &mut FormatPaths {
        match format {
            Format::Lv2 => &mut self.lv2,
            Format::Clap => &mut self.clap,
            Format::Vst3 => &mut self.vst3,
            Format::Vst2 => &mut self.vst2,
            Format::Ladspa => &mut self.ladspa,
        }
    }
}

#[derive(Debug, Clone, Default)]
struct Overrides {
    extra: [Vec<PathBuf>; 5],
    no_standard: bool,
}

static CONFIG: RwLock<Option<PluginPaths>> = RwLock::new(None);
static OVERRIDES: RwLock<Option<Overrides>> = RwLock::new(None);

pub fn set_config(paths: PluginPaths) {
    if let Ok(mut slot) = CONFIG.write() {
        *slot = Some(paths);
    }
}

pub fn config() -> PluginPaths {
    CONFIG
        .read()
        .ok()
        .and_then(|c| c.clone())
        .unwrap_or_default()
}

pub fn set_overrides(extra: impl IntoIterator<Item = (Format, Vec<PathBuf>)>, no_standard: bool) {
    let mut o = Overrides {
        no_standard,
        ..Overrides::default()
    };
    for (format, dirs) in extra {
        o.extra[format.index()].extend(dirs);
    }
    if let Ok(mut slot) = OVERRIDES.write() {
        *slot = Some(o);
    }
}

pub fn override_dirs(format: Format) -> Vec<PathBuf> {
    OVERRIDES
        .read()
        .ok()
        .and_then(|o| o.as_ref().map(|o| o.extra[format.index()].clone()))
        .unwrap_or_default()
}

pub fn standard_disabled_by_override() -> bool {
    OVERRIDES
        .read()
        .ok()
        .and_then(|o| o.as_ref().map(|o| o.no_standard))
        .unwrap_or(false)
}

pub fn expand(dir: &str) -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_default();
    match dir.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => PathBuf::from(format!("{home}{rest}")),
        _ => PathBuf::from(dir),
    }
}

pub fn env_dirs(format: Format) -> Vec<PathBuf> {
    std::env::var(format.env_var())
        .map(|v| v.split(':').filter(|s| !s.is_empty()).map(expand).collect())
        .unwrap_or_default()
}

pub fn uses_standard(format: Format) -> bool {
    config().get(format).standard && !standard_disabled_by_override()
}

pub fn is_customized(format: Format) -> bool {
    !override_dirs(format).is_empty() || !config().get(format).extra.is_empty() || !uses_standard(format)
}

pub fn env_replaces_standard(format: Format) -> bool {
    format == Format::Lv2 && !env_dirs(format).is_empty()
}

pub fn search_dirs(format: Format) -> Vec<PathBuf> {
    let cfg = config();
    let mut candidates = override_dirs(format);
    candidates.extend(cfg.get(format).extra.iter().map(|d| expand(d)));
    candidates.extend(env_dirs(format));
    if uses_standard(format) && !env_replaces_standard(format) {
        candidates.extend(format.standard_dirs().iter().map(|d| expand(d)));
    }
    dedup(candidates, format.label())
}

pub fn joined(format: Format) -> String {
    search_dirs(format)
        .iter()
        .map(|d| d.to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join(":")
}

fn dedup(candidates: Vec<PathBuf>, label: &str) -> Vec<PathBuf> {
    let mut seen = HashSet::new();
    candidates
        .into_iter()
        .filter(|path| {
            let canonical = std::fs::canonicalize(path).unwrap_or_else(|_| path.clone());
            let new = seen.insert(canonical);
            if !new {
                log::debug!("{}: skipping duplicate directory {}", label, path.display());
            }
            new
        })
        .collect()
}

pub fn apply_to_child(cmd: &mut std::process::Command) {
    if is_customized(Format::Lv2) {
        cmd.env(Format::Lv2.env_var(), joined(Format::Lv2));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expand_only_replaces_a_leading_home_tilde() {
        let home = std::env::var("HOME").unwrap_or_default();
        assert_eq!(expand("~/.clap"), PathBuf::from(format!("{home}/.clap")));
        assert_eq!(expand("~"), PathBuf::from(home));
        assert_eq!(expand("~other/x"), PathBuf::from("~other/x"));
        assert_eq!(expand("/opt/clap"), PathBuf::from("/opt/clap"));
    }

    #[test]
    fn dedup_keeps_first_occurrence() {
        let dirs = dedup(
            vec![
                PathBuf::from("/nonexistent/a"),
                PathBuf::from("/nonexistent/b"),
                PathBuf::from("/nonexistent/a"),
            ],
            "TEST",
        );
        assert_eq!(
            dirs,
            vec![PathBuf::from("/nonexistent/a"), PathBuf::from("/nonexistent/b")]
        );
    }

    #[test]
    fn config_round_trips_with_missing_fields() {
        let parsed: PluginPaths = serde_json::from_str(r#"{"clap":{"extra":["/opt/clap"]}}"#).unwrap();
        assert_eq!(parsed.clap.extra, vec!["/opt/clap".to_string()]);
        assert!(parsed.clap.standard);
        assert!(parsed.lv2.standard);
    }
}
