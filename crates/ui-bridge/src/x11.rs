use super::*;

#[link(name = "X11")]
unsafe extern "C" {
    pub(super) fn XOpenDisplay(name: *const c_char) -> *mut c_void;
    pub(super) fn XCloseDisplay(display: *mut c_void) -> c_int;
    pub(super) fn XCreateWindow(
        display: *mut c_void, parent: c_ulong,
        x: c_int, y: c_int, width: c_uint, height: c_uint,
        border_width: c_uint, depth: c_int, class: c_uint,
        visual: *mut c_void, valuemask: c_ulong,
        attributes: *mut XSetWindowAttributes,
    ) -> c_ulong;
    pub(super) fn XDestroyWindow(display: *mut c_void, window: c_ulong) -> c_int;
    pub(super) fn XMapRaised(display: *mut c_void, window: c_ulong) -> c_int;
    pub(super) fn XUnmapWindow(display: *mut c_void, window: c_ulong) -> c_int;
    pub(super) fn XResizeWindow(display: *mut c_void, window: c_ulong, w: c_uint, h: c_uint) -> c_int;
    pub(super) fn XSync(display: *mut c_void, discard: c_int) -> c_int;
    pub(super) fn XFlush(display: *mut c_void) -> c_int;
    pub(super) fn XPending(display: *mut c_void) -> c_int;
    pub(super) fn XNextEvent(display: *mut c_void, event: *mut XEvent) -> c_int;
    pub(super) fn XSetInputFocus(display: *mut c_void, window: c_ulong, revert: c_int, time: c_ulong) -> c_int;
    pub(super) fn XQueryTree(
        display: *mut c_void, window: c_ulong,
        root: *mut c_ulong, parent: *mut c_ulong,
        children: *mut *mut c_ulong, nchildren: *mut c_uint,
    ) -> c_int;
    pub(super) fn XFree(data: *mut c_void) -> c_int;
    pub(super) fn XGetWindowAttributes(display: *mut c_void, window: c_ulong, attrs: *mut XWindowAttributes) -> c_int;
    pub(super) fn XInternAtom(display: *mut c_void, name: *const c_char, only_if_exists: c_int) -> c_ulong;
    pub(super) fn XSetWMProtocols(display: *mut c_void, window: c_ulong, protocols: *mut c_ulong, count: c_int) -> c_int;
    pub(super) fn XChangeProperty(
        display: *mut c_void, window: c_ulong, property: c_ulong,
        type_: c_ulong, format: c_int, mode: c_int,
        data: *const u8, nelements: c_int,
    ) -> c_int;
    pub(super) fn XStoreName(display: *mut c_void, window: c_ulong, name: *const c_char) -> c_int;
    pub(super) fn XDefaultScreen(display: *mut c_void) -> c_int;
    pub(super) fn XDefaultDepth(display: *mut c_void, screen: c_int) -> c_int;
    pub(super) fn XDefaultVisual(display: *mut c_void, screen: c_int) -> *mut c_void;
    pub(super) fn XDefaultRootWindow(display: *mut c_void) -> c_ulong;
}

pub(super) const INPUT_OUTPUT: c_uint = 1;
pub(super) const CW_BORDER_PIXEL: c_ulong = 1 << 3;
pub(super) const CW_EVENT_MASK: c_ulong = 1 << 11;
pub(super) const KEY_PRESS_MASK: c_ulong = 1 << 0;
pub(super) const KEY_RELEASE_MASK: c_ulong = 1 << 1;
pub(super) const STRUCTURE_NOTIFY_MASK: c_ulong = 1 << 17;
pub(super) const SUBSTRUCTURE_NOTIFY_MASK: c_ulong = 1 << 19;
pub(super) const FOCUS_CHANGE_MASK: c_ulong = 1 << 21;
pub(super) const CONFIGURE_NOTIFY: c_int = 22;
pub(super) const CLIENT_MESSAGE: c_int = 33;
pub(super) const FOCUS_IN: c_int = 9;
pub(super) const PROP_MODE_REPLACE: c_int = 0;
pub(super) const XA_ATOM: c_ulong = 4;
pub(super) const XA_CARDINAL: c_ulong = 6;
pub(super) const IS_VIEWABLE: c_int = 2;

#[repr(C)]
pub(super) struct XSetWindowAttributes {
    background_pixmap: c_ulong, background_pixel: c_ulong,
    border_pixmap: c_ulong, pub(super) border_pixel: c_ulong,
    bit_gravity: c_int, win_gravity: c_int,
    backing_store: c_int, backing_planes: c_ulong, backing_pixel: c_ulong,
    save_under: c_int, pub(super) event_mask: c_ulong, do_not_propagate_mask: c_ulong,
    override_redirect: c_int, colormap: c_ulong, cursor: c_ulong,
}

#[repr(C)]
pub(super) struct XEvent { pad: [c_long; 24] }

impl XEvent {
    pub(super) fn type_(&self) -> c_int {
        unsafe { *(self as *const XEvent as *const c_int) }
    }
}

#[repr(C)]
pub(super) struct XConfigureEvent {
    type_: c_int, serial: c_ulong, send_event: c_int, display: *mut c_void,
    event: c_ulong, pub(super) window: c_ulong,
    x: c_int, y: c_int, pub(super) width: c_int, pub(super) height: c_int,
    border_width: c_int, above: c_ulong, override_redirect: c_int,
}

#[repr(C)]
pub(super) struct XClientMessageEvent {
    type_: c_int, serial: c_ulong, send_event: c_int, display: *mut c_void,
    window: c_ulong, message_type: c_ulong, format: c_int,
    pub(super) data_l: [c_ulong; 5],
}

#[repr(C)]
pub(super) struct XWindowAttributes {
    x: c_int, y: c_int, pub(super) width: c_int, pub(super) height: c_int,
    border_width: c_int, depth: c_int, visual: *mut c_void,
    root: c_ulong, class: c_int, bit_gravity: c_int, win_gravity: c_int,
    backing_store: c_int, backing_planes: c_ulong, backing_pixel: c_ulong,
    save_under: c_int, colormap: c_ulong, map_installed: c_int,
    pub(super) map_state: c_int, all_event_masks: c_ulong, your_event_mask: c_ulong,
    do_not_propagate_mask: c_ulong, override_redirect: c_int, screen: *mut c_void,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xevent_is_xlib_sized() {
        assert_eq!(std::mem::size_of::<XEvent>(), 24 * std::mem::size_of::<c_long>());
    }
}
