use super::*;

mod audio_path;
mod crash_policy;
mod latency;
mod midi;
mod outputs;
mod overload;
mod parameters;
mod pipewire_outage;
mod plugin_formats;
mod quantum_guard;
mod quitting;
mod sessions;
mod stalled_host;
mod transport;

const FIRST: &str = "Zestins Utility";
const MIDDLE: &str = "Zestins Utility #2";
const LAST: &str = "Zestins Utility #3";

impl Sandbox {
    fn crash_twice(&self, name: &str) {
        self.crash(name);
        self.wait(&format!("{name} to restart after its first crash"), SETTLE, |s| {
            s.up(name) && s.host_pid(name).is_some()
        });
        self.crash(name);
    }

    fn chain(&self) -> BTreeSet<Wire> {
        for _ in 0..3 {
            self.call(Request::PluginAdd {
                query: UTILITY.to_string(),
                format: None,
            });
        }
        self.wait("three plugins to run", STARTUP, |s| {
            [FIRST, MIDDLE, LAST].iter().all(|name| s.up(name))
        });
        for (from, to) in [(FIRST, MIDDLE), (MIDDLE, LAST)] {
            self.call(Request::Connect {
                output: self.node_id(from).unwrap().to_string(),
                input: self.node_id(to).unwrap().to_string(),
            });
        }
        let wanted = chain_wires();
        self.wait("the chain to be wired", SETTLE, |s| s.audio_wires() == wanted);
        self.wait("the chain to be saved", SETTLE, |s| s.saved_wires() == wanted);
        wanted
    }
}

fn wire(from: &str, out: &str, to: &str, inp: &str) -> Wire {
    (from.to_string(), out.to_string(), to.to_string(), inp.to_string())
}

fn chain_wires() -> BTreeSet<Wire> {
    BTreeSet::from([
        wire(FIRST, "output_0", MIDDLE, "input_0"),
        wire(FIRST, "output_1", MIDDLE, "input_1"),
        wire(MIDDLE, "output_0", LAST, "input_0"),
        wire(MIDDLE, "output_1", LAST, "input_1"),
    ])
}

fn around_wires() -> BTreeSet<Wire> {
    BTreeSet::from([
        wire(FIRST, "output_0", LAST, "input_0"),
        wire(FIRST, "output_1", LAST, "input_1"),
    ])
}

fn start(sandbox: &Sandbox, name: &str) {
    sandbox.call(Request::PluginState {
        plugin: name.to_string(),
        action: PluginAction::Start,
    });
}
