use super::*;

#[repr(C, align(16))]
pub(super) struct SigJmpBuf([u8; 512]);

static CRASH_ARMED_THREAD: AtomicUsize = AtomicUsize::new(0);
pub(super) static CRASH_CAUGHT: AtomicBool = AtomicBool::new(false);
static mut CRASH_SAVED_HANDLER: libc::sigaction = unsafe { std::mem::zeroed() };
pub(super) static mut CRASH_JUMP_BUF: SigJmpBuf = SigJmpBuf([0u8; 512]);

unsafe extern "C" {
    #[link_name = "__sigsetjmp"]
    pub(super) fn sigsetjmp(env: *mut SigJmpBuf, savemask: c_int) -> c_int;
    fn siglongjmp(env: *mut SigJmpBuf, val: c_int) -> !;
}

unsafe extern "C" fn crash_handler(_sig: c_int) {
    let me = unsafe { libc::pthread_self() } as usize;
    if me != 0 && CRASH_ARMED_THREAD.load(Ordering::SeqCst) == me {
        CRASH_ARMED_THREAD.store(0, Ordering::SeqCst);
        CRASH_CAUGHT.store(true, Ordering::SeqCst);
        unsafe { siglongjmp(&raw mut CRASH_JUMP_BUF, 1) };
    }
    unsafe {
        libc::sigaction(libc::SIGSEGV, &raw const CRASH_SAVED_HANDLER, ptr::null_mut());
    }
}

pub(super) unsafe fn arm_crash_guard() {
    CRASH_CAUGHT.store(false, Ordering::SeqCst);
    CRASH_ARMED_THREAD.store(unsafe { libc::pthread_self() } as usize, Ordering::SeqCst);
    unsafe {
        let mut sa: libc::sigaction = std::mem::zeroed();
        sa.sa_sigaction = crash_handler as *const () as usize;
        sa.sa_flags = libc::SA_NODEFER;
        libc::sigemptyset(&mut sa.sa_mask);
        libc::sigaction(libc::SIGSEGV, &sa, &raw mut CRASH_SAVED_HANDLER);
    }
}

pub(super) unsafe fn disarm_crash_guard() {
    CRASH_ARMED_THREAD.store(0, Ordering::SeqCst);
    unsafe {
        libc::sigaction(libc::SIGSEGV, &raw const CRASH_SAVED_HANDLER, ptr::null_mut());
    }
}
