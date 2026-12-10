use std::ffi::CString;
use std::path::{Path, PathBuf};

use vst3::Steinberg::*;

use crate::plugin::types::*;

mod bundle;
mod category;
mod class_id;
mod classes;
mod module;

pub use bundle::find_bundle_binary;
pub use class_id::hex_to_tuid;

use classes::collect_audio_classes;
use module::{call_module_exit, open_module, plugin_factory};

static CACHE: crate::clap::scanner::ScanCache = crate::clap::scanner::ScanCache::new();

pub fn cached_plugin(uri: &str) -> Option<PluginInfo> {
    CACHE.get(uri)
}

pub(crate) fn discover_plugins() -> Vec<PathBuf> {
    crate::plugin::scan::discover(&expand_search_dirs(), "vst3", false)
}

pub(crate) fn scan_discovered(paths: &[PathBuf], progress: &(impl Fn() + Sync)) -> Vec<PluginInfo> {
    let mut plugins = crate::plugin::scan::scan_libraries("vst3", paths, progress);
    plugins.sort_by_cached_key(|p| p.name.to_lowercase());
    log::info!("VST3: found {} plugins total", plugins.len());
    CACHE.store(&plugins);
    plugins
}

fn expand_search_dirs() -> Vec<PathBuf> {
    crate::plugin::paths::search_dirs(crate::plugin::paths::Format::Vst3)
}

pub(crate) fn scan_vst3_bundle(bundle_path: &Path, plugins: &mut Vec<PluginInfo>) {
    let so_path = match find_bundle_binary(bundle_path) {
        Some(p) => p,
        None => {
            log::debug!("VST3: no .so found in {}", bundle_path.display());
            return;
        }
    };

    let so_str = match so_path.to_str() {
        Some(s) => s,
        None => return,
    };

    let bundle_str = match bundle_path.to_str() {
        Some(s) => s,
        None => return,
    };

    log::info!("VST3: loading bundle {}", bundle_path.display());

    let c_path = match CString::new(so_str) {
        Ok(p) => p,
        Err(_) => return,
    };

    unsafe {
        let Some(lib) = open_module(&c_path, so_str) else {
            return;
        };
        let Some(factory) = plugin_factory(lib, so_str) else {
            return;
        };

        collect_audio_classes(&factory, bundle_str, plugins);

        drop(factory);

        call_module_exit(lib);
    }
}
