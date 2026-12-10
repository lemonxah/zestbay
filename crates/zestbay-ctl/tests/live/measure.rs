use super::*;

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Usage {
    pub(crate) ticks: u64,
    pub(crate) memory_kb: u64,
    pub(crate) files: u64,
}

pub(crate) fn usage(pid: u32) -> Option<Usage> {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let fields: Vec<&str> = stat.rsplit_once(") ")?.1.split_whitespace().collect();
    let ticks = fields.get(11)?.parse::<u64>().ok()? + fields.get(12)?.parse::<u64>().ok()?;
    let kilobytes = |file: &str, label: &str| {
        fs::read_to_string(format!("/proc/{pid}/{file}"))
            .ok()?
            .lines()
            .find_map(|line| line.strip_prefix(label))
            .and_then(|rest| rest.split_whitespace().next())
            .and_then(|value| value.parse::<u64>().ok())
    };
    let memory_kb = kilobytes("smaps_rollup", "Pss:")
        .or_else(|| kilobytes("status", "VmRSS:"))
        .unwrap_or(0);
    let files = fs::read_dir(format!("/proc/{pid}/fd")).ok()?.count() as u64;
    Some(Usage {
        ticks,
        memory_kb,
        files,
    })
}

pub(crate) fn thread_names(pid: u32) -> Vec<String> {
    fs::read_dir(format!("/proc/{pid}/task"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|task| fs::read_to_string(task.path().join("comm")).ok())
        .map(|name| name.trim().to_string())
        .collect()
}

pub(crate) fn lasting_threads(pid: u32) -> u64 {
    thread_names(pid)
        .iter()
        .filter(|name| name.as_str() != "Thread (pooled)")
        .count() as u64
}

#[derive(Clone, Debug, Default)]
pub(crate) struct TopRow {
    pub(crate) name: String,
    pub(crate) follower: bool,
    pub(crate) quantum: u64,
    pub(crate) rate: u64,
    pub(crate) wait_us: f64,
    pub(crate) busy_us: f64,
    pub(crate) errors: u64,
}

fn micros(text: &str) -> f64 {
    let scaled = |suffix: &str, scale: f64| {
        text.strip_suffix(suffix)
            .and_then(|number| number.parse::<f64>().ok())
            .map(|number| number * scale)
    };
    if text.starts_with('+') {
        return f64::INFINITY;
    }
    scaled("us", 1.0)
        .or_else(|| scaled("ms", 1_000.0))
        .or_else(|| scaled("s", 1_000_000.0))
        .unwrap_or(0.0)
}

pub(crate) fn parse_top(text: &str) -> Vec<TopRow> {
    let last = text
        .rmatch_indices("QUANT")
        .next()
        .map_or(text, |(at, _)| &text[at..]);
    last.lines()
        .skip(1)
        .filter_map(|line| {
            let fields: Vec<&str> = line.split_whitespace().collect();
            if fields.len() < 10 || fields[1].parse::<u64>().is_err() {
                return None;
            }
            let rest = &fields[9..];
            let follower = rest.contains(&"+");
            let name = match rest.iter().position(|field| *field == "+") {
                Some(at) => rest[at + 1..].join(" "),
                None => rest.join(" "),
            };
            Some(TopRow {
                name,
                follower,
                quantum: fields[2].parse().unwrap_or(0),
                rate: fields[3].parse().unwrap_or(0),
                wait_us: micros(fields[4]),
                busy_us: micros(fields[5]),
                errors: fields[8].parse().unwrap_or(0),
            })
        })
        .collect()
}

impl Sandbox {
    pub(crate) fn top(&self) -> Vec<TopRow> {
        let output = self
            .command("pw-top")
            .args(["-b", "-n", "2"])
            .output()
            .expect("pw-top must be installed for this test");
        parse_top(&String::from_utf8_lossy(&output.stdout))
    }

    pub(crate) fn set_clock(&self, rate: u64, quantum: u64) {
        for (key, value) in [("clock.force-rate", rate), ("clock.force-quantum", quantum)] {
            let status = self
                .command("pw-metadata")
                .args(["-n", "settings", "0", key, &value.to_string()])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .expect("pw-metadata must be installed for this test");
            assert!(status.success(), "could not set {key} to {value}");
        }
    }

    pub(crate) fn app_pid(&self) -> u32 {
        self.app.as_ref().map(Child::id).expect("ZestBay is not running")
    }

    pub(crate) fn pipewire_pid(&self) -> u32 {
        self.pipewire.as_ref().map(Child::id).expect("PipeWire is not running")
    }
}

#[test]
fn top_output_is_read_per_node() {
    let text = "S   ID  QUANT   RATE    WAIT    BUSY   W/Q   B/Q  ERR FORMAT           NAME \n\
R   28      0      0   0.0us   0.0us  0.00  0.00    0                  Dummy-Driver\n\
S   ID  QUANT   RATE    WAIT    BUSY   W/Q   B/Q  ERR FORMAT           NAME \n\
R   28     64  96000 665.9us   5.8us  1.00  0.01    0                  Dummy-Driver\n\
R   33      0      0   4.0us   1.2ms  0.01  0.00    3                   + Zestins Utility #2\n\
R   44      0      0    +++     ---   +++   ---   10006                   + Slow Test Plugin\n\
S   29      0      0    ---     ---   ---   ---     0                  Freewheel-Driver\n";
    let rows = parse_top(text);
    assert_eq!(rows.len(), 4);
    assert_eq!((rows[0].name.as_str(), rows[0].quantum, rows[0].rate), ("Dummy-Driver", 64, 96000));
    assert!(!rows[0].follower && rows[1].follower);
    assert_eq!((rows[1].name.as_str(), rows[1].errors), ("Zestins Utility #2", 3));
    assert_eq!((rows[1].wait_us, rows[1].busy_us), (4.0, 1200.0));
    assert_eq!(rows[2].name, "Slow Test Plugin");
    assert!(rows[2].wait_us.is_infinite() && rows[2].errors == 10006);
}
