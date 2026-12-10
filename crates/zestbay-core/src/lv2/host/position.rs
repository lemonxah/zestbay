use super::*;

const NEEDS_POSITION: [&str; 1] = ["https://www.vast-dynamics.com/plugins/VASTvaporizer2"];

const ATOM: &str = "http://lv2plug.in/ns/ext/atom#";
const TIME: &str = "http://lv2plug.in/ns/ext/time#";

fn push_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_ne_bytes());
}

fn push_property(out: &mut Vec<u8>, key: u32, type_: u32, value: &[u8]) {
    push_u32(out, key);
    push_u32(out, 0);
    push_u32(out, value.len() as u32);
    push_u32(out, type_);
    out.extend_from_slice(value);
    out.resize(out.len().next_multiple_of(8), 0);
}

fn stopped_position(map: impl Fn(&str) -> u32) -> Vec<u8> {
    let atom = |name: &str| map(&format!("{ATOM}{name}"));
    let time = |name: &str| map(&format!("{TIME}{name}"));
    let (float, int, long) = (atom("Float"), atom("Int"), atom("Long"));

    let mut body = Vec::new();
    push_u32(&mut body, 0);
    push_u32(&mut body, time("Position"));
    push_property(&mut body, time("speed"), float, &0f32.to_ne_bytes());
    push_property(&mut body, time("frame"), long, &0i64.to_ne_bytes());
    push_property(&mut body, time("bar"), long, &0i64.to_ne_bytes());
    push_property(&mut body, time("barBeat"), float, &0f32.to_ne_bytes());
    push_property(&mut body, time("beatUnit"), int, &4i32.to_ne_bytes());
    push_property(&mut body, time("beatsPerBar"), float, &4f32.to_ne_bytes());
    push_property(&mut body, time("beatsPerMinute"), float, &120f32.to_ne_bytes());

    let mut event = Vec::with_capacity(16 + body.len());
    event.extend_from_slice(&0i64.to_ne_bytes());
    push_u32(&mut event, body.len() as u32);
    push_u32(&mut event, atom("Object"));
    event.extend_from_slice(&body);
    event
}

pub(super) fn position_event(plugin_uri: &str, mapper: &UridMapper) -> Box<[u8]> {
    if NEEDS_POSITION.contains(&plugin_uri) {
        stopped_position(|uri| mapper.map(uri)).into_boxed_slice()
    } else {
        Box::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_listed_plugins_are_sent_a_position() {
        let mapper = UridMapper::new();
        assert!(position_event("urn:test:other", &mapper).is_empty());
        assert!(!position_event(NEEDS_POSITION[0], &mapper).is_empty());
    }

    #[test]
    fn a_position_is_one_padded_event_whose_size_covers_its_properties() {
        let event = stopped_position(|uri| uri.len() as u32);
        let size = u32::from_ne_bytes(event[8..12].try_into().unwrap()) as usize;
        assert_eq!(event.len(), 16 + size);
        assert_eq!(event.len() % 8, 0);
        let mut at = 24;
        let mut properties = 0;
        while at < event.len() {
            let len = u32::from_ne_bytes(event[at + 8..at + 12].try_into().unwrap()) as usize;
            at += (16 + len).next_multiple_of(8);
            properties += 1;
        }
        assert_eq!((at, properties), (event.len(), 7));
    }
}
