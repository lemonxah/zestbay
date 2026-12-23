use super::*;

pub(crate) const SOURCE: &str = "urn:zestbay:test:source";
pub(crate) const CHECK: &str = "urn:zestbay:test:check";
pub(crate) const SOURCE_NAME: &str = "Probe Source";
pub(crate) const CHECK_NAME: &str = "Probe Check";
pub(crate) const CHANNELS: u64 = 2;

const MAGIC: u64 = 0x5a42_5052_4245_3031;
const FIELDS: usize = 21;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Report {
    pub(crate) pid: u32,
    pub(crate) rate: u64,
    pub(crate) cycles: u64,
    pub(crate) frames: u64,
    pub(crate) good: u64,
    pub(crate) silent: u64,
    pub(crate) events: u64,
    pub(crate) armed: u64,
    pub(crate) changes: u64,
    pub(crate) last_value: f64,
    pub(crate) regressions: u64,
    pub(crate) late: u64,
    pub(crate) max_gap_ns: u64,
    pub(crate) last_block: u64,
    pub(crate) breaks: u64,
    pub(crate) lost: u64,
    pub(crate) repeated: u64,
    pub(crate) zeroed: u64,
    pub(crate) speed: f64,
    pub(crate) beat: f64,
}

impl Report {
    pub(crate) fn locked(&self) -> bool {
        self.armed == CHANNELS
    }
}

fn parse(pid: u32, bytes: &[u8]) -> Option<Report> {
    if bytes.len() < FIELDS * 8 {
        return None;
    }
    let field = |index: usize| {
        u64::from_le_bytes(bytes[index * 8..index * 8 + 8].try_into().unwrap())
    };
    if field(0) != MAGIC {
        return None;
    }
    Some(Report {
        pid,
        rate: field(2),
        cycles: field(3),
        frames: field(4),
        good: field(5),
        silent: field(6),
        events: field(7),
        armed: field(8),
        changes: field(9),
        last_value: f64::from_bits(field(10)),
        regressions: field(11),
        late: field(12),
        max_gap_ns: field(13),
        last_block: field(14),
        breaks: field(15),
        lost: field(16),
        repeated: field(17),
        zeroed: field(18),
        speed: f64::from_bits(field(19)),
        beat: f64::from_bits(field(20)),
    })
}

impl Sandbox {
    pub(crate) fn report_of(&self, pid: u32) -> Option<Report> {
        let marker = format!("-{pid}-");
        fs::read_dir(self.root.join("probe"))
            .ok()?
            .flatten()
            .filter(|entry| entry.file_name().to_string_lossy().contains(&marker))
            .find_map(|entry| parse(pid, &fs::read(entry.path()).ok()?))
    }

    pub(crate) fn report(&self, name: &str) -> Option<Report> {
        self.report_of(self.host_pid(name)?)
    }

    pub(crate) fn add(&self, uri: &str, format: Option<&str>) -> String {
        let added = self.call(Request::PluginAdd {
            query: uri.to_string(),
            format: format.map(String::from),
        });
        added["name"].as_str().unwrap_or_default().to_string()
    }

    pub(crate) fn connect(&self, from: &str, to: &str) {
        let node = |name: &str| {
            self.node_id(name)
                .unwrap_or_else(|| self.fail(&format!("{name} has no node to connect")))
                .to_string()
        };
        self.call(Request::Connect {
            output: node(from),
            input: node(to),
        });
    }

    pub(crate) fn installed_formats(&self) -> Vec<(String, String)> {
        let mut found = Vec::new();
        for (format, _, _, source) in FORMATS {
            if !Path::new(source).exists() {
                eprintln!("{format} is left out: {source} is not installed");
                continue;
            }
            let first = |s: &Sandbox| {
                s.try_call(Request::Catalog {
                    query: None,
                    format: Some(format.to_string()),
                })
                .ok()
                .and_then(|reply| reply["plugins"].as_array().and_then(|rows| rows.first().cloned()))
            };
            self.wait(&format!("the {format} plugin to be found"), STARTUP, |s| first(s).is_some());
            let uri = first(self).unwrap()["uri"].as_str().unwrap().to_string();
            found.push((uri, format.to_string()));
        }
        found
    }
}

impl Sandbox {
    pub(crate) fn locked(&self, name: &str) -> Report {
        self.wait(&format!("the tone to arrive at {name}"), STARTUP, |s| {
            s.report(name).is_some_and(|report| report.locked())
        });
        self.report(name).unwrap()
    }

    pub(crate) fn probe_chain(&self, between: &[(String, Option<String>)]) -> Vec<String> {
        let mut chain = vec![self.add(SOURCE, None)];
        for (uri, format) in between {
            chain.push(self.add(uri, format.as_deref()));
        }
        chain.push(self.add(CHECK, None));
        self.wait("every plugin of the chain to run", STARTUP, |s| {
            chain.iter().all(|name| s.up(name))
        });
        for pair in chain.windows(2) {
            self.connect(&pair[0], &pair[1]);
        }
        chain
    }
}

pub(crate) fn variable_length(mut value: u32, out: &mut Vec<u8>) {
    let mut bytes = vec![(value & 0x7f) as u8];
    value >>= 7;
    while value > 0 {
        bytes.push((value & 0x7f) as u8 | 0x80);
        value >>= 7;
    }
    bytes.reverse();
    out.extend_from_slice(&bytes);
}

pub(crate) fn controller_file(lead_in_ticks: u32, gap_ticks: u32, values: &[u8]) -> Vec<u8> {
    let mut track = Vec::new();
    for (index, value) in values.iter().enumerate() {
        variable_length(if index == 0 { lead_in_ticks } else { gap_ticks }, &mut track);
        track.extend_from_slice(&[0xB0, 20, *value]);
    }
    track.extend_from_slice(&[0, 0xFF, 0x2F, 0]);
    let mut file = b"MThd".to_vec();
    file.extend_from_slice(&6u32.to_be_bytes());
    file.extend_from_slice(&0u16.to_be_bytes());
    file.extend_from_slice(&1u16.to_be_bytes());
    file.extend_from_slice(&480u16.to_be_bytes());
    file.extend_from_slice(b"MTrk");
    file.extend_from_slice(&(track.len() as u32).to_be_bytes());
    file.extend_from_slice(&track);
    file
}

pub(crate) fn controller_value(value: u8) -> f64 {
    (0.0f32 + (value as f32 / 127.0) * 1_000_000.0f32) as f64
}

#[test]
fn a_long_wait_is_written_in_more_than_one_byte() {
    let mut out = Vec::new();
    variable_length(0, &mut out);
    variable_length(127, &mut out);
    variable_length(128, &mut out);
    variable_length(2880, &mut out);
    assert_eq!(out, [0x00, 0x7f, 0x81, 0x00, 0x96, 0x40]);
}

impl Sandbox {
    pub(crate) fn steady(&self, pid: u32, what: &str, period: Duration) -> (Report, Report) {
        let before = self
            .report_of(pid)
            .unwrap_or_else(|| self.fail(&format!("the checker is gone: {what}")));
        std::thread::sleep(period);
        let after = self
            .report_of(pid)
            .unwrap_or_else(|| self.fail(&format!("the checker is gone: {what}")));
        let frames = after.frames - before.frames;
        if !after.locked()
            || after.events != before.events
            || after.silent != before.silent
            || after.good - before.good != frames * CHANNELS
        {
            self.fail(&format!("the audio had a gap: {what}\nbefore {before:?}\nafter  {after:?}"));
        }
        (before, after)
    }
}
