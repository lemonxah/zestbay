pub mod filter;
pub mod host_process;
pub mod cpu_stats;
pub mod manager;
pub mod paths;
pub mod sandbox;
pub mod scan;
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

pub static HOLD_AFTER_CRASH: AtomicBool = AtomicBool::new(false);

#[cfg(test)]
mod tests {
    use super::clamp_to_range;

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
}
