use super::*;

impl Sandbox {
    pub(crate) fn log(&self) -> String {
        fs::read_to_string(self.root.join("zestbay.log")).unwrap_or_default()
    }

    pub(crate) fn fail(&self, what: &str) -> ! {
        let log = self.log();
        let tail: Vec<&str> = log.lines().rev().take(40).collect();
        let tail: Vec<&str> = tail.into_iter().rev().collect();
        panic!("{what}\n--- last lines of {}/zestbay.log ---\n{}", self.root.display(), tail.join("\n"));
    }

    pub(crate) fn wait(&self, what: &str, limit: Duration, done: impl Fn(&Self) -> bool) {
        let started = Instant::now();
        while !done(self) {
            if started.elapsed() > limit {
                self.fail(&format!("Timed out waiting for {what}"));
            }
            std::thread::sleep(Duration::from_millis(150));
        }
    }

    pub(crate) fn stays(&self, what: &str, period: Duration, holds: impl Fn(&Self) -> bool) {
        let started = Instant::now();
        while started.elapsed() < period {
            if !holds(self) {
                self.fail(&format!("Did not stay true: {what}"));
            }
            std::thread::sleep(Duration::from_millis(250));
        }
    }
}
