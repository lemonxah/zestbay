use super::{ATOM, StateEntry, padded, word};

pub fn is_lsp_mixer(uri: &str) -> bool {
    let Some(name) = uri.strip_prefix("http://lsp-plug.in/plugins/lv2/mixer_x") else {
        return false;
    };
    matches!(
        name,
        "4_mono" | "4_stereo" | "8_mono" | "8_stereo" | "16_mono" | "16_stereo"
    )
}

pub fn port_label(uri: &str, entries: &[StateEntry], port: &str) -> Option<String> {
    if !is_lsp_mixer(uri) {
        return None;
    }
    let symbol;
    let port = if let Some(index) = port.strip_prefix("input_") {
        symbol = mixer_input_symbol(uri, index)?;
        symbol.as_str()
    } else {
        port
    };
    let (number, suffix) = channel_and_side(port)?;
    let key = format!("/channel/{number}/name");
    let state = entries
        .iter()
        .find(|s| s.key_uri == format!("{uri}/KVT") && s.type_uri == format!("{ATOM}Tuple"))?;
    let value = KvtTuple { state }.value(&key)?;
    Some(format!("{value}{suffix}"))
}

fn mixer_input_symbol(uri: &str, index: &str) -> Option<String> {
    let index: usize = index.parse().ok()?;
    let stereo = uri.ends_with("_stereo");
    let channels = if stereo { 2 } else { 1 };
    if index < channels {
        return None;
    }
    let mixer_channel = index / channels;
    let side = if !stereo {
        ""
    } else if index.is_multiple_of(2) {
        "l"
    } else {
        "r"
    };
    Some(format!("in_{mixer_channel}{side}"))
}

fn channel_and_side(symbol: &str) -> Option<(usize, &'static str)> {
    let channel = symbol.strip_prefix("in_")?;
    let (number, suffix) = if let Some(n) = channel.strip_suffix('l') {
        (n, " L")
    } else if let Some(n) = channel.strip_suffix('r') {
        (n, " R")
    } else {
        (channel, "")
    };
    let number: usize = number.parse().ok()?;
    if !(1..=16).contains(&number) {
        return None;
    }
    Some((number, suffix))
}

struct KvtTuple<'a> {
    state: &'a StateEntry,
}

impl<'a> KvtTuple<'a> {
    fn value(&self, key: &str) -> Option<&'a str> {
        let data = &self.state.value;
        let mut at = 0;
        while at < data.len() {
            let size = word(data, at)? as usize;
            let start = at.checked_add(8)?;
            let end = start.checked_add(size)?;
            if end > data.len() || size < 8 {
                return None;
            }
            if self.reference(at + 4) == Some("http://lv2plug.in/ns/ext/atom#Object")
                && self
                    .reference(start + 4)
                    .is_some_and(|uri| uri.ends_with("/KVTEntry"))
            {
                let (name, value) = self.entry(start, end)?;
                if name == Some(key) {
                    let value = value?.trim();
                    if value.is_empty() || value.contains('\0') {
                        return None;
                    }
                    return Some(value);
                }
            }
            at = start.checked_add(padded(size)?)?;
        }
        None
    }

    fn entry(&self, start: usize, end: usize) -> Option<(Option<&'a str>, Option<&'a str>)> {
        let mut property = start + 8;
        let mut name = None;
        let mut value = None;
        while property < end {
            if end - property < 16 {
                return None;
            }
            let size = word(&self.state.value, property + 8)? as usize;
            let value_start = property + 16;
            if value_start.checked_add(size)? > end {
                return None;
            }
            if self.reference(property + 12) == Some("http://lv2plug.in/ns/ext/atom#String") {
                match self.reference(property) {
                    Some(uri) if uri.ends_with("/KVTEntry#key") => {
                        name = self.string(value_start, size)
                    }
                    Some(uri) if uri.ends_with("/KVTEntry#value") => {
                        value = self.string(value_start, size)
                    }
                    _ => {}
                }
            }
            property = value_start.checked_add(padded(size)?)?;
        }
        Some((name, value))
    }

    fn reference(&self, at: usize) -> Option<&'a str> {
        self.state
            .urid_references
            .iter()
            .find(|(offset, _)| *offset == at)
            .map(|(_, uri)| uri.as_str())
    }

    fn string(&self, at: usize, len: usize) -> Option<&'a str> {
        let bytes = self.state.value.get(at..at.checked_add(len)?)?;
        std::str::from_utf8(bytes.strip_suffix(&[0]).unwrap_or(bytes)).ok()
    }
}
