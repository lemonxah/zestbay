use super::{state::StateEntry, urid::UridMapper};

mod mixer_labels;
#[cfg(test)]
mod tests;

pub use mixer_labels::{is_lsp_mixer, port_label};

const ATOM: &str = "http://lv2plug.in/ns/ext/atom#";
fn word(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_ne_bytes(
        data.get(at..at.checked_add(4)?)?.try_into().ok()?,
    ))
}
fn padded(n: usize) -> Option<usize> {
    n.checked_add(7).map(|n| n & !7)
}

pub fn references(data: &[u8], ty: &str, mapper: &UridMapper) -> Vec<(usize, String)> {
    fn reference(data: &[u8], at: usize, mapper: &UridMapper, out: &mut Vec<(usize, String)>) {
        if let Some(id) = word(data, at).filter(|id| *id != 0)
            && let Some(uri) = mapper.unmap(id)
        {
            out.push((at, uri));
        }
    }
    fn body(
        data: &[u8],
        start: usize,
        end: usize,
        ty: &str,
        mapper: &UridMapper,
        out: &mut Vec<(usize, String)>,
        depth: usize,
    ) -> Option<()> {
        if depth > 32 || end > data.len() || start > end {
            return None;
        }
        let object = matches!(ty.strip_prefix(ATOM), Some("Object" | "Blank" | "Resource"));
        let tuple = ty == format!("{ATOM}Tuple");
        if ty == format!("{ATOM}URID") && end - start >= 4 {
            reference(data, start, mapper, out);
        }
        if !object && !tuple {
            return Some(());
        }
        let mut at = start;
        if object {
            if end - start < 8 {
                return None;
            }
            if ty != format!("{ATOM}Blank") {
                reference(data, at, mapper, out);
            }
            reference(data, at + 4, mapper, out);
            at += 8;
        }
        while at < end {
            if object {
                if end - at < 8 {
                    return None;
                }
                reference(data, at, mapper, out);
                reference(data, at + 4, mapper, out);
                at += 8;
            }
            if end - at < 8 {
                return None;
            }
            let size = word(data, at)? as usize;
            let child_type = mapper.unmap(word(data, at + 4)?)?;
            reference(data, at + 4, mapper, out);
            let child = at + 8;
            let child_end = child.checked_add(size)?;
            if child_end > end {
                return None;
            }
            body(data, child, child_end, &child_type, mapper, out, depth + 1)?;
            at = child.checked_add(padded(size)?)?;
        }
        Some(())
    }
    let mut out = Vec::new();
    if body(data, 0, data.len(), ty, mapper, &mut out, 0).is_none() {
        out.clear();
    }
    out
}

pub fn restored_bytes(entry: &StateEntry, mapper: &UridMapper) -> Vec<u8> {
    let mut bytes = entry.value.clone();
    for (offset, uri) in &entry.urid_references {
        if let Some(dest) = offset
            .checked_add(4)
            .and_then(|end| bytes.get_mut(*offset..end))
        {
            dest.copy_from_slice(&mapper.map(uri).to_ne_bytes());
        }
    }
    bytes
}
