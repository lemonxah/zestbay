use super::*;

struct TimerEntry {
    handler: *mut ITimerHandler,
    interval_ms: u64,
    last_fired: std::time::Instant,
}

struct FdEntry {
    handler: *mut IEventHandler,
    fd: std::os::raw::c_int,
}

#[repr(C)]
pub struct HostRunLoop {
    vtbl: *const IRunLoopVtbl,
    ref_count: AtomicU32,
    timers: Mutex<Vec<TimerEntry>>,
    fd_handlers: Mutex<Vec<FdEntry>>,
}

unsafe impl Send for HostRunLoop {}
unsafe impl Sync for HostRunLoop {}

static HOST_RUN_LOOP_VTBL: IRunLoopVtbl = IRunLoopVtbl {
    base: FUnknownVtbl {
        queryInterface: host_run_loop_query_interface,
        addRef: host_run_loop_add_ref,
        release: host_run_loop_release,
    },
    registerEventHandler: host_run_loop_register_event_handler,
    unregisterEventHandler: host_run_loop_unregister_event_handler,
    registerTimer: host_run_loop_register_timer,
    unregisterTimer: host_run_loop_unregister_timer,
};

unsafe extern "system" fn host_run_loop_query_interface(
    this: *mut FUnknown,
    iid: *const TUID,
    obj: *mut *mut c_void,
) -> tresult {
    unsafe {
        if iid.is_null() || obj.is_null() {
            return kInvalidArgument;
        }
        let iid_ref = &*iid;
        if *iid_ref == FUnknown_iid || *iid_ref == IRunLoop_iid {
            host_run_loop_add_ref(this);
            *obj = this as *mut c_void;
            return kResultOk;
        }
        *obj = std::ptr::null_mut();
        kNoInterface
    }
}

/// # Safety
/// `this` must point to a live `HostRunLoop`.
pub unsafe extern "system" fn host_run_loop_add_ref(this: *mut FUnknown) -> uint32 {
    unsafe {
        let rl = this as *mut HostRunLoop;
        let old = (*rl).ref_count.fetch_add(1, Ordering::Relaxed);
        old + 1
    }
}

/// # Safety
/// `this` must point to a live `HostRunLoop` the caller holds a reference to; it must not be used after its last reference is released.
pub unsafe extern "system" fn host_run_loop_release(this: *mut FUnknown) -> uint32 {
    unsafe {
        let rl = this as *mut HostRunLoop;
        let old = (*rl).ref_count.fetch_sub(1, Ordering::Release);
        if old == 1 {
            std::sync::atomic::fence(Ordering::Acquire);
            drop(Box::from_raw(rl));
            return 0;
        }
        old - 1
    }
}

unsafe extern "system" fn host_run_loop_register_event_handler(
    this: *mut IRunLoop,
    handler: *mut IEventHandler,
    fd: FileDescriptor,
) -> tresult {
    unsafe {
        if handler.is_null() {
            return kInvalidArgument;
        }
        let rl = this as *mut HostRunLoop;
        log::debug!("VST3 IRunLoop: registerEventHandler fd={}", fd);
        if let Ok(mut fds) = (*rl).fd_handlers.lock() {
            fds.push(FdEntry { handler, fd });
        }
        kResultOk
    }
}

unsafe extern "system" fn host_run_loop_unregister_event_handler(
    this: *mut IRunLoop,
    handler: *mut IEventHandler,
) -> tresult {
    unsafe {
        let rl = this as *mut HostRunLoop;
        log::debug!("VST3 IRunLoop: unregisterEventHandler");
        if let Ok(mut fds) = (*rl).fd_handlers.lock() {
            fds.retain(|e| e.handler != handler);
        }
        kResultOk
    }
}

unsafe extern "system" fn host_run_loop_register_timer(
    this: *mut IRunLoop,
    handler: *mut ITimerHandler,
    milliseconds: TimerInterval,
) -> tresult {
    unsafe {
        if handler.is_null() {
            return kInvalidArgument;
        }
        let rl = this as *mut HostRunLoop;
        log::debug!("VST3 IRunLoop: registerTimer interval={}ms", milliseconds);
        if let Ok(mut timers) = (*rl).timers.lock() {
            timers.push(TimerEntry {
                handler,
                interval_ms: milliseconds,
                last_fired: std::time::Instant::now(),
            });
        }
        kResultOk
    }
}

unsafe extern "system" fn host_run_loop_unregister_timer(
    this: *mut IRunLoop,
    handler: *mut ITimerHandler,
) -> tresult {
    unsafe {
        let rl = this as *mut HostRunLoop;
        log::debug!("VST3 IRunLoop: unregisterTimer");
        if let Ok(mut timers) = (*rl).timers.lock() {
            timers.retain(|e| e.handler != handler);
        }
        kResultOk
    }
}

pub fn new_host_run_loop() -> *mut HostRunLoop {
    let rl = Box::new(HostRunLoop {
        vtbl: &HOST_RUN_LOOP_VTBL,
        ref_count: AtomicU32::new(1),
        timers: Mutex::new(Vec::new()),
        fd_handlers: Mutex::new(Vec::new()),
    });
    Box::into_raw(rl)
}

/// # Safety
/// `run_loop` must be null or a live host run loop, and this must be called from the GUI thread that owns it.
pub unsafe fn run_loop_tick(run_loop: *mut HostRunLoop) {
    unsafe {
        if run_loop.is_null() {
            return;
        }
        let rl = &*run_loop;

        fire_due_timers(rl);
        dispatch_ready_fds(rl);
    }
}

unsafe fn fire_due_timers(rl: &HostRunLoop) {
    unsafe {
        let now = std::time::Instant::now();
        let due: Vec<*mut ITimerHandler> = {
            let mut timers = rl.timers.lock().unwrap_or_else(|e| e.into_inner());
            timers
                .iter_mut()
                .filter(|e| now.duration_since(e.last_fired).as_millis() >= e.interval_ms as u128)
                .map(|e| {
                    e.last_fired = now;
                    e.handler
                })
                .collect()
        };
        for handler in due {
            let alive = {
                let timers = rl.timers.lock().unwrap_or_else(|e| e.into_inner());
                let alive = timers.iter().any(|e| e.handler == handler);
                if alive {
                    funknown_add_ref(handler as *mut FUnknown);
                }
                alive
            };
            if alive {
                ((*(*handler).vtbl).onTimer)(handler);
                funknown_release(handler as *mut FUnknown);
            }
        }
    }
}

unsafe fn dispatch_ready_fds(rl: &HostRunLoop) {
    unsafe {
        let fds: Vec<(*mut IEventHandler, std::os::raw::c_int)> = {
            let fds = rl.fd_handlers.lock().unwrap_or_else(|e| e.into_inner());
            fds.iter().map(|e| (e.handler, e.fd)).collect()
        };
        for (handler, fd) in fds {
            let mut pfd = libc::pollfd {
                fd,
                events: libc::POLLIN,
                revents: 0,
            };
            if libc::poll(&mut pfd, 1, 0) <= 0 || pfd.revents == 0 {
                continue;
            }
            let alive = {
                let fds = rl.fd_handlers.lock().unwrap_or_else(|e| e.into_inner());
                let alive = fds.iter().any(|e| e.handler == handler && e.fd == fd);
                if alive {
                    funknown_add_ref(handler as *mut FUnknown);
                }
                alive
            };
            if alive {
                ((*(*handler).vtbl).onFDIsSet)(handler, fd);
                funknown_release(handler as *mut FUnknown);
            }
        }
    }
}

/// # Safety
/// `run_loop` must be null or a live host run loop.
pub unsafe fn run_loop_clear(run_loop: *mut HostRunLoop) {
    if run_loop.is_null() {
        return;
    }
    unsafe {
        let rl = &*run_loop;
        rl.timers.lock().unwrap_or_else(|e| e.into_inner()).clear();
        rl.fd_handlers.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }
}

unsafe fn funknown_add_ref(obj: *mut FUnknown) {
    unsafe {
        ((*(*obj).vtbl).addRef)(obj);
    }
}

unsafe fn funknown_release(obj: *mut FUnknown) {
    unsafe {
        ((*(*obj).vtbl).release)(obj);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_loop_register_unregister_timer() {
        unsafe {
            let rl = new_host_run_loop();

            let fake_handler1 = 0x1000usize as *mut ITimerHandler;
            let fake_handler2 = 0x2000usize as *mut ITimerHandler;

            let r = host_run_loop_register_timer(rl as *mut IRunLoop, fake_handler1, 100);
            assert_eq!(r, kResultOk);

            let r = host_run_loop_register_timer(rl as *mut IRunLoop, fake_handler2, 200);
            assert_eq!(r, kResultOk);

            assert_eq!((*rl).timers.lock().unwrap().len(), 2);

            let r = host_run_loop_unregister_timer(rl as *mut IRunLoop, fake_handler1);
            assert_eq!(r, kResultOk);
            assert_eq!((*rl).timers.lock().unwrap().len(), 1);

            let r = host_run_loop_unregister_timer(rl as *mut IRunLoop, fake_handler2);
            assert_eq!(r, kResultOk);
            assert_eq!((*rl).timers.lock().unwrap().len(), 0);

            host_run_loop_release(rl as *mut FUnknown);
        }
    }

    #[test]
    fn run_loop_register_unregister_event_handler() {
        unsafe {
            let rl = new_host_run_loop();

            let fake_handler = 0x3000usize as *mut IEventHandler;

            let r = host_run_loop_register_event_handler(rl as *mut IRunLoop, fake_handler, 42);
            assert_eq!(r, kResultOk);
            assert_eq!((*rl).fd_handlers.lock().unwrap().len(), 1);

            let r = host_run_loop_unregister_event_handler(rl as *mut IRunLoop, fake_handler);
            assert_eq!(r, kResultOk);
            assert_eq!((*rl).fd_handlers.lock().unwrap().len(), 0);

            host_run_loop_release(rl as *mut FUnknown);
        }
    }

    #[test]
    fn run_loop_null_timer_handler_rejected() {
        unsafe {
            let rl = new_host_run_loop();
            let r = host_run_loop_register_timer(rl as *mut IRunLoop, std::ptr::null_mut(), 100);
            assert_eq!(r, kInvalidArgument);
            assert_eq!((*rl).timers.lock().unwrap().len(), 0);
            host_run_loop_release(rl as *mut FUnknown);
        }
    }

    #[test]
    fn run_loop_null_event_handler_rejected() {
        unsafe {
            let rl = new_host_run_loop();
            let r = host_run_loop_register_event_handler(rl as *mut IRunLoop, std::ptr::null_mut(), 0);
            assert_eq!(r, kInvalidArgument);
            assert_eq!((*rl).fd_handlers.lock().unwrap().len(), 0);
            host_run_loop_release(rl as *mut FUnknown);
        }
    }
}
