use super::*;

const CHECK_EVERY: Duration = Duration::from_millis(950);

pub(super) type ThemesStamp = Vec<(String, Option<std::time::SystemTime>, u64)>;

struct Reading {
    cpu: f64,
    themes: ThemesStamp,
}

pub(super) struct SystemChecks {
    ask: Sender<()>,
    readings: Receiver<Reading>,
    asked: Option<Instant>,
}

impl SystemChecks {
    pub(super) fn start() -> Self {
        let (ask, asks) = std::sync::mpsc::channel();
        let (tell, readings) = std::sync::mpsc::channel();
        let spawned = std::thread::Builder::new().name("system-checks".into()).spawn(move || {
            let mut cpu = CpuMeter::default();
            while asks.recv().is_ok() {
                if tell.send(Reading { cpu: cpu.measure(), themes: themes_stamp() }).is_err() {
                    break;
                }
            }
        });
        if let Err(e) = spawned {
            log::error!("CPU use and theme changes can't be followed: {e}");
        }
        Self { ask, readings, asked: None }
    }

    fn ask_when_due(&mut self) {
        if self.asked.is_none_or(|t| t.elapsed() >= CHECK_EVERY) {
            self.asked = Some(Instant::now());
            let _ = self.ask.send(());
        }
    }
}

fn themes_stamp() -> ThemesStamp {
    crate::theme_css::list_files()
        .into_iter()
        .map(|(name, _, modified, len)| (name, modified, len))
        .collect()
}

impl AppController {
    pub(super) fn poll_system_checks(mut self: Pin<&mut Self>) {
        let readings: Vec<Reading> = {
            let mut rust = self.as_mut().rust_mut();
            let checks = rust.system_checks.get_or_insert_with(SystemChecks::start);
            let readings = checks.readings.try_iter().collect();
            checks.ask_when_due();
            readings
        };
        for reading in readings {
            self.as_mut().show_cpu_usage(reading.cpu);
            self.as_mut().note_custom_themes(reading.themes);
        }
    }

    fn show_cpu_usage(mut self: Pin<&mut Self>, percent: f64) {
        {
            let history = &mut self.as_mut().rust_mut().cpu_history;
            if history.len() >= 120 {
                history.remove(0);
            }
            history.push(percent);
        }
        self.set_cpu_usage(format!("{percent:.1}%"));
    }

    fn note_custom_themes(mut self: Pin<&mut Self>, stamp: ThemesStamp) {
        if stamp != self.rust().themes_stamp {
            self.as_mut().rust_mut().themes_stamp = stamp;
            let rev = self.rust().custom_themes_rev.wrapping_add(1);
            self.set_custom_themes_rev(rev);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_question_a_second_gets_one_answer() {
        let mut checks = SystemChecks::start();
        checks.ask_when_due();
        checks.ask_when_due();
        assert!(checks.readings.recv_timeout(Duration::from_secs(10)).is_ok_and(|r| r.cpu >= 0.0));
        assert!(checks.readings.recv_timeout(Duration::from_millis(50)).is_err());
        checks.asked = checks.asked.map(|t| t - CHECK_EVERY);
        checks.ask_when_due();
        assert!(checks.readings.recv_timeout(Duration::from_secs(10)).is_ok());
    }
}
