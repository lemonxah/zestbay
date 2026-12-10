use std::collections::HashMap;
use std::ffi::{CStr, CString};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;

use crate::plugin::types::*;

mod descriptor;
mod file;

use descriptor::*;

pub(crate) use file::scan_clap_file;

pub(crate) struct ScanCache {
    inner: Mutex<Option<(HashMap<String, PluginInfo>, Instant)>>,
}

impl ScanCache {
    pub(crate) const fn new() -> Self {
        Self {
            inner: Mutex::new(None),
        }
    }

    pub(crate) fn store(&self, plugins: &[PluginInfo]) {
        let map = plugins.iter().map(|p| (p.uri.clone(), p.clone())).collect();
        *self.inner.lock().unwrap_or_else(|e| e.into_inner()) = Some((map, Instant::now()));
    }

    pub(crate) fn get(&self, uri: &str) -> Option<PluginInfo> {
        let lock = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        lock.as_ref().and_then(|(map, _)| map.get(uri).cloned())
    }

    pub(crate) fn first_sharing(&self, id: &str) -> Option<PluginInfo> {
        let lock = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        lock.as_ref().and_then(|(map, _)| {
            map.values()
                .filter(|plugin| shares_id(plugin, id))
                .min_by(|a, b| a.uri.cmp(&b.uri))
                .cloned()
        })
    }
}

static CACHE: ScanCache = ScanCache::new();

pub fn cached_plugin(uri: &str) -> Option<PluginInfo> {
    CACHE.get(uri).or_else(|| CACHE.first_sharing(uri))
}

fn file_name(library_path: &str) -> String {
    Path::new(library_path)
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default()
}

pub fn clap_id(plugin: &PluginInfo) -> &str {
    let file = file_name(&plugin.library_path);
    plugin
        .uri
        .strip_suffix(file.as_str())
        .and_then(|rest| rest.strip_suffix('#'))
        .filter(|id| !file.is_empty() && !id.is_empty())
        .unwrap_or(&plugin.uri)
}

pub fn shares_id(plugin: &PluginInfo, id: &str) -> bool {
    plugin.format == PluginFormat::Clap && plugin.uri != id && clap_id(plugin) == id
}

pub(crate) fn separate_shared_ids(plugins: &mut [PluginInfo]) {
    let mut files: HashMap<String, Vec<String>> = HashMap::new();
    for plugin in plugins.iter() {
        let seen = files.entry(plugin.uri.clone()).or_default();
        if !seen.contains(&plugin.library_path) {
            seen.push(plugin.library_path.clone());
        }
    }
    for plugin in plugins.iter_mut() {
        if files.get(&plugin.uri).is_some_and(|seen| seen.len() > 1) {
            let file = file_name(&plugin.library_path);
            log::warn!(
                "CLAP: {} in {} uses the id {} that other plugin files also use; listing it as {}#{}",
                plugin.name,
                plugin.library_path,
                plugin.uri,
                plugin.uri,
                file
            );
            plugin.uri = format!("{}#{}", plugin.uri, file);
        }
    }
}

pub(crate) fn discover_plugins() -> Vec<PathBuf> {
    crate::plugin::scan::discover(&expand_search_dirs(), "clap", true)
}

pub(crate) fn scan_discovered(paths: &[PathBuf], progress: &(impl Fn() + Sync)) -> Vec<PluginInfo> {
    let mut plugins = crate::plugin::scan::scan_libraries("clap", paths, progress);
    separate_shared_ids(&mut plugins);
    plugins.sort_by_cached_key(|p| p.name.to_lowercase());
    log::info!("CLAP: found {} plugins total", plugins.len());
    CACHE.store(&plugins);
    plugins
}

fn expand_search_dirs() -> Vec<PathBuf> {
    crate::plugin::paths::search_dirs(crate::plugin::paths::Format::Clap)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(uri: &str) -> PluginInfo {
        PluginInfo {
            uri: uri.to_string(),
            name: uri.to_string(),
            format: PluginFormat::Clap,
            category: PluginCategory::Utility,
            author: None,
            ports: Vec::new(),
            audio_inputs: 0,
            audio_outputs: 0,
            control_inputs: 0,
            control_outputs: 0,
            required_features: Vec::new(),
            compatible: true,
            has_ui: false,
            library_path: format!("/x/{uri}.clap"),
            ladspa_ids: Vec::new(),
        }
    }

    fn in_file(id: &str, file: &str) -> PluginInfo {
        PluginInfo {
            library_path: format!("/usr/lib/clap/{file}.clap"),
            ..info(id)
        }
    }

    #[test]
    fn plugin_files_that_share_an_id_are_listed_apart() {
        let mut plugins = vec![
            in_file("studio.kx.distrho.MVerb", "3BandEQ"),
            in_file("studio.kx.distrho.MVerb", "MVerb"),
            in_file("org.example.only", "Only"),
        ];
        separate_shared_ids(&mut plugins);
        let uris: Vec<&str> = plugins.iter().map(|p| p.uri.as_str()).collect();
        assert_eq!(
            uris,
            ["studio.kx.distrho.MVerb#3BandEQ", "studio.kx.distrho.MVerb#MVerb", "org.example.only"]
        );
        assert_eq!(clap_id(&plugins[0]), "studio.kx.distrho.MVerb");
        assert_eq!(clap_id(&plugins[1]), "studio.kx.distrho.MVerb");
        assert_eq!(clap_id(&plugins[2]), "org.example.only");
    }

    #[test]
    fn an_id_with_a_hash_of_its_own_is_left_alone() {
        let mut plugins = vec![in_file("org.example#one", "Suite"), in_file("org.example#two", "Other")];
        separate_shared_ids(&mut plugins);
        assert_eq!(plugins[0].uri, "org.example#one");
        assert_eq!(clap_id(&plugins[0]), "org.example#one");
        assert_eq!(clap_id(&plugins[1]), "org.example#two");
        assert!(!shares_id(&plugins[0], "org.example"));
    }

    #[test]
    fn one_file_with_several_plugins_keeps_their_ids() {
        let mut plugins = vec![in_file("org.example.a", "Suite"), in_file("org.example.b", "Suite")];
        separate_shared_ids(&mut plugins);
        assert_eq!(plugins[0].uri, "org.example.a");
        assert_eq!(plugins[1].uri, "org.example.b");
    }

    #[test]
    fn a_saved_shared_id_still_finds_a_plugin() {
        let mut plugins = vec![
            in_file("studio.kx.distrho.MVerb", "MVerb"),
            in_file("studio.kx.distrho.MVerb", "3BandEQ"),
        ];
        separate_shared_ids(&mut plugins);
        let cache = ScanCache::new();
        cache.store(&plugins);
        assert!(cache.get("studio.kx.distrho.MVerb").is_none());
        assert_eq!(
            cache.first_sharing("studio.kx.distrho.MVerb").unwrap().library_path,
            "/usr/lib/clap/3BandEQ.clap"
        );
        assert_eq!(
            cache.get("studio.kx.distrho.MVerb#MVerb").unwrap().library_path,
            "/usr/lib/clap/MVerb.clap"
        );
        assert!(cache.first_sharing("org.example.other").is_none());
    }

    #[test]
    fn cache_returns_stored_plugin() {
        let cache = ScanCache::new();
        cache.store(&[info("a"), info("b")]);
        let found = cache.get("b");
        assert_eq!(found.unwrap().library_path, "/x/b.clap");
    }
}
