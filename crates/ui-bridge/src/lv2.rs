use super::*;

pub(super) const LV2_UI_PARENT_URI: &CStr = c"http://lv2plug.in/ns/extensions/ui#parent";
pub(super) const LV2_UI_RESIZE_URI: &CStr = c"http://lv2plug.in/ns/extensions/ui#resize";
pub(super) const LV2_UI_IDLE_INTERFACE: &CStr = c"http://lv2plug.in/ns/extensions/ui#idleInterface";
pub(super) const LV2_URID_MAP_URI: &CStr = c"http://lv2plug.in/ns/ext/urid#map";
pub(super) const LV2_OPTIONS_URI: &CStr = c"http://lv2plug.in/ns/ext/options#options";

pub(super) const LV2_UI_EXTERNAL: &str = "http://kxstudio.sf.net/ns/lv2ext/external-ui#Widget";
pub(super) const LV2_UI_EXTERNAL_OLD: &str = "http://lv2plug.in/ns/extensions/ui#external";
pub(super) const LV2_EXTERNAL_UI_HOST_URI: &CStr = c"http://kxstudio.sf.net/ns/lv2ext/external-ui#Host";
pub(super) const LV2_EXTERNAL_UI_DEPRECATED_URI: &CStr = c"http://lv2plug.in/ns/extensions/ui#external";

#[repr(C)]
pub(super) struct LV2Feature {
    pub(super) uri: *const c_char,
    pub(super) data: *mut c_void,
}

pub(super) type InstantiateUi = unsafe extern "C" fn(
    descriptor: *const LV2UI_Descriptor,
    plugin_uri: *const c_char,
    bundle_path: *const c_char,
    write_function: unsafe extern "C" fn(*mut c_void, c_uint, c_uint, c_uint, *const c_void),
    controller: *mut c_void,
    widget: *mut *mut c_void,
    features: *const *const LV2Feature,
) -> *mut c_void;

#[repr(C)]
pub(super) struct LV2UI_Descriptor {
    pub(super) uri: *const c_char,
    pub(super) instantiate: Option<InstantiateUi>,
    pub(super) cleanup: Option<unsafe extern "C" fn(handle: *mut c_void)>,
    pub(super) port_event: Option<unsafe extern "C" fn(*mut c_void, c_uint, c_uint, c_uint, *const c_void)>,
    pub(super) extension_data: Option<unsafe extern "C" fn(*const c_char) -> *const c_void>,
}

#[repr(C)]
pub(super) struct LV2UridMap {
    pub(super) handle: *mut c_void,
    pub(super) map: unsafe extern "C" fn(handle: *mut c_void, uri: *const c_char) -> u32,
}

#[repr(C)]
pub(super) struct LV2UIResize {
    pub(super) handle: *mut c_void,
    pub(super) ui_resize: unsafe extern "C" fn(handle: *mut c_void, width: c_int, height: c_int) -> c_int,
}

#[repr(C)]
pub(super) struct LV2UiIdleInterface {
    pub(super) idle: Option<unsafe extern "C" fn(handle: *mut c_void) -> c_int>,
}

#[repr(C)]
pub(super) struct LV2Option {
    pub(super) context: u32, pub(super) subject: u32, pub(super) key: u32,
    pub(super) size: u32, pub(super) type_: u32, pub(super) value: *const c_void,
}

#[repr(C)]
pub(super) struct ExternalUiWidget {
    pub(super) run: Option<unsafe extern "C" fn(*mut ExternalUiWidget)>,
    pub(super) show: Option<unsafe extern "C" fn(*mut ExternalUiWidget)>,
    pub(super) hide: Option<unsafe extern "C" fn(*mut ExternalUiWidget)>,
}

#[repr(C)]
pub(super) struct ExternalUiHost {
    pub(super) ui_closed: Option<unsafe extern "C" fn(controller: *mut c_void)>,
    pub(super) plugin_human_id: *const c_char,
}
