pub mod filter;
pub mod host_process;
pub mod cpu_stats;
pub mod manager;
pub mod paths;
pub mod sandbox;
pub mod scan;
pub mod signal;
pub mod types;

pub use manager::PluginManager;
pub use types::*;

use std::sync::atomic::AtomicBool;

pub fn clamp_to_range(value: f64, a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        return value;
    }
    value.clamp(a.min(b), a.max(b))
}

pub static PASSIVE_EFFECTS: AtomicBool = AtomicBool::new(false);

pub static ALIGN_LATENCY: AtomicBool = AtomicBool::new(true);

pub static HOLD_AFTER_CRASH: AtomicBool = AtomicBool::new(false);

pub fn library_problem(path: &std::path::Path) -> Option<String> {
    use std::os::unix::ffi::OsStrExt;
    if crate::ladspa::builtin::is_builtin_library(path) || path.is_dir() {
        return None;
    }
    let c_path = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    unsafe {
        libc::dlerror();
        let handle = libc::dlopen(c_path.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL);
        if !handle.is_null() {
            libc::dlclose(handle);
            return None;
        }
        let error = libc::dlerror();
        (!error.is_null())
            .then(|| std::ffi::CStr::from_ptr(error).to_string_lossy().into_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::{clamp_to_range, library_problem};

    #[test]
    fn values_stay_inside_the_range() {
        assert_eq!(clamp_to_range(0.5, 0.0, 1.0), 0.5);
        assert_eq!(clamp_to_range(-1.0, 0.0, 1.0), 0.0);
        assert_eq!(clamp_to_range(2.0, 0.0, 1.0), 1.0);
        assert_eq!(clamp_to_range(-15.0, -10.0, -1.0), -10.0);
        assert_eq!(clamp_to_range(0.0, -10.0, -1.0), -1.0);
    }

    #[test]
    fn a_range_given_backwards_still_works() {
        assert_eq!(clamp_to_range(0.5, 1.0, 0.0), 0.5);
        assert_eq!(clamp_to_range(2.0, 1.0, 0.0), 1.0);
        assert_eq!(clamp_to_range(-3.0, 1.0, 0.0), 0.0);
    }

    #[test]
    fn a_missing_limit_leaves_the_value_alone() {
        assert_eq!(clamp_to_range(0.5, f64::NAN, 1.0), 0.5);
        assert_eq!(clamp_to_range(0.5, 0.0, f64::NAN), 0.5);
        assert_eq!(clamp_to_range(42.0, f64::NAN, f64::NAN), 42.0);
    }

    #[test]
    fn a_library_that_cannot_load_says_why() {
        let problem = library_problem(std::path::Path::new("/nowhere/missing.so")).unwrap();
        assert!(problem.contains("/nowhere/missing.so"), "{problem}");
        assert!(library_problem(std::path::Path::new("libc.so.6")).is_none());
        assert!(library_problem(std::path::Path::new("/tmp")).is_none());
    }
}
