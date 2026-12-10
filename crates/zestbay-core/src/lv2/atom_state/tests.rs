use super::*;
fn fixture(mapper: &UridMapper) -> StateEntry {
    fn word(out: &mut Vec<u8>, value: u32) {
        out.extend(value.to_ne_bytes());
    }
    fn property(out: &mut Vec<u8>, mapper: &UridMapper, key: &str, value: &str) {
        word(out, mapper.map(key));
        word(out, 0);
        word(out, (value.len() + 1) as u32);
        word(out, mapper.map(&format!("{ATOM}String")));
        out.extend(value.as_bytes());
        out.push(0);
        while !out.len().is_multiple_of(8) {
            out.push(0);
        }
    }
    let mut body = Vec::new();
    word(&mut body, 0);
    word(
        &mut body,
        mapper.map("http://lsp-plug.in/types/lv2/KVTEntry"),
    );
    property(
        &mut body,
        mapper,
        "http://lsp-plug.in/types/lv2/KVTEntry#key",
        "/channel/1/name",
    );
    property(
        &mut body,
        mapper,
        "http://lsp-plug.in/types/lv2/KVTEntry#value",
        "Vocals 🎤",
    );
    let mut data = Vec::new();
    word(&mut data, body.len() as u32);
    word(&mut data, mapper.map(&format!("{ATOM}Object")));
    data.extend(body);
    StateEntry {
        key_uri: "http://lsp-plug.in/plugins/lv2/mixer_x4_stereo/KVT".into(),
        type_uri: format!("{ATOM}Tuple"),
        urid_references: references(&data, &format!("{ATOM}Tuple"), mapper),
        value: data,
        flags: 3,
    }
}
#[test]
fn labels_survive_json_and_different_urid_order_without_renaming_ports() {
    let mapper = UridMapper::new();
    let entry = fixture(&mapper);
    let json = serde_json::to_string(&entry).unwrap();
    let saved: StateEntry = serde_json::from_str(&json).unwrap();
    let saved_slice = std::slice::from_ref(&saved);
    let uri = "http://lsp-plug.in/plugins/lv2/mixer_x4_stereo";
    assert_eq!(
        port_label(uri, saved_slice, "input_2").as_deref(),
        Some("Vocals 🎤 L")
    );
    assert_eq!(
        port_label(uri, saved_slice, "input_3").as_deref(),
        Some("Vocals 🎤 R")
    );
    assert!(port_label(uri, saved_slice, "input_0").is_none());
    assert!(port_label(uri, saved_slice, "output_0").is_none());
    assert!(port_label("urn:unrelated", saved_slice, "input_2").is_none());
    let next = UridMapper::new();
    next.map("urn:allocated-before-plugin");
    let restored = restored_bytes(&saved, &next);
    assert_ne!(restored, saved.value);
    let refs = references(&restored, &saved.type_uri, &next);
    assert_eq!(refs, saved.urid_references);
    let resaved = StateEntry {
        value: restored,
        urid_references: refs,
        ..saved
    };
    assert_eq!(
        port_label(uri, &[resaved], "input_2").as_deref(),
        Some("Vocals 🎤 L")
    );
}
#[test]
fn malformed_atom_data_does_not_panic_or_patch_arbitrary_bytes() {
    let mapper = UridMapper::new();
    let entry = fixture(&mapper);
    for end in 0..entry.value.len() {
        let mut broken = entry.clone();
        broken.value.truncate(end);
        assert!(references(&broken.value, &broken.type_uri, &mapper).is_empty());
        assert!(
            port_label(
                "http://lsp-plug.in/plugins/lv2/mixer_x4_stereo",
                &[broken],
                "input_2"
            )
            .is_none()
        );
    }
}

#[test]
#[ignore = "requires installed LSP Mixer x4 Stereo LV2 plugin"]
fn installed_lsp_mixer_restores_channel_labels() {
    use crate::lv2::{host::Lv2PluginInstance, scanner, types::PluginPortType};
    use std::sync::Arc;
    let uri = "http://lsp-plug.in/plugins/lv2/mixer_x4_stereo";
    let world = lilv::World::with_load_all();
    let plugin = world
        .plugins()
        .iter()
        .find(|p| p.uri().as_uri() == Some(uri))
        .expect("installed LSP mixer");
    let info = scanner::scan_plugins_with_world(&world)
        .into_iter()
        .find(|p| p.uri == uri)
        .unwrap();
    let inputs: Vec<_> = info
        .ports
        .iter()
        .filter(|p| p.port_type == PluginPortType::AudioInput)
        .map(|p| p.symbol.as_str())
        .collect();
    assert_eq!(&inputs[..4], &["in_l", "in_r", "in_1l", "in_1r"]);
    let mut saved = vec![fixture(&UridMapper::new())];
    for cycle in 0..2 {
        let mapper = Arc::new(UridMapper::new());
        for id in 0..(31 + cycle * 19) {
            mapper.map(&format!("urn:zestbay:test:unrelated:{id}"));
        }
        let instance =
            unsafe { Lv2PluginInstance::new(&world, &plugin, &info, 48000.0, 256, &mapper) }
                .unwrap();
        unsafe {
            instance.restore_state(&saved);
        }
        saved = unsafe { instance.save_state() }.expect("LSP state save");
        assert_eq!(
            port_label(uri, &saved, "input_2").as_deref(),
            Some("Vocals 🎤 L")
        );
        assert_eq!(
            port_label(uri, &saved, "input_3").as_deref(),
            Some("Vocals 🎤 R")
        );
        saved = serde_json::from_slice(&serde_json::to_vec(&saved).unwrap()).unwrap();
        drop(instance);
    }
}
