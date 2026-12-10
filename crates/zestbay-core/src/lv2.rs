pub mod atom_state;
pub mod filter;
pub mod host;
pub mod log;
pub mod options;
pub mod scanner;
pub mod state;
pub mod types;
pub mod ui;
pub mod ui_bridge_client;
pub mod urid;
pub mod worker;

#[cfg(test)]
mod tests;

pub use types::*;

const LILV_OPTION_LV2_PATH: &str = "http://drobilla.net/ns/lilv#lv2-path";

pub fn load_world() -> lilv::World {
    let world = lilv::World::new();
    if crate::plugin::paths::is_customized(crate::plugin::paths::Format::Lv2) {
        let path = crate::plugin::paths::joined(crate::plugin::paths::Format::Lv2);
        world.set_option(LILV_OPTION_LV2_PATH, &world.new_string(&path));
    }
    world.load_all();
    world
}

thread_local! {
    static THREAD_WORLD: std::cell::RefCell<Option<std::rc::Rc<lilv::World>>> =
        const { std::cell::RefCell::new(None) };
    static PARTIAL_WORLD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub fn world_is_partial() -> bool {
    PARTIAL_WORLD.with(|p| p.get())
}

pub fn plugin_bundle_uri(uri: &str) -> Option<String> {
    let (_, plugin) = find_in_thread_world(uri)?;
    plugin.bundle_uri().as_uri().map(str::to_string)
}

pub fn use_bundle_world(bundle_uri: &str) {
    let world = lilv::World::new();
    world.load_bundle(&world.new_uri(bundle_uri));
    world.load_plugin_classes();
    THREAD_WORLD.with(|w| *w.borrow_mut() = Some(std::rc::Rc::new(world)));
    PARTIAL_WORLD.with(|p| p.set(true));
}

pub fn thread_world() -> std::rc::Rc<lilv::World> {
    THREAD_WORLD.with(|w| {
        w.borrow_mut()
            .get_or_insert_with(|| std::rc::Rc::new(load_world()))
            .clone()
    })
}

pub fn reload_thread_world() -> std::rc::Rc<lilv::World> {
    let world = std::rc::Rc::new(load_world());
    THREAD_WORLD.with(|w| *w.borrow_mut() = Some(world.clone()));
    PARTIAL_WORLD.with(|p| p.set(false));
    world
}

pub fn find_in_thread_world(
    uri: &str,
) -> Option<(std::rc::Rc<lilv::World>, lilv::plugin::Plugin)> {
    let find = |world: &lilv::World| {
        let uri_node = world.new_uri(uri);
        world
            .plugins()
            .iter()
            .find(|p| p.uri().as_uri() == uri_node.as_uri())
    };
    let world = thread_world();
    if let Some(p) = find(&world) {
        return Some((world, p));
    }
    let world = reload_thread_world();
    let p = find(&world)?;
    Some((world, p))
}

pub fn library_path(plugin: &lilv::plugin::Plugin) -> Option<std::path::PathBuf> {
    let node = plugin.library_uri()?;
    let path = node.as_uri()?.strip_prefix("file://")?;
    (!path.contains('%')).then(|| path.into())
}
