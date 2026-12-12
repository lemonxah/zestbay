use std::cell::Cell;
use std::ffi::CString;
use std::os::raw::{c_int, c_uint, c_ulong, c_void};
use std::ptr;

use crate::xlib::*;

#[repr(C)]
pub struct Lv2UiResize {
    pub handle: *mut c_void,
    pub ui_resize: unsafe extern "C" fn(handle: *mut c_void, width: c_int, height: c_int) -> c_int,
}

pub struct EmbedWindow {
    display: *mut c_void,
    host_window: c_ulong,
    child_window: Cell<c_ulong>,
    wm_delete: c_ulong,
}

unsafe extern "C" fn resize_callback(handle: *mut c_void, width: c_int, height: c_int) -> c_int {
    if !handle.is_null() && width > 0 && height > 0 {
        let window = unsafe { &*(handle as *const EmbedWindow) };
        window.resize(width as c_uint, height as c_uint);
    }
    0
}

impl EmbedWindow {
    pub fn new(title: &str) -> Result<Box<Self>, String> {
        unsafe {
            let display = XOpenDisplay(ptr::null());
            if display.is_null() {
                return Err("Cannot connect to the X11 display".into());
            }

            let screen = XDefaultScreen(display);
            let depth = XDefaultDepth(display, screen);
            let visual = XDefaultVisual(display, screen);
            let root = XDefaultRootWindow(display);

            let mut attr: XSetWindowAttributes = std::mem::zeroed();
            attr.border_pixel = 0;
            attr.event_mask = KEY_PRESS_MASK
                | KEY_RELEASE_MASK
                | FOCUS_CHANGE_MASK
                | STRUCTURE_NOTIFY_MASK
                | SUBSTRUCTURE_NOTIFY_MASK;

            let host_window = XCreateWindow(
                display,
                root,
                0,
                0,
                300,
                300,
                0,
                depth,
                INPUT_OUTPUT,
                visual,
                CW_BORDER_PIXEL | CW_EVENT_MASK,
                &mut attr,
            );
            if host_window == 0 {
                XCloseDisplay(display);
                return Err("Cannot create the plugin window".into());
            }

            let c_title = CString::new(title).unwrap_or_else(|_| c"ZestBay Plugin".to_owned());
            XStoreName(display, host_window, c_title.as_ptr());

            let wm_delete = XInternAtom(display, c"WM_DELETE_WINDOW".as_ptr(), 0);
            let mut protocols = [wm_delete];
            XSetWMProtocols(display, host_window, protocols.as_mut_ptr(), 1);

            let wt = XInternAtom(display, c"_NET_WM_WINDOW_TYPE".as_ptr(), 0);
            let wt_dialog = XInternAtom(display, c"_NET_WM_WINDOW_TYPE_DIALOG".as_ptr(), 0);
            let wt_normal = XInternAtom(display, c"_NET_WM_WINDOW_TYPE_NORMAL".as_ptr(), 0);
            let wt_values = [wt_dialog, wt_normal];
            XChangeProperty(
                display,
                host_window,
                wt,
                XA_ATOM,
                32,
                PROP_MODE_REPLACE,
                wt_values.as_ptr() as *const u8,
                2,
            );

            let pid = libc::getpid() as c_ulong;
            let nwp = XInternAtom(display, c"_NET_WM_PID".as_ptr(), 0);
            XChangeProperty(
                display,
                host_window,
                nwp,
                XA_CARDINAL,
                32,
                PROP_MODE_REPLACE,
                &pid as *const c_ulong as *const u8,
                1,
            );

            Ok(Box::new(Self {
                display,
                host_window,
                child_window: Cell::new(0),
                wm_delete,
            }))
        }
    }

    pub fn parent(&self) -> *mut c_void {
        self.host_window as *mut c_void
    }

    pub fn resize_feature(&self) -> Lv2UiResize {
        Lv2UiResize {
            handle: self as *const Self as *mut c_void,
            ui_resize: resize_callback,
        }
    }

    fn first_child(&self) -> c_ulong {
        unsafe {
            let mut root: c_ulong = 0;
            let mut parent: c_ulong = 0;
            let mut children: *mut c_ulong = ptr::null_mut();
            let mut count: c_uint = 0;
            let found = XQueryTree(
                self.display,
                self.host_window,
                &mut root,
                &mut parent,
                &mut children,
                &mut count,
            ) != 0;
            let child = if found && count > 0 && !children.is_null() {
                *children
            } else {
                0
            };
            if !children.is_null() {
                XFree(children as *mut c_void);
            }
            child
        }
    }

    pub fn show(&self) {
        unsafe {
            let child = self.first_child();
            if child != 0 {
                self.child_window.set(child);
                let mut wa: XWindowAttributes = std::mem::zeroed();
                if XGetWindowAttributes(self.display, child, &mut wa) != 0 && wa.width > 0 && wa.height > 0 {
                    XResizeWindow(self.display, self.host_window, wa.width as c_uint, wa.height as c_uint);
                }
            }
            XMapRaised(self.display, self.host_window);
            XSync(self.display, 0);
        }
    }

    pub fn raise(&self) {
        unsafe {
            XMapRaised(self.display, self.host_window);
            XFlush(self.display);
        }
    }

    pub fn resize(&self, width: c_uint, height: c_uint) {
        unsafe {
            XResizeWindow(self.display, self.host_window, width, height);
            let child = self.child_window.get();
            if child != 0 {
                XResizeWindow(self.display, child, width, height);
            }
            XFlush(self.display);
        }
    }

    pub fn pump(&self) -> bool {
        let mut close_requested = false;
        unsafe {
            while XPending(self.display) > 0 {
                let mut event: XEvent = std::mem::zeroed();
                XNextEvent(self.display, &mut event);

                match event.type_() {
                    CONFIGURE_NOTIFY => {
                        let cfg = &*(&event as *const XEvent as *const XConfigureEvent);
                        if cfg.window != self.host_window && cfg.width > 0 && cfg.height > 0 {
                            if self.child_window.get() == 0 {
                                self.child_window.set(cfg.window);
                            }
                            XResizeWindow(self.display, self.host_window, cfg.width as c_uint, cfg.height as c_uint);
                        }
                    }
                    CLIENT_MESSAGE => {
                        let cm = &*(&event as *const XEvent as *const XClientMessageEvent);
                        if cm.data_l[0] == self.wm_delete {
                            close_requested = true;
                            XUnmapWindow(self.display, self.host_window);
                        }
                    }
                    FOCUS_IN => {
                        if self.child_window.get() == 0 {
                            self.child_window.set(self.first_child());
                        }
                        let child = self.child_window.get();
                        if child != 0 {
                            let mut wa: XWindowAttributes = std::mem::zeroed();
                            if XGetWindowAttributes(self.display, child, &mut wa) != 0 && wa.map_state == IS_VIEWABLE {
                                XSetInputFocus(self.display, child, 1, 0);
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        close_requested
    }
}

impl Drop for EmbedWindow {
    fn drop(&mut self) {
        unsafe {
            XDestroyWindow(self.display, self.host_window);
            XCloseDisplay(self.display);
        }
    }
}
