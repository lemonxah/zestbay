use super::*;

#[link(name = "suil-0")]
unsafe extern "C" {
    pub(super) fn suil_host_new(
        write_func: Option<SuilPortWriteFunc>,
        index_func: Option<SuilPortIndexFunc>,
        subscribe_func: Option<SuilPortSubscribeFunc>,
        unsubscribe_func: Option<SuilPortUnsubscribeFunc>,
    ) -> *mut c_void;

    pub(super) fn suil_host_free(host: *mut c_void);

    pub(super) fn suil_instance_new(
        host: *mut c_void,
        controller: *mut c_void,
        container_type_uri: *const c_char,
        plugin_uri: *const c_char,
        ui_uri: *const c_char,
        ui_type_uri: *const c_char,
        ui_bundle_path: *const c_char,
        ui_binary_path: *const c_char,
        features: *const *const lv2_raw::core::LV2Feature,
    ) -> *mut c_void;

    pub(super) fn suil_instance_free(instance: *mut c_void);

    pub(super) fn suil_instance_get_widget(instance: *mut c_void) -> *mut c_void;

    pub(super) fn suil_instance_get_handle(instance: *mut c_void) -> *mut c_void;

    pub(super) fn suil_instance_port_event(
        instance: *mut c_void,
        port_index: c_uint,
        buffer_size: c_uint,
        format: c_uint,
        buffer: *const c_void,
    );

    pub(super) fn suil_instance_extension_data(instance: *mut c_void, uri: *const c_char) -> *const c_void;
}

pub(super) type SuilPortWriteFunc = unsafe extern "C" fn(
    controller: *mut c_void,
    port_index: c_uint,
    buffer_size: c_uint,
    protocol: c_uint,
    buffer: *const c_void,
);

pub(super) type SuilPortIndexFunc =
    unsafe extern "C" fn(controller: *mut c_void, port_symbol: *const c_char) -> c_uint;

pub(super) type SuilPortSubscribeFunc = unsafe extern "C" fn(
    controller: *mut c_void,
    port_index: c_uint,
    protocol: c_uint,
    features: *const *const lv2_raw::core::LV2Feature,
) -> c_uint;

pub(super) type SuilPortUnsubscribeFunc = unsafe extern "C" fn(
    controller: *mut c_void,
    port_index: c_uint,
    protocol: c_uint,
    features: *const *const lv2_raw::core::LV2Feature,
) -> c_uint;

#[link(name = "gtk-3")]
unsafe extern "C" {
    pub(super) fn gtk_init(argc: *mut c_int, argv: *mut *mut *mut c_char);
    pub(super) fn gtk_main();
    pub(super) fn gtk_main_quit();
    pub(super) fn gtk_window_new(window_type: c_int) -> *mut c_void;
    pub(super) fn gtk_window_set_title(window: *mut c_void, title: *const c_char);
    pub(super) fn gtk_window_set_default_size(window: *mut c_void, width: c_int, height: c_int);
    pub(super) fn gtk_container_add(container: *mut c_void, widget: *mut c_void);
    pub(super) fn gtk_widget_show_all(widget: *mut c_void);
    pub(super) fn gtk_widget_destroy(widget: *mut c_void);
    pub(super) fn gtk_window_present(window: *mut c_void);
}

#[link(name = "gobject-2.0")]
unsafe extern "C" {
    pub(super) fn g_signal_connect_data(
        instance: *mut c_void,
        detailed_signal: *const c_char,
        c_handler: Option<unsafe extern "C" fn()>,
        data: *mut c_void,
        destroy_data: Option<unsafe extern "C" fn(*mut c_void, *mut c_void)>,
        connect_flags: c_uint,
    ) -> c_ulong;
}

#[link(name = "glib-2.0")]
unsafe extern "C" {
    pub(super) fn g_timeout_add(
        interval: c_uint,
        function: Option<unsafe extern "C" fn(*mut c_void) -> c_int>,
        data: *mut c_void,
    ) -> c_uint;

    pub(super) fn g_idle_add(
        function: Option<unsafe extern "C" fn(*mut c_void) -> c_int>,
        data: *mut c_void,
    ) -> c_uint;

    pub(super) fn g_source_remove(tag: c_uint) -> c_int;
}

pub(super) const GTK_WINDOW_TOPLEVEL: c_int = 0;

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

pub(super) const LV2_UI_GTK2: &str = "http://lv2plug.in/ns/extensions/ui#GtkUI";
pub(super) const LV2_UI_GTK3: &str = "http://lv2plug.in/ns/extensions/ui#Gtk3UI";
pub(super) const LV2_UI_GTK4: &str = "http://lv2plug.in/ns/extensions/ui#Gtk4UI";
pub(super) const LV2_UI_X11: &str = "http://lv2plug.in/ns/extensions/ui#X11UI";
pub(super) const LV2_UI_QT5: &str = "http://lv2plug.in/ns/extensions/ui#Qt5UI";

pub(super) const LV2_UI_EXTERNAL: &str = "http://kxstudio.sf.net/ns/lv2ext/external-ui#Widget";
pub(super) const LV2_UI_EXTERNAL_OLD: &str = "http://lv2plug.in/ns/extensions/ui#external";

pub(super) const LV2_EXTERNAL_UI_HOST_URI: &CStr = c"http://kxstudio.sf.net/ns/lv2ext/external-ui#Host";
pub(super) const LV2_EXTERNAL_UI_DEPRECATED_URI: &CStr = c"http://lv2plug.in/ns/extensions/ui#external";
pub(super) const LV2_UI_PORT_MAP_URI: &CStr = c"http://lv2plug.in/ns/extensions/ui#portMap";
pub(super) const LV2_UI_IDLE_FEATURE_URI: &CStr = c"http://lv2plug.in/ns/extensions/ui#idleInterface";

pub(super) const HOST_TYPE_URI: &str = "http://lv2plug.in/ns/extensions/ui#Gtk3UI";

#[repr(C)]
pub(super) struct Lv2UiDescriptor {
    pub(super) uri: *const c_char,
    pub(super) instantiate: Option<
        unsafe extern "C" fn(
            descriptor: *const Lv2UiDescriptor,
            plugin_uri: *const c_char,
            bundle_path: *const c_char,
            write_function: Option<SuilPortWriteFunc>,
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
    pub(super) port_index: Option<SuilPortIndexFunc>,
}
