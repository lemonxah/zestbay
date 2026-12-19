use super::*;

const SAMPLE_SLACK: Duration = Duration::from_millis(50);

impl AppController {
    pub(super) fn poll_other_sources(mut self: Pin<&mut Self>) {
        let scheme = crate::color_scheme::current();
        if scheme != self.rust().desktop_color_scheme {
            self.as_mut().set_desktop_color_scheme(scheme);
        }
        self.as_mut().poll_custom_themes();
        self.as_mut().poll_plugin_scan();
        self.as_mut().poll_osc();
        self.as_mut().poll_control();
        self.as_mut().poll_shortcuts();
        self.as_mut().poll_nsm();
        self.as_mut().poll_session_swap();
        if !self.rust().rules_loaded {
            self.as_mut().rust_mut().rules_loaded = true;
            self.as_mut().load_rules_and_default_node();
        }
    }

    pub(super) fn report_errors(mut self: Pin<&mut Self>, tick: &mut EventTick) {
        tick.errors.extend(take_config_errors());
        if !tick.errors.is_empty() {
            let qmsg = String::from(&tick.errors.join("\n\n"));
            self.as_mut().error_occurred(qmsg);
        }
    }

    pub(super) fn announce_quantum_limit(self: Pin<&mut Self>, device: &str, frames: u32) {
        crate::notify::show(
            "Audio buffer limited".to_string(),
            format!(
                "PipeWire's buffer is now at most {frames} frames. With a larger one, {device} could play slow and deep. You can turn this off in Preferences \u{2192} Advanced."
            ),
        );
        self.notice(String::from(&format!(
            "Audio buffer limited to {frames} frames so {device} keeps its pitch"
        )));
    }

    pub(super) fn sample_cpu_usage(mut self: Pin<&mut Self>) {
        let mut prev_ticks = self.rust().prev_cpu_ticks;
        let mut prev_time = self.rust().prev_cpu_time;
        if prev_time.is_some_and(|t| t.elapsed() < CPU_SAMPLE - SAMPLE_SLACK) {
            return;
        }
        let mut avg = self.rust().cpu_avg;
        let cpu_str = measure_cpu_usage(&mut prev_ticks, &mut prev_time, &mut avg);
        self.as_mut().rust_mut().prev_cpu_ticks = prev_ticks;
        self.as_mut().rust_mut().prev_cpu_time = prev_time;
        self.as_mut().rust_mut().cpu_avg = avg;
        {
            let h = &mut self.as_mut().rust_mut().cpu_history;
            if h.len() >= 120 {
                h.remove(0);
            }
            h.push(avg);
        }
        self.as_mut().set_cpu_usage(String::from(&cpu_str));
    }
}
