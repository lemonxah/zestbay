use crate::tempo::BlockTime;

const NEEDS_POSITION: [&str; 1] = ["https://www.vast-dynamics.com/plugins/VASTvaporizer2"];

const ATOM: &str = "http://lv2plug.in/ns/ext/atom#";
const TIME: &str = "http://lv2plug.in/ns/ext/time#";
pub(super) const LV2_DESIGNATION: &str = "http://lv2plug.in/ns/lv2core#designation";

const PROPERTIES: usize = 8;
pub(super) const POSITION_EVENT_LEN: usize = 16 + 8 + PROPERTIES * 24;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum TimeControl {
    BeatsPerMinute,
    BeatsPerBar,
    BeatUnit,
    Speed,
    Bar,
    BarBeat,
    Beat,
}

impl TimeControl {
    pub(super) fn from_designation(uri: &str) -> Option<Self> {
        Some(match uri.strip_prefix(TIME)? {
            "beatsPerMinute" => Self::BeatsPerMinute,
            "beatsPerBar" => Self::BeatsPerBar,
            "beatUnit" => Self::BeatUnit,
            "speed" => Self::Speed,
            "bar" => Self::Bar,
            "barBeat" => Self::BarBeat,
            "beat" => Self::Beat,
            _ => return None,
        })
    }

    pub(super) fn value(self, time: &BlockTime) -> f32 {
        match self {
            Self::BeatsPerMinute => time.unit_bpm() as f32,
            Self::BeatsPerBar => time.beats_per_bar as f32,
            Self::BeatUnit => time.beat_unit as f32,
            Self::Speed => speed(time),
            Self::Bar => time.bar() as f32,
            Self::BarBeat => time.bar_beat() as f32,
            Self::Beat => time.beats() as f32,
        }
    }
}

fn speed(time: &BlockTime) -> f32 {
    if time.playing { 1.0 } else { 0.0 }
}

pub(super) fn port_wants_position(
    plugin_uri: &str,
    port: Option<&lilv::port::Port>,
    position_node: &lilv::node::Node,
) -> bool {
    NEEDS_POSITION.contains(&plugin_uri) || port.is_some_and(|p| p.supports_event(position_node))
}

pub(super) fn position_uri() -> String {
    format!("{TIME}Position")
}

pub(super) struct PositionWriter {
    object: u32,
    float: u32,
    int: u32,
    long: u32,
    double: u32,
    position: u32,
    frame: u32,
    speed: u32,
    bar: u32,
    bar_beat: u32,
    beat: u32,
    beat_unit: u32,
    beats_per_bar: u32,
    beats_per_minute: u32,
}

struct Cursor<'a> {
    buf: &'a mut [u8; POSITION_EVENT_LEN],
    at: usize,
}

impl Cursor<'_> {
    fn put(&mut self, bytes: &[u8]) {
        self.buf[self.at..self.at + bytes.len()].copy_from_slice(bytes);
        self.at += bytes.len();
    }

    fn u32(&mut self, value: u32) {
        self.put(&value.to_ne_bytes());
    }

    fn property(&mut self, key: u32, type_: u32, value: &[u8]) {
        self.u32(key);
        self.u32(0);
        self.u32(value.len() as u32);
        self.u32(type_);
        self.put(value);
        let padded = self.at.next_multiple_of(8);
        self.buf[self.at..padded].fill(0);
        self.at = padded;
    }
}

impl PositionWriter {
    pub(super) fn new(map: impl Fn(&str) -> u32) -> Self {
        let atom = |name: &str| map(&format!("{ATOM}{name}"));
        let time = |name: &str| map(&format!("{TIME}{name}"));
        Self {
            object: atom("Object"),
            float: atom("Float"),
            int: atom("Int"),
            long: atom("Long"),
            double: atom("Double"),
            position: time("Position"),
            frame: time("frame"),
            speed: time("speed"),
            bar: time("bar"),
            bar_beat: time("barBeat"),
            beat: time("beat"),
            beat_unit: time("beatUnit"),
            beats_per_bar: time("beatsPerBar"),
            beats_per_minute: time("beatsPerMinute"),
        }
    }

    pub(super) fn write(&self, time: &BlockTime, out: &mut [u8; POSITION_EVENT_LEN]) {
        let mut c = Cursor { buf: out, at: 0 };
        c.put(&0i64.to_ne_bytes());
        c.u32((POSITION_EVENT_LEN - 16) as u32);
        c.u32(self.object);
        c.u32(0);
        c.u32(self.position);
        c.property(self.frame, self.long, &(time.frame as i64).to_ne_bytes());
        c.property(self.speed, self.float, &speed(time).to_ne_bytes());
        c.property(self.bar, self.long, &time.bar().to_ne_bytes());
        c.property(self.bar_beat, self.float, &(time.bar_beat() as f32).to_ne_bytes());
        c.property(self.beat, self.double, &time.beats().to_ne_bytes());
        c.property(self.beat_unit, self.int, &(time.beat_unit as i32).to_ne_bytes());
        c.property(self.beats_per_bar, self.float, &(time.beats_per_bar as f32).to_ne_bytes());
        c.property(self.beats_per_minute, self.float, &(time.unit_bpm() as f32).to_ne_bytes());
        debug_assert_eq!(c.at, POSITION_EVENT_LEN);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read_u32(buf: &[u8], at: usize) -> u32 {
        u32::from_ne_bytes(buf[at..at + 4].try_into().unwrap())
    }

    fn written(time: &BlockTime) -> ([u8; POSITION_EVENT_LEN], PositionWriter) {
        let next = std::cell::Cell::new(100u32);
        let urids = std::cell::RefCell::new(std::collections::HashMap::new());
        let writer = PositionWriter::new(|uri| {
            *urids.borrow_mut().entry(uri.to_string()).or_insert_with(|| {
                next.set(next.get() + 1);
                next.get()
            })
        });
        let mut buf = [0xffu8; POSITION_EVENT_LEN];
        writer.write(time, &mut buf);
        (buf, writer)
    }

    fn property(buf: &[u8], key: u32) -> (u32, &[u8]) {
        let mut at = 24;
        while at < buf.len() {
            let len = read_u32(buf, at + 8) as usize;
            if read_u32(buf, at) == key {
                return (read_u32(buf, at + 12), &buf[at + 16..at + 16 + len]);
            }
            at += (16 + len).next_multiple_of(8);
        }
        panic!("property {key} missing");
    }

    #[test]
    fn a_position_is_one_padded_event_whose_size_covers_its_properties() {
        let (event, writer) = written(&BlockTime::default());
        let size = read_u32(&event, 8) as usize;
        assert_eq!(event.len(), 16 + size);
        assert_eq!(event.len() % 8, 0);
        assert_eq!(read_u32(&event, 12), writer.object);
        assert_eq!(read_u32(&event, 20), writer.position);
        let mut at = 24;
        let mut properties = 0;
        while at < event.len() {
            let len = read_u32(&event, at + 8) as usize;
            at += (16 + len).next_multiple_of(8);
            properties += 1;
        }
        assert_eq!((at, properties), (event.len(), PROPERTIES));
    }

    #[test]
    fn a_position_carries_the_block_time() {
        let meter = crate::tempo::Meter {
            bpm: 120.0,
            beats_per_bar: 3,
            beat_unit: 4,
        };
        let time = BlockTime::at(48000 * 2, 48000.0, meter);
        let (event, w) = written(&time);
        let float = |key| {
            let (type_, v) = property(&event, key);
            assert_eq!(type_, w.float);
            f32::from_ne_bytes(v.try_into().unwrap())
        };
        assert_eq!(float(w.beats_per_minute), 120.0);
        assert_eq!(float(w.beats_per_bar), 3.0);
        assert_eq!(float(w.bar_beat), 1.0);
        assert_eq!(float(w.speed), 1.0);
        let (_, bar) = property(&event, w.bar);
        assert_eq!(i64::from_ne_bytes(bar.try_into().unwrap()), 1);
        let (_, frame) = property(&event, w.frame);
        assert_eq!(i64::from_ne_bytes(frame.try_into().unwrap()), 96000);
        let (type_, beat) = property(&event, w.beat);
        assert_eq!(type_, w.double);
        assert_eq!(f64::from_ne_bytes(beat.try_into().unwrap()), 4.0);
    }

    #[test]
    fn listed_plugins_always_get_a_position() {
        let world = lilv::World::new();
        let node = world.new_uri(&position_uri());
        assert!(port_wants_position(NEEDS_POSITION[0], None, &node));
        assert!(!port_wants_position("urn:test:other", None, &node));
    }

    #[test]
    fn designations_map_to_time_controls() {
        let time = BlockTime::default().advanced(48000);
        assert_eq!(TimeControl::from_designation(&format!("{TIME}beatsPerMinute")), Some(TimeControl::BeatsPerMinute));
        assert_eq!(TimeControl::from_designation(&format!("{TIME}frame")), None);
        assert_eq!(TimeControl::from_designation("http://lv2plug.in/ns/lv2core#latency"), None);
        assert_eq!(TimeControl::BeatsPerMinute.value(&time), 120.0);
        assert_eq!(TimeControl::Beat.value(&time), 2.0);
        assert_eq!(TimeControl::Speed.value(&time), 1.0);
    }
}
