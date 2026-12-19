use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use iced::Color;
use iced::widget::svg;

pub use super::glyph_data::*;

use super::theme::to_hex;

fn document(glyph: &Glyph, degrees: i32) -> String {
    let vb = glyph.view_box;
    let turn = match degrees {
        0 => String::new(),
        _ => format!(" transform=\"rotate({degrees} {0} {0})\"", vb / 2.0),
    };
    if glyph.fill {
        format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {vb} {vb}\" width=\"{vb}\" height=\"{vb}\"><path d=\"{}\" fill=\"#000000\"{turn}/></svg>",
            glyph.path
        )
    } else {
        format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {vb} {vb}\" width=\"{vb}\" height=\"{vb}\"><path d=\"{}\" fill=\"none\" stroke=\"#000000\" stroke-width=\"{}\" stroke-linecap=\"round\" stroke-linejoin=\"round\"{turn}/></svg>",
            glyph.path, glyph.stroke
        )
    }
}

pub fn handle(name: &str) -> Option<svg::Handle> {
    static CACHE: OnceLock<HashMap<&'static str, svg::Handle>> = OnceLock::new();
    CACHE
        .get_or_init(|| {
            GLYPHS
                .iter()
                .map(|g| (g.name, svg::Handle::from_memory(document(g, 0).into_bytes())))
                .collect()
        })
        .get(name)
        .cloned()
}

pub fn turned_handle(name: &str, degrees: i32) -> Option<svg::Handle> {
    static CACHE: OnceLock<Mutex<HashMap<(&'static str, i32), svg::Handle>>> = OnceLock::new();
    let degrees = degrees.rem_euclid(360);
    if degrees == 0 {
        return handle(name);
    }
    let glyph = GLYPHS.iter().find(|g| g.name == name)?;
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let mut cache = cache.lock().unwrap_or_else(|e| e.into_inner());
    let handle = cache
        .entry((glyph.name, degrees))
        .or_insert_with(|| svg::Handle::from_memory(document(glyph, degrees).into_bytes()));
    Some(handle.clone())
}

type LogoCache = Mutex<HashMap<(String, String, bool), svg::Handle>>;

pub fn logo_handle(lime: Color, orange: Color, with_name: bool) -> svg::Handle {
    static CACHE: OnceLock<LogoCache> = OnceLock::new();
    let key = (to_hex(lime), to_hex(orange), with_name);
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let mut cache = cache.lock().unwrap_or_else(|e| e.into_inner());
    cache
        .entry(key.clone())
        .or_insert_with(|| {
            let [x, y, w, h] = if with_name { LOGO_FULL_BOX } else { LOGO_MARK_BOX };
            let mut paths = format!(
                "<path d=\"{LOGO_LIME_PATH}\" fill=\"{}\"/><path d=\"{LOGO_ORANGE_PATH}\" fill=\"{}\"/>",
                key.0, key.1
            );
            if with_name {
                paths.push_str(&format!(
                    "<path d=\"{LOGO_WORD_LIME_PATH}\" fill=\"{}\"/><path d=\"{LOGO_WORD_ORANGE_PATH}\" fill=\"{}\"/>",
                    key.0, key.1
                ));
            }
            let doc = format!(
                "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"{x} {y} {w} {h}\" width=\"{w}\" height=\"{h}\">{paths}</svg>"
            );
            svg::Handle::from_memory(doc.into_bytes())
        })
        .clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_glyph_has_a_handle() {
        for glyph in GLYPHS {
            assert!(handle(glyph.name).is_some(), "{}", glyph.name);
            assert!(!glyph.path.is_empty());
        }
        assert!(handle("chevronRight").is_some());
        assert!(handle("nope").is_none());
    }

    #[test]
    fn a_turned_glyph_is_drawn_turned() {
        let glyph = GLYPHS.iter().find(|g| g.name == "chevronRight").expect("the arrow exists");
        assert!(document(glyph, 90).contains("transform=\"rotate(90 4 4)\""));
        assert!(!document(glyph, 0).contains("transform"));
        assert_eq!(turned_handle("chevronRight", 360), handle("chevronRight"));
        assert_eq!(turned_handle("chevronRight", -90), turned_handle("chevronRight", 270));
        assert_ne!(turned_handle("chevronRight", 90), handle("chevronRight"));
        assert!(turned_handle("nope", 90).is_none());
    }
}
