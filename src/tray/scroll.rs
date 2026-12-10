use super::*;

static REVERSE_SCROLL: AtomicBool = AtomicBool::new(false);

pub fn set_reverse_scroll(reverse: bool) {
    REVERSE_SCROLL.store(reverse, Ordering::Relaxed);
}

fn host_counts_up_as_positive(desktop: &str) -> bool {
    desktop
        .split(':')
        .any(|d| d.eq_ignore_ascii_case("KDE") || d.eq_ignore_ascii_case("LXQt"))
}

pub(super) fn up_steps(steps: i32) -> i32 {
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let up_positive = host_counts_up_as_positive(&desktop) != REVERSE_SCROLL.load(Ordering::Relaxed);
    if up_positive { steps } else { -steps }
}

#[derive(Default)]
pub(super) struct ScrollSteps {
    rest: i32,
}

impl ScrollSteps {
    pub(super) fn add(&mut self, delta: i32) -> i32 {
        const NOTCH: i32 = 120;
        const UNIT_LIMIT: i32 = 10;
        if delta == 0 {
            return 0;
        }
        if delta.abs() <= UNIT_LIMIT {
            self.rest = 0;
            return delta.signum();
        }
        if self.rest.signum() * delta.signum() < 0 {
            self.rest = 0;
        }
        self.rest += delta;
        let steps = self.rest / NOTCH;
        self.rest -= steps * NOTCH;
        steps
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scroll_steps() {
        let mut s = ScrollSteps::default();
        assert_eq!(s.add(120), 1);
        assert_eq!(s.add(-240), -2);
        assert_eq!(s.add(60), 0);
        assert_eq!(s.add(60), 1);
        assert_eq!(s.add(90), 0);
        assert_eq!(s.add(-30), 0);
        assert_eq!(s.add(-90), -1);
        let mut t = ScrollSteps::default();
        assert_eq!(t.add(1), 1);
        assert_eq!(t.add(-1), -1);
        assert_eq!(t.add(2), 1);
        assert_eq!(t.add(-2), -1);
        assert_eq!(t.add(0), 0);
        assert_eq!(t.add(15), 0);
    }

    #[test]
    fn scroll_direction_follows_the_tray_host() {
        assert!(host_counts_up_as_positive("KDE"));
        assert!(host_counts_up_as_positive("lxqt"));
        assert!(host_counts_up_as_positive("ubuntu:KDE"));
        assert!(!host_counts_up_as_positive("Hyprland"));
        assert!(!host_counts_up_as_positive("ubuntu:GNOME"));
        assert!(!host_counts_up_as_positive(""));
    }
}
