use super::*;

#[repr(C)]
pub struct HostApplication {
    pub(crate) vtbl: *const IHostApplicationVtbl,
    ref_count: AtomicU32,
    pub run_loop: *mut HostRunLoop,
}

unsafe impl Send for HostApplication {}
unsafe impl Sync for HostApplication {}

static HOST_APP_VTBL: IHostApplicationVtbl = IHostApplicationVtbl {
    base: FUnknownVtbl {
        queryInterface: host_app_query_interface,
        addRef: host_app_add_ref,
        release: host_app_release,
    },
    getName: host_app_get_name,
    createInstance: host_app_create_instance,
};

unsafe extern "system" fn host_app_query_interface(
    this: *mut FUnknown,
    iid: *const TUID,
    obj: *mut *mut c_void,
) -> tresult {
    unsafe {
        if iid.is_null() || obj.is_null() {
            return kInvalidArgument;
        }
        let iid_ref = &*iid;

        if *iid_ref == FUnknown_iid || *iid_ref == IHostApplication_iid {
            host_app_add_ref(this);
            *obj = this as *mut c_void;
            return kResultOk;
        }

        if *iid_ref == IRunLoop_iid {
            let app = this as *mut HostApplication;
            if !(*app).run_loop.is_null() {
                host_run_loop_add_ref((*app).run_loop as *mut FUnknown);
                *obj = (*app).run_loop as *mut c_void;
                return kResultOk;
            }
        }

        *obj = std::ptr::null_mut();
        kNoInterface
    }
}

unsafe extern "system" fn host_app_add_ref(this: *mut FUnknown) -> uint32 {
    unsafe {
        let app = this as *mut HostApplication;
        let old = (*app).ref_count.fetch_add(1, Ordering::Relaxed);
        old + 1
    }
}

unsafe extern "system" fn host_app_release(this: *mut FUnknown) -> uint32 {
    unsafe {
        let app = this as *mut HostApplication;
        let old = (*app).ref_count.fetch_sub(1, Ordering::Release);
        if old == 1 {
            std::sync::atomic::fence(Ordering::Acquire);
            drop(Box::from_raw(app));
            return 0;
        }
        old - 1
    }
}

unsafe extern "system" fn host_app_get_name(
    _this: *mut IHostApplication,
    name: *mut String128,
) -> tresult {
    unsafe {
        if name.is_null() {
            return kInvalidArgument;
        }
        let host_name = "ZestBay";
        let buf = &mut *name;
        for (i, ch) in host_name.encode_utf16().enumerate() {
            if i >= 127 {
                break;
            }
            buf[i] = ch;
        }
        buf[host_name.len().min(127)] = 0;
        kResultOk
    }
}

unsafe extern "system" fn host_app_create_instance(
    _this: *mut IHostApplication,
    cid: *mut TUID,
    iid: *mut TUID,
    obj: *mut *mut c_void,
) -> tresult {
    unsafe {
        if obj.is_null() {
            return kInvalidArgument;
        }
        match crate::vst3::message::create_instance(cid, iid) {
            Some(instance) => {
                *obj = instance;
                kResultOk
            }
            None => {
                *obj = std::ptr::null_mut();
                kNotImplemented
            }
        }
    }
}

pub fn new_host_application(run_loop: *mut HostRunLoop) -> *mut HostApplication {
    let app = Box::new(HostApplication {
        vtbl: &HOST_APP_VTBL,
        ref_count: AtomicU32::new(1),
        run_loop,
    });
    Box::into_raw(app)
}

/// # Safety
/// `app` must be null or a host application this side still holds a reference to; it must not be used after this call.
pub unsafe fn release_host_application(app: *mut HostApplication) {
    if !app.is_null() {
        unsafe {
            host_app_release(app as *mut FUnknown);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_app_get_name_returns_zestbay() {
        unsafe {
            let app = new_host_application(std::ptr::null_mut());
            let mut name: String128 = [0u16; 128];

            let r = host_app_get_name(app as *mut IHostApplication, &mut name);
            assert_eq!(r, kResultOk);

            let len = name.iter().position(|&c| c == 0).unwrap_or(128);
            let s = String::from_utf16(&name[..len]).unwrap();
            assert_eq!(s, "ZestBay");

            release_host_application(app);
        }
    }

    #[test]
    fn host_app_create_instance_returns_not_implemented() {
        unsafe {
            let app = new_host_application(std::ptr::null_mut());
            let mut obj: *mut c_void = std::ptr::null_mut();
            let r = host_app_create_instance(
                app as *mut IHostApplication,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &mut obj,
            );
            assert_eq!(r, kNotImplemented);
            release_host_application(app);
        }
    }

    #[test]
    fn host_application_ref_counting() {
        unsafe {
            let app = new_host_application(std::ptr::null_mut());
            let count = host_app_add_ref(app as *mut FUnknown);
            assert_eq!(count, 2);

            let count = host_app_add_ref(app as *mut FUnknown);
            assert_eq!(count, 3);

            let count = host_app_release(app as *mut FUnknown);
            assert_eq!(count, 2);

            let count = host_app_release(app as *mut FUnknown);
            assert_eq!(count, 1);

            let count = host_app_release(app as *mut FUnknown);
            assert_eq!(count, 0);
        }
    }
}
