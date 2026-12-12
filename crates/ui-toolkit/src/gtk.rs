use std::ffi::CStr;
use std::os::raw::{c_char, c_int, c_uint, c_ulong, c_void};
use std::ptr;
use std::sync::OnceLock;

const GTK_WINDOW_TOPLEVEL: c_int = 0;
const MAX_EVENTS_PER_PUMP: usize = 256;
const LIBRARY_NAMES: [&CStr; 2] = [c"libgtk-3.so.0", c"libgtk-3.so"];

pub type DestroyHandler = unsafe extern "C" fn(widget: *mut c_void, data: *mut c_void);
pub type DataDestructor = unsafe extern "C" fn(data: *mut c_void, closure: *mut c_void);

pub struct Gtk3 {
    window_new: unsafe extern "C" fn(c_int) -> *mut c_void,
    window_set_title: unsafe extern "C" fn(*mut c_void, *const c_char),
    window_set_default_size: unsafe extern "C" fn(*mut c_void, c_int, c_int),
    window_present: unsafe extern "C" fn(*mut c_void),
    container_add: unsafe extern "C" fn(*mut c_void, *mut c_void),
    widget_show_all: unsafe extern "C" fn(*mut c_void),
    widget_destroy: unsafe extern "C" fn(*mut c_void),
    events_pending: unsafe extern "C" fn() -> c_int,
    main_iteration_do: unsafe extern "C" fn(c_int) -> c_int,
    signal_connect_data: unsafe extern "C" fn(
        *mut c_void,
        *const c_char,
        Option<unsafe extern "C" fn()>,
        *mut c_void,
        Option<DataDestructor>,
        c_uint,
    ) -> c_ulong,
}

unsafe impl Send for Gtk3 {}
unsafe impl Sync for Gtk3 {}

static GTK3: OnceLock<Result<Gtk3, String>> = OnceLock::new();

fn dl_error() -> String {
    let err = unsafe { libc::dlerror() };
    if err.is_null() {
        "unknown error".into()
    } else {
        unsafe { CStr::from_ptr(err) }.to_string_lossy().into_owned()
    }
}

unsafe fn symbol<T: Copy>(lib: *mut c_void, name: &CStr) -> Result<T, String> {
    let sym = unsafe { libc::dlsym(lib, name.as_ptr()) };
    if sym.is_null() {
        return Err(format!("GTK3 has no {}", name.to_string_lossy()));
    }
    Ok(unsafe { std::mem::transmute_copy::<*mut c_void, T>(&sym) })
}

fn open_library() -> Result<*mut c_void, String> {
    let mut last_error = String::new();
    for name in LIBRARY_NAMES {
        let lib = unsafe { libc::dlopen(name.as_ptr(), libc::RTLD_NOW | libc::RTLD_GLOBAL) };
        if !lib.is_null() {
            return Ok(lib);
        }
        last_error = dl_error();
    }
    Err(format!("GTK3 is not installed ({last_error})"))
}

fn load() -> Result<Gtk3, String> {
    let lib = open_library()?;
    unsafe {
        let init_check: unsafe extern "C" fn(*mut c_int, *mut *mut *mut c_char) -> c_int =
            symbol(lib, c"gtk_init_check")?;
        let gtk = Gtk3 {
            window_new: symbol(lib, c"gtk_window_new")?,
            window_set_title: symbol(lib, c"gtk_window_set_title")?,
            window_set_default_size: symbol(lib, c"gtk_window_set_default_size")?,
            window_present: symbol(lib, c"gtk_window_present")?,
            container_add: symbol(lib, c"gtk_container_add")?,
            widget_show_all: symbol(lib, c"gtk_widget_show_all")?,
            widget_destroy: symbol(lib, c"gtk_widget_destroy")?,
            events_pending: symbol(lib, c"gtk_events_pending")?,
            main_iteration_do: symbol(lib, c"gtk_main_iteration_do")?,
            signal_connect_data: symbol(lib, c"g_signal_connect_data")?,
        };
        if init_check(ptr::null_mut(), ptr::null_mut()) == 0 {
            return Err("GTK3 cannot connect to the display".into());
        }
        Ok(gtk)
    }
}

pub fn gtk3() -> Result<&'static Gtk3, String> {
    GTK3.get_or_init(load).as_ref().map_err(Clone::clone)
}

pub fn loaded_gtk3() -> Option<&'static Gtk3> {
    GTK3.get().and_then(|gtk| gtk.as_ref().ok())
}

impl Gtk3 {
    /// # Safety
    /// Call only on the thread that loaded GTK3.
    pub unsafe fn new_window(&self, title: &CStr) -> *mut c_void {
        unsafe {
            let window = (self.window_new)(GTK_WINDOW_TOPLEVEL);
            if !window.is_null() {
                (self.window_set_title)(window, title.as_ptr());
                (self.window_set_default_size)(window, -1, -1);
            }
            window
        }
    }

    /// # Safety
    /// Call only on the thread that loaded GTK3, with `container` a live GtkContainer and `widget` a live GtkWidget.
    pub unsafe fn add(&self, container: *mut c_void, widget: *mut c_void) {
        unsafe { (self.container_add)(container, widget) }
    }

    /// # Safety
    /// Call only on the thread that loaded GTK3, with `widget` a live GtkWidget.
    pub unsafe fn show_all(&self, widget: *mut c_void) {
        unsafe { (self.widget_show_all)(widget) }
    }

    /// # Safety
    /// Call only on the thread that loaded GTK3, with `window` a live GtkWindow.
    pub unsafe fn present(&self, window: *mut c_void) {
        unsafe { (self.window_present)(window) }
    }

    /// # Safety
    /// Call only on the thread that loaded GTK3, with `widget` a live GtkWidget that is not used afterwards.
    pub unsafe fn destroy(&self, widget: *mut c_void) {
        unsafe { (self.widget_destroy)(widget) }
    }

    /// # Safety
    /// Call only on the thread that loaded GTK3, with `widget` a live GtkWidget; `data` must stay valid until the widget is destroyed or `destructor` frees it.
    pub unsafe fn on_destroy(
        &self,
        widget: *mut c_void,
        handler: DestroyHandler,
        data: *mut c_void,
        destructor: Option<DataDestructor>,
    ) {
        unsafe {
            let handler = std::mem::transmute::<DestroyHandler, unsafe extern "C" fn()>(handler);
            (self.signal_connect_data)(widget, c"destroy".as_ptr(), Some(handler), data, destructor, 0);
        }
    }

    pub fn pump(&self) {
        for _ in 0..MAX_EVENTS_PER_PUMP {
            unsafe {
                if (self.events_pending)() == 0 {
                    break;
                }
                (self.main_iteration_do)(0);
            }
        }
    }
}
