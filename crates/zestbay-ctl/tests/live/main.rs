use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::Value;
use zestbay_ctl::{PluginAction, Request};

mod bench;
mod measure;
mod probe;
mod sandbox;
mod scenarios;
mod soak;
mod sweep;

use sandbox::*;

const UTILITY: &str = "urn:zestins:utility";
const SLOW: &str = "urn:zestbay:test:slow";
const SLOW_NAME: &str = "Slow Test Plugin";
const FORMATS: [(&str, &str, &str, &str); 4] = [
    ("CLAP", "CLAP_PATH", "clap", "/usr/lib/clap/3BandEQ.clap"),
    ("VST3", "VST3_PATH", "vst3", "/usr/lib/vst3/3BandEQ.vst3"),
    ("VST2", "VST_PATH", "vst", "/usr/lib/vst/3BandEQ-vst.so"),
    ("LADSPA", "LADSPA_PATH", "ladspa", "/usr/lib/ladspa/3BandEQ-ladspa.so"),
];
const STARTUP: Duration = Duration::from_secs(30);
const SETTLE: Duration = Duration::from_secs(20);
