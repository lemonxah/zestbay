use super::*;

pub(super) type PortWriteFunc = unsafe extern "C" fn(
    controller: *mut c_void,
    port_index: c_uint,
    buffer_size: c_uint,
    protocol: c_uint,
    buffer: *const c_void,
);

pub(super) type PortIndexFunc =
    unsafe extern "C" fn(controller: *mut c_void, port_symbol: *const c_char) -> c_uint;

pub(super) const LV2_UI_IDLE_INTERFACE: &CStr = c"http://lv2plug.in/ns/extensions/ui#idleInterface";

pub(super) const LV2_URID_MAP_URI: &CStr = c"http://lv2plug.in/ns/ext/urid#map";
pub(super) const LV2_DATA_ACCESS_URI: &CStr = c"http://lv2plug.in/ns/ext/data-access";
pub(super) const LV2_INSTANCE_ACCESS_URI: &CStr = c"http://lv2plug.in/ns/ext/instance-access";
pub(super) const LV2_OPTIONS_URI: &CStr = c"http://lv2plug.in/ns/ext/options#options";

#[repr(C)]
pub(super) struct LV2ExtensionDataFeature {
    pub(super) data_access: unsafe extern "C" fn(*const c_char) -> *const c_void,
}

#[repr(C)]
pub(super) struct Lv2UiIdleInterface {
    pub(super) idle: Option<unsafe extern "C" fn(ui_handle: *mut c_void) -> c_int>,
}

#[repr(C)]
pub(super) struct Lv2Option {
    pub(super) context: u32,
    pub(super) subject: u32,
    pub(super) key: u32,
    pub(super) size: u32,
    pub(super) type_: u32,
    pub(super) value: *const c_void,
}

pub(super) const LV2_UI_GTK3: &str = "http://lv2plug.in/ns/extensions/ui#Gtk3UI";
pub(super) const LV2_UI_X11: &str = "http://lv2plug.in/ns/extensions/ui#X11UI";

pub(super) const LV2_UI_EXTERNAL: &str = "http://kxstudio.sf.net/ns/lv2ext/external-ui#Widget";
pub(super) const LV2_UI_EXTERNAL_OLD: &str = "http://lv2plug.in/ns/extensions/ui#external";

pub(super) const LV2_EXTERNAL_UI_HOST_URI: &CStr = c"http://kxstudio.sf.net/ns/lv2ext/external-ui#Host";
pub(super) const LV2_EXTERNAL_UI_DEPRECATED_URI: &CStr = c"http://lv2plug.in/ns/extensions/ui#external";
pub(super) const LV2_UI_PORT_MAP_URI: &CStr = c"http://lv2plug.in/ns/extensions/ui#portMap";
pub(super) const LV2_UI_PARENT_URI: &CStr = c"http://lv2plug.in/ns/extensions/ui#parent";
pub(super) const LV2_UI_RESIZE_URI: &CStr = c"http://lv2plug.in/ns/extensions/ui#resize";
pub(super) const LV2_UI_IDLE_FEATURE_URI: &CStr = c"http://lv2plug.in/ns/extensions/ui#idleInterface";

#[repr(C)]
pub(super) struct Lv2UiDescriptor {
    pub(super) uri: *const c_char,
    pub(super) instantiate: Option<
        unsafe extern "C" fn(
            descriptor: *const Lv2UiDescriptor,
            plugin_uri: *const c_char,
            bundle_path: *const c_char,
            write_function: Option<PortWriteFunc>,
            controller: *mut c_void,
            widget: *mut *mut c_void,
            features: *const *const lv2_raw::core::LV2Feature,
        ) -> *mut c_void,
    >,
    pub(super) cleanup: Option<unsafe extern "C" fn(handle: *mut c_void)>,
    pub(super) port_event: Option<
        unsafe extern "C" fn(
            handle: *mut c_void,
            port_index: c_uint,
            buffer_size: c_uint,
            format: c_uint,
            buffer: *const c_void,
        ),
    >,
    pub(super) extension_data: Option<unsafe extern "C" fn(uri: *const c_char) -> *const c_void>,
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

#[repr(C)]
pub(super) struct Lv2UiPortMap {
    pub(super) handle: *mut c_void,
    pub(super) port_index: Option<PortIndexFunc>,
}
