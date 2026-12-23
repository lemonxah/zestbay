use std::borrow::Cow;
use std::ffi::{CStr, c_char, c_void};

use libspa::sys as spa_sys;
use libspa::utils::dict::DictRef;
use pipewire::core::CoreRc;
use pipewire::permissions::PermissionFlags;
use pipewire::registry::{GlobalObject, RegistryRc};
use pipewire::sys as pw_sys;
use pipewire::types::ObjectType;

type ErrorFn = Box<dyn Fn(u32, i32, i32, &str)>;
type GlobalFn = Box<dyn Fn(&GlobalObject<&DictRef>)>;
type RemoveFn = Box<dyn Fn(u32)>;
type ProfileFn = Box<dyn Fn(&libspa::pod::Pod)>;

pub(super) const PROFILER_TYPE: &str = "PipeWire:Interface:Profiler";

pub(super) struct RegistryFns {
    global: GlobalFn,
    remove: RemoveFn,
}

pub(super) struct Listener<E, D> {
    hook: *mut spa_sys::spa_hook,
    events: *mut E,
    data: *mut D,
}

impl<E, D> Drop for Listener<E, D> {
    fn drop(&mut self) {
        unsafe {
            libspa::utils::hook::remove(*self.hook);
            drop(Box::from_raw(self.hook));
            drop(Box::from_raw(self.events));
            drop(Box::from_raw(self.data));
        }
    }
}

pub(super) unsafe fn text_or_empty<'a>(text: *const c_char) -> Cow<'a, str> {
    if text.is_null() {
        Cow::Borrowed("")
    } else {
        unsafe { CStr::from_ptr(text) }.to_string_lossy()
    }
}

pub(super) fn object_type(name: &str) -> ObjectType {
    match name {
        "PipeWire:Interface:Node" => ObjectType::Node,
        "PipeWire:Interface:Device" => ObjectType::Device,
        "PipeWire:Interface:Port" => ObjectType::Port,
        "PipeWire:Interface:Link" => ObjectType::Link,
        "PipeWire:Interface:Metadata" => ObjectType::Metadata,
        other => ObjectType::Other(other.to_string()),
    }
}

unsafe extern "C" fn core_error(
    data: *mut c_void,
    id: u32,
    seq: i32,
    res: i32,
    message: *const c_char,
) {
    let Some(callback) = (unsafe { (data as *const ErrorFn).as_ref() }) else {
        return;
    };
    let message = unsafe { text_or_empty(message) };
    callback(id, seq, res, &message);
}

unsafe extern "C" fn registry_global(
    data: *mut c_void,
    id: u32,
    permissions: u32,
    type_: *const c_char,
    version: u32,
    props: *const spa_sys::spa_dict,
) {
    let Some(fns) = (unsafe { (data as *const RegistryFns).as_ref() }) else {
        return;
    };
    let type_ = unsafe { text_or_empty(type_) };
    let props = unsafe { (props as *const DictRef).as_ref() };
    (fns.global)(&GlobalObject {
        id,
        permissions: PermissionFlags::from_bits_retain(permissions),
        type_: object_type(&type_),
        version,
        props,
    });
}

unsafe extern "C" fn registry_global_remove(data: *mut c_void, id: u32) {
    if let Some(fns) = unsafe { (data as *const RegistryFns).as_ref() } {
        (fns.remove)(id);
    }
}

unsafe extern "C" fn profiler_profile(data: *mut c_void, pod: *const spa_sys::spa_pod) {
    let Some(callback) = (unsafe { (data as *const ProfileFn).as_ref() }) else {
        return;
    };
    if pod.is_null() {
        return;
    }
    callback(unsafe { libspa::pod::Pod::from_raw(pod) });
}

pub(super) struct Profiler {
    listener: Option<Listener<pw_sys::pw_profiler_events, ProfileFn>>,
    proxy: *mut pw_sys::pw_proxy,
}

impl Drop for Profiler {
    fn drop(&mut self) {
        self.listener = None;
        unsafe { pw_sys::pw_proxy_destroy(self.proxy) };
    }
}

pub(super) fn load_profiler_module(context: &pipewire::context::ContextRc) -> bool {
    let module = unsafe {
        pw_sys::pw_context_load_module(
            context.as_raw_ptr(),
            c"libpipewire-module-profiler".as_ptr(),
            std::ptr::null(),
            std::ptr::null_mut(),
        )
    };
    !module.is_null()
}

pub(super) fn bind_profiler(
    registry: &RegistryRc,
    id: u32,
    callback: impl Fn(&libspa::pod::Pod) + 'static,
) -> Option<Profiler> {
    let proxy: *mut c_void = unsafe {
        libspa::spa_interface_call_method!(
            registry.as_raw_ptr(),
            pw_sys::pw_registry_methods,
            bind,
            id,
            c"PipeWire:Interface:Profiler".as_ptr(),
            pw_sys::PW_VERSION_PROFILER,
            0
        )
    };
    if proxy.is_null() {
        return None;
    }
    let mut events: Box<pw_sys::pw_profiler_events> = Box::new(unsafe { std::mem::zeroed() });
    events.version = pw_sys::PW_VERSION_PROFILER_EVENTS;
    events.profile = Some(profiler_profile);
    let events = Box::into_raw(events);
    let hook = Box::into_raw(Box::new(unsafe { std::mem::zeroed::<spa_sys::spa_hook>() }));
    let callback: ProfileFn = Box::new(callback);
    let data = Box::into_raw(Box::new(callback));
    unsafe {
        libspa::spa_interface_call_method!(
            proxy,
            pw_sys::pw_profiler_methods,
            add_listener,
            hook.cast(),
            events,
            data.cast()
        );
    }
    Some(Profiler {
        listener: Some(Listener { hook, events, data }),
        proxy: proxy.cast(),
    })
}

pub(super) fn on_core_error(
    core: &CoreRc,
    callback: impl Fn(u32, i32, i32, &str) + 'static,
) -> Listener<pw_sys::pw_core_events, ErrorFn> {
    let mut events: Box<pw_sys::pw_core_events> = Box::new(unsafe { std::mem::zeroed() });
    events.version = pw_sys::PW_VERSION_CORE_EVENTS;
    events.error = Some(core_error);
    let events = Box::into_raw(events);
    let hook = Box::into_raw(Box::new(unsafe { std::mem::zeroed::<spa_sys::spa_hook>() }));
    let callback: ErrorFn = Box::new(callback);
    let data = Box::into_raw(Box::new(callback));
    unsafe {
        libspa::spa_interface_call_method!(
            core.as_raw_ptr(),
            pw_sys::pw_core_methods,
            add_listener,
            hook.cast(),
            events,
            data.cast()
        );
    }
    Listener { hook, events, data }
}

pub(super) fn on_registry(
    registry: &RegistryRc,
    global: impl Fn(&GlobalObject<&DictRef>) + 'static,
    remove: impl Fn(u32) + 'static,
) -> Listener<pw_sys::pw_registry_events, RegistryFns> {
    let mut events: Box<pw_sys::pw_registry_events> = Box::new(unsafe { std::mem::zeroed() });
    events.version = pw_sys::PW_VERSION_REGISTRY_EVENTS;
    events.global = Some(registry_global);
    events.global_remove = Some(registry_global_remove);
    let events = Box::into_raw(events);
    let hook = Box::into_raw(Box::new(unsafe { std::mem::zeroed::<spa_sys::spa_hook>() }));
    let data = Box::into_raw(Box::new(RegistryFns {
        global: Box::new(global),
        remove: Box::new(remove),
    }));
    unsafe {
        libspa::spa_interface_call_method!(
            registry.as_raw_ptr(),
            pw_sys::pw_registry_methods,
            add_listener,
            hook.cast(),
            events,
            data.cast()
        );
    }
    Listener { hook, events, data }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[test]
    fn a_missing_string_reads_as_empty() {
        assert_eq!(unsafe { text_or_empty(std::ptr::null()) }, "");
    }

    #[test]
    fn a_string_that_is_not_utf8_is_still_read() {
        let raw = [b'o', b'k', 0xff, 0];
        let text = unsafe { text_or_empty(raw.as_ptr().cast()) };
        assert!(text.starts_with("ok"));
    }

    #[test]
    fn an_error_without_a_message_reaches_the_callback() {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let sink = seen.clone();
        let callback: ErrorFn = Box::new(move |id, seq, res, message| {
            sink.borrow_mut().push((id, seq, res, message.to_string()));
        });
        let data = &callback as *const ErrorFn as *mut c_void;
        unsafe {
            core_error(data, 7, 3, -2, std::ptr::null());
            core_error(data, 0, 4, -32, c"connection error".as_ptr());
            core_error(std::ptr::null_mut(), 0, 0, 0, std::ptr::null());
        }
        assert_eq!(
            *seen.borrow(),
            vec![
                (7, 3, -2, String::new()),
                (0, 4, -32, "connection error".to_string())
            ]
        );
    }

    #[test]
    fn a_global_without_type_or_properties_reaches_the_callback() {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let removed = Rc::new(RefCell::new(Vec::new()));
        let (sink, gone) = (seen.clone(), removed.clone());
        let fns = RegistryFns {
            global: Box::new(move |g| {
                sink.borrow_mut()
                    .push((g.id, g.type_.clone(), g.props.is_some()));
            }),
            remove: Box::new(move |id| gone.borrow_mut().push(id)),
        };
        let data = &fns as *const RegistryFns as *mut c_void;
        unsafe {
            registry_global(data, 5, 0, std::ptr::null(), 3, std::ptr::null());
            registry_global(
                data,
                6,
                0,
                c"PipeWire:Interface:Node".as_ptr(),
                3,
                std::ptr::null(),
            );
            registry_global_remove(data, 6);
        }
        assert_eq!(
            *seen.borrow(),
            vec![
                (5, ObjectType::Other(String::new()), false),
                (6, ObjectType::Node, false)
            ]
        );
        assert_eq!(*removed.borrow(), vec![6]);
    }

    #[test]
    fn the_types_the_graph_uses_keep_their_names() {
        for known in [
            ObjectType::Node,
            ObjectType::Device,
            ObjectType::Port,
            ObjectType::Link,
            ObjectType::Metadata,
        ] {
            assert_eq!(object_type(known.to_str()), known);
        }
        assert_eq!(
            object_type(PROFILER_TYPE),
            ObjectType::Other(PROFILER_TYPE.to_string())
        );
    }
}
