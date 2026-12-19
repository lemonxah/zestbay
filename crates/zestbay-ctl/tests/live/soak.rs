use super::*;
use measure::*;
use probe::*;
use zestbay_ctl::VdevKind;

mod actions;
mod checkpoint;
mod controller;
mod monitor;

use actions::ACTIONS;
use checkpoint::Checkpoint;
use controller::Controller;

const CHECKPOINT_EVERY: u32 = 20;

fn setting(name: &str, default: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(default)
}

fn seed() -> u64 {
    let seed = setting("ZESTBAY_SOAK_SEED", 0);
    if seed != 0 {
        seed
    } else {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(1, |since| since.as_nanos() as u64 | 1)
    }
}

struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % sides
    }
}

struct Soak {
    sandbox: Sandbox,
    dice: Dice,
    kinds: Vec<(String, Option<String>)>,
    controller: Controller,
    anchor: Report,
    rate: u64,
    late: u64,
    cycles: u64,
    first: Option<Checkpoint>,
    last: Option<Checkpoint>,
    period_drops: u32,
}

impl Soak {
    fn begin(seed: u64) -> Self {
        let sandbox = Sandbox::start("soak", "silent");
        for (name, kind) in [("Soak Sink", VdevKind::Sink), ("Soak Mic", VdevKind::Source)] {
            sandbox.call(Request::VdevAdd {
                name: name.to_string(),
                kind,
                channels: 2,
            });
        }
        let mut kinds: Vec<(String, Option<String>)> = vec![(UTILITY.to_string(), None)];
        kinds.extend(sandbox.installed_formats().into_iter().map(|(uri, format)| (uri, Some(format))));
        sandbox.probe_chain(&[]);
        let anchor = sandbox.locked(CHECK_NAME);
        sandbox.call(Request::PluginLearn {
            plugin: Some(CHECK_NAME.to_string()),
            param: Some("probe".to_string()),
        });
        let controller = Controller::new(&sandbox);
        Soak {
            sandbox,
            dice: Dice(seed | 1),
            kinds,
            controller,
            anchor,
            rate: 48000,
            late: 0,
            cycles: 0,
            first: None,
            last: None,
            period_drops: 0,
        }
    }

    fn others(&self) -> Vec<String> {
        self.sandbox
            .plugins()
            .iter()
            .filter_map(|p| p["name"].as_str().map(String::from))
            .filter(|name| name != SOURCE_NAME && name != CHECK_NAME)
            .collect()
    }

    fn fill(&mut self, floor: usize) {
        let mut loaded = self.others().len();
        if loaded >= floor {
            return;
        }
        while loaded < floor {
            let (uri, format) = self.kinds[self.dice.roll(self.kinds.len() as u64) as usize].clone();
            self.sandbox.add(&uri, format.as_deref());
            loaded += 1;
        }
        self.sandbox
            .wait(&format!("{floor} plugins to be loaded"), Duration::from_secs(180), |s| {
                s.plugins()
                    .iter()
                    .filter(|p| p["state"] == "running" && !p["nodeId"].is_null())
                    .count()
                    >= floor + 2
            });
        self.undisturbed("filling up");
    }

    fn pick(&mut self, names: &[String]) -> String {
        names[self.dice.roll(names.len() as u64) as usize].clone()
    }

    fn summary(&self, rounds: u32, counts: [u32; 10], most: usize, most_loaded: usize) {
        let summary: Vec<String> = ACTIONS.iter().zip(counts).map(|(name, count)| format!("{name} {count}")).collect();
        eprintln!("soak: {rounds} rounds over {} plugin kinds ({})", self.kinds.len(), summary.join(", "));
        eprintln!("soak: at least {} and at most {most_loaded} other plugins loaded between checkpoints", most / 2);
        eprintln!(
            "soak: {} of {} period changes cost the monitored audio one block (PipeWire drops one when the period changes)",
            self.period_drops, counts[8]
        );
        if let (Some(first), Some(last)) = (self.first, self.last) {
            eprintln!(
                "soak: app memory {} MB -> {} MB, files {} -> {}, threads {} -> {}; PipeWire memory {} MB -> {} MB",
                first.memory_kb / 1024,
                last.memory_kb / 1024,
                first.files,
                last.files,
                first.threads,
                last.threads,
                first.pipewire_memory_kb / 1024,
                last.pipewire_memory_kb / 1024
            );
        }
    }

    fn finish(&mut self) {
        let root = self.sandbox.root.clone();
        let log = self.sandbox.log();
        assert!(!log.contains("panicked"), "something panicked during the soak");
        assert!(
            !log.contains("is still inside an audio cycle"),
            "a plugin was torn down while its audio cycle was still running"
        );
        self.controller.player = None;
        self.sandbox.stop_app();
        let cleared = Instant::now();
        while !hosts_of(&root).is_empty() {
            assert!(
                cleared.elapsed() < SETTLE,
                "plugin hosts were left behind: {:?}",
                hosts_of(&root)
            );
            std::thread::sleep(Duration::from_millis(200));
        }
    }
}

#[test]
#[ignore = "long random run: use `just soak`"]
fn soak() {
    let seconds = setting("ZESTBAY_SOAK_SECONDS", 120);
    let most = setting("ZESTBAY_SOAK_PLUGINS", 8).max(1) as usize;
    let seed = seed();
    eprintln!("soak: {seconds}s, up to {most} plugins, ZESTBAY_SOAK_SEED={seed}");
    let mut soak = Soak::begin(seed);
    soak.controller_is_heard("assigning it");
    soak.checkpoint(0);
    soak.fill(most / 2);
    let mut counts = [0u32; 10];
    let started = Instant::now();
    let mut rounds = 0u32;
    let mut most_loaded = 0usize;
    while started.elapsed() < Duration::from_secs(seconds) {
        let others = soak.others();
        let action = soak.choose(&others, most);
        counts[action] += 1;
        soak.act(action, &others);
        soak.controller_is_heard(ACTIONS[action]);
        rounds += 1;
        if rounds.is_multiple_of(CHECKPOINT_EVERY) {
            soak.checkpoint(rounds);
            soak.fill(most / 2);
        }
        most_loaded = most_loaded.max(soak.others().len());
    }
    soak.checkpoint(rounds);
    soak.summary(rounds, counts, most, most_loaded);
    soak.finish();
}
