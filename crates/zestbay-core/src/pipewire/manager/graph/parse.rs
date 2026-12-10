use super::*;

pub(crate) fn owned_node_tags(
    node_name: &str,
    media_class: &str,
) -> (Option<SubgraphTag>, Option<String>) {
    if let Some(rest) = node_name.strip_prefix("zestbay.subgraph.") {
        let (id, suffix) = rest.split_once('.').unwrap_or((rest, ""));
        let device = media_class == "Audio/Sink" || media_class == "Audio/Source";
        let (role, side) = match suffix {
            "in" => (
                SubgraphRole::In,
                if device {
                    SubgraphSide::External
                } else {
                    SubgraphSide::Both
                },
            ),
            "in.int" => (SubgraphRole::In, SubgraphSide::Internal),
            "out" => (
                SubgraphRole::Out,
                if device {
                    SubgraphSide::External
                } else {
                    SubgraphSide::Both
                },
            ),
            "out.int" => (SubgraphRole::Out, SubgraphSide::Internal),
            _ => return (None, None),
        };
        if id.is_empty() {
            return (None, None);
        }
        return (
            Some(SubgraphTag {
                id: id.to_string(),
                role,
                side,
            }),
            None,
        );
    }
    if let Some(rest) = node_name.strip_prefix("zestbay.vdev.") {
        let id = rest.split('.').next().unwrap_or("");
        if !id.is_empty() {
            return (None, Some(id.to_string()));
        }
    }
    (None, None)
}

pub(crate) fn parse_node(global: &GlobalObject<&DictRef>) -> Option<Node> {
    let props = global.props.as_ref()?;

    let name = props.prop("node.name").unwrap_or_default().to_string();
    let description = props
        .prop("node.description")
        .or_else(|| props.prop("node.nick"))
        .unwrap_or_default()
        .to_string();
    let media_class = props.prop("media.class").unwrap_or_default().to_string();

    let effective_class = effective_media_class(props, &media_class);
    let media_type = media_type_of(&effective_class);

    let is_plugin = props.prop("zestbay.plugin.instance_id").is_some();

    let node_type = node_type_of(is_plugin, &effective_class);

    let is_jack = props
        .prop("client.api")
        .map(|v| v == "jack")
        .unwrap_or(false);
    let is_bridge = effective_class.contains("Bridge");
    let is_virtual = props
        .prop("node.virtual")
        .map(|v| v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
        || (matches!(node_type, Some(NodeType::Sink) | Some(NodeType::Source))
            && props.prop("device.id").is_none()
            && !is_jack
            && !is_bridge);

    let (subgraph, vdev_id) = owned_node_tags(&name, &media_class);
    let node_type = match &subgraph {
        Some(tag) if tag.side == SubgraphSide::Both => Some(NodeType::Duplex),
        _ => node_type,
    };

    Some(Node {
        id: global.id,
        name,
        description,
        media_type,
        node_type,
        is_virtual,
        is_jack,
        is_bridge,
        ready: true,
        subgraph,
        vdev_id,
        link_group: props
            .prop("node.link-group")
            .filter(|g| !g.is_empty())
            .map(str::to_string),
        media_name: String::new(),
        volume: None,
        hw_volume: None,
        device_id: props.prop("device.id").and_then(|d| d.parse().ok()),
    })
}

fn effective_media_class(props: &DictRef, media_class: &str) -> String {
    if !media_class.is_empty() {
        media_class.to_string()
    } else {
        let mt = props.prop("media.type").unwrap_or_default();
        let mc = props.prop("media.category").unwrap_or_default();
        if !mt.is_empty() || !mc.is_empty() {
            format!("{}/{}", mt, mc)
        } else {
            String::new()
        }
    }
}

fn media_type_of(effective_class: &str) -> Option<MediaType> {
    if effective_class.contains("Audio") {
        Some(MediaType::Audio)
    } else if effective_class.contains("Video") {
        Some(MediaType::Video)
    } else if effective_class.contains("Midi") {
        Some(MediaType::Midi)
    } else {
        None
    }
}

fn node_type_of(is_plugin: bool, effective_class: &str) -> Option<NodeType> {
    if is_plugin {
        Some(NodeType::Plugin)
    } else if effective_class.contains("Sink") {
        Some(NodeType::Sink)
    } else if effective_class.contains("Source") && !effective_class.contains("Stream") {
        Some(NodeType::Source)
    } else if effective_class.contains("Stream/Output") || effective_class.contains("Playback") {
        Some(NodeType::StreamOutput)
    } else if effective_class.contains("Stream/Input") || effective_class.contains("Record") {
        Some(NodeType::StreamInput)
    } else if effective_class.contains("Duplex") || effective_class.contains("Bridge") {
        Some(NodeType::Duplex)
    } else {
        None
    }
}

pub(crate) fn port_media_type(
    format_dsp: Option<&str>,
    name: &str,
    node_media_type: impl FnOnce() -> Option<MediaType>,
) -> Option<MediaType> {
    match format_dsp.map(|s| s.to_ascii_lowercase()) {
        Some(dsp) if dsp.contains("midi") || dsp.contains("ump") => Some(MediaType::Midi),
        Some(dsp) if dsp.contains("audio") => Some(MediaType::Audio),
        _ if name.starts_with("midi_") => Some(MediaType::Midi),
        _ => node_media_type(),
    }
}

pub(crate) fn parse_port(global: &GlobalObject<&DictRef>, graph: &Arc<GraphState>) -> Option<Port> {
    let props = global.props.as_ref()?;

    let node_id: ObjectId = match props.prop("node.id") {
        Some(v) => match v.parse() {
            Ok(id) => id,
            Err(_) => {
                log::debug!("Port {}: failed to parse node.id {:?}", global.id, v);
                return None;
            }
        },
        None => {
            log::debug!("Port {}: missing node.id property", global.id);
            return None;
        }
    };
    let name = props.prop("port.name").unwrap_or_default().to_string();
    let channel = props.prop("audio.channel").map(String::from);
    let physical_index = props.prop("port.physical").and_then(|s| s.parse().ok());

    let direction = port_direction(global, props, node_id, &name)?;

    let media_type = port_media_type(props.prop("format.dsp"), &name, || {
        graph.get_node(node_id).and_then(|n| n.media_type)
    });
    let port_group = props.prop("port.group").map(String::from);
    let port_alias = props.prop("port.alias").map(String::from);

    Some(Port {
        id: global.id,
        node_id,
        name,
        direction,
        media_type,
        channel,
        physical_index,
        port_group,
        port_alias,
    })
}

fn port_direction(
    global: &GlobalObject<&DictRef>,
    props: &DictRef,
    node_id: ObjectId,
    name: &str,
) -> Option<PortDirection> {
    let direction = match props.prop("port.direction") {
        Some("in") => PortDirection::Input,
        Some("out") => PortDirection::Output,
        Some(other) => {
            log::debug!(
                "Port {} (node {}): unknown port.direction {:?}",
                global.id,
                node_id,
                other
            );
            return None;
        }
        None => {
            if name.starts_with("input") || name.starts_with("playback") {
                log::debug!(
                    "Port {} (node {}): missing port.direction, inferred Input from name {:?}",
                    global.id,
                    node_id,
                    name
                );
                PortDirection::Input
            } else if name.starts_with("output")
                || name.starts_with("capture")
                || name.starts_with("monitor")
            {
                log::debug!(
                    "Port {} (node {}): missing port.direction, inferred Output from name {:?}",
                    global.id,
                    node_id,
                    name
                );
                PortDirection::Output
            } else {
                log::warn!(
                    "Port {} (node {}): missing port.direction, cannot infer from name {:?}. Props: {:?}",
                    global.id,
                    node_id,
                    name,
                    props_to_debug(props)
                );
                return None;
            }
        }
    };
    Some(direction)
}

pub(crate) trait SafeProps {
    fn pairs(&self) -> impl Iterator<Item = (&str, &str)>;

    fn prop(&self, key: &str) -> Option<&str> {
        self.pairs().find(|(k, _)| *k == key).map(|(_, v)| v)
    }
}

impl SafeProps for DictRef {
    fn pairs(&self) -> impl Iterator<Item = (&str, &str)> {
        let raw = self.as_raw();
        let items: &[libspa::sys::spa_dict_item] = if raw.items.is_null() {
            &[]
        } else {
            unsafe { std::slice::from_raw_parts(raw.items, raw.n_items as usize) }
        };
        items.iter().filter_map(|item| {
            if item.key.is_null() || item.value.is_null() {
                return None;
            }
            let k = unsafe { std::ffi::CStr::from_ptr(item.key) }.to_str().ok()?;
            let v = unsafe { std::ffi::CStr::from_ptr(item.value) }.to_str().ok()?;
            Some((k, v))
        })
    }
}

pub(crate) fn props_to_debug(props: &DictRef) -> Vec<(String, String)> {
    props
        .pairs()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

pub(crate) fn parse_link_from_props(global: &GlobalObject<&DictRef>) -> Option<Link> {
    let props = global.props.as_ref()?;

    Some(Link {
        id: global.id,
        output_node_id: props.prop("link.output.node")?.parse().ok()?,
        output_port_id: props.prop("link.output.port")?.parse().ok()?,
        input_node_id: props.prop("link.input.node")?.parse().ok()?,
        input_port_id: props.prop("link.input.port")?.parse().ok()?,
        active: false,
    })
}

#[cfg(test)]
mod owned_tag_tests {
    use super::*;

    #[test]
    fn owned_tags_from_node_names() {
        let (t, v) = owned_node_tags("zestbay.subgraph.sg-1a.in", "");
        assert_eq!(
            t,
            Some(SubgraphTag {
                id: "sg-1a".into(),
                role: SubgraphRole::In,
                side: SubgraphSide::Both
            })
        );
        assert!(v.is_none());
        let (t, _) = owned_node_tags("zestbay.subgraph.sg-1a.in", "Audio/Sink");
        assert_eq!(t.unwrap().side, SubgraphSide::External);
        let (t, _) = owned_node_tags("zestbay.subgraph.sg-1a.out.int", "Stream/Input/Audio");
        let t = t.unwrap();
        assert_eq!(
            (t.role, t.side),
            (SubgraphRole::Out, SubgraphSide::Internal)
        );
        assert_eq!(
            owned_node_tags("zestbay.vdev.vd-9.out", "Stream/Output/Audio")
                .1
                .as_deref(),
            Some("vd-9")
        );
        assert_eq!(
            owned_node_tags("zestbay.vdev.vd-9", "Audio/Sink")
                .1
                .as_deref(),
            Some("vd-9")
        );
        assert_eq!(
            owned_node_tags("alsa_output.pci", "Audio/Sink"),
            (None, None)
        );
        assert_eq!(
            owned_node_tags("zestbay.subgraph.sg-1.weird", ""),
            (None, None)
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn port_media_type_detection() {
        let none = || None;
        let audio = || Some(MediaType::Audio);
        assert_eq!(
            port_media_type(Some("8 bit raw midi"), "x", audio),
            Some(MediaType::Midi)
        );
        assert_eq!(
            port_media_type(Some("32 bit raw UMP"), "x", audio),
            Some(MediaType::Midi)
        );
        assert_eq!(
            port_media_type(Some("32 bit float mono audio"), "midi_in", none),
            Some(MediaType::Audio)
        );
        assert_eq!(
            port_media_type(None, "midi_in", audio),
            Some(MediaType::Midi)
        );
        assert_eq!(
            port_media_type(None, "in_FL", audio),
            Some(MediaType::Audio)
        );
        assert_eq!(port_media_type(None, "in_FL", none), None);
    }
}
