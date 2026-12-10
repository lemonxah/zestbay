use super::*;

pub(super) struct Controller {
    pub(super) player: Option<Tool>,
    file: PathBuf,
}

impl Controller {
    pub(super) fn new(sandbox: &Sandbox) -> Self {
        let file = sandbox.root.join("controller.mid");
        let values: Vec<u8> = (0..20_000u32).map(|step| ((step * 37 + 5) % 127) as u8).collect();
        fs::write(&file, controller_file(480, 24, &values)).unwrap();
        Self { player: None, file }
    }

    pub(super) fn restart(&mut self, sandbox: &Sandbox) {
        self.player = None;
        sandbox.wait("the MIDI player to be gone", SETTLE, |s| s.port("-o", "pw-midiplay:").is_none());
    }

    pub(super) fn keep_playing(&mut self, sandbox: &Sandbox) {
        let target = format!("{CHECK_NAME}:midi_in");
        let alive = self
            .player
            .as_mut()
            .is_some_and(|tool| matches!(tool.0.try_wait(), Ok(None)));
        if !alive {
            self.player = None;
            self.player = Some(sandbox.tool("pw-midiplay", &[&self.file.to_string_lossy()], "midiplay.log"));
        }
        let started = Instant::now();
        while started.elapsed() < SETTLE {
            if let Some(port) = sandbox.port("-o", "pw-midiplay:") {
                let _ = sandbox.command("pw-link").args([&port, &target]).output();
                return;
            }
            std::thread::sleep(Duration::from_millis(150));
        }
        sandbox.fail("the MIDI player never appeared");
    }
}
