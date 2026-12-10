use std::collections::HashMap;
use std::io::Cursor;

use libspa::pod::deserialize::PodDeserializer;
use libspa::pod::serialize::PodSerializer;
use libspa::pod::{Object, Property, Value, ValueArray};
use libspa::sys;

use super::types::{DeviceProfile, NodeVolume, ObjectId};

#[derive(Debug, Clone, PartialEq)]
pub struct RouteVolume {
    pub index: i32,
    pub device: i32,
    pub volume: NodeVolume,
}

#[derive(Debug, Default)]
pub struct NodeMix {
    pub device: Option<(ObjectId, i32)>,
    pub alsa: Option<(u32, u32, bool)>,
    pub props: Option<NodeVolume>,
    pub title: String,
    pub has_app: bool,
    pub link_group: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum VolumeTarget {
    Node(ObjectId),
    Route {
        device_id: ObjectId,
        index: i32,
        device: i32,
    },
}

#[derive(Debug, Default)]
pub struct Mixer {
    pub nodes: HashMap<ObjectId, NodeMix>,
    pub routes: HashMap<ObjectId, Vec<RouteVolume>>,
}

impl Mixer {
    fn route_for(&self, node: &NodeMix) -> Option<(ObjectId, &RouteVolume)> {
        let (device_id, card_device) = node.device?;
        self.routes
            .get(&device_id)?
            .iter()
            .find(|r| r.device == card_device)
            .map(|r| (device_id, r))
    }

    pub fn effective(&self, id: ObjectId) -> Option<(VolumeTarget, NodeVolume)> {
        let node = self.nodes.get(&id)?;
        if let Some((device_id, route)) = self.route_for(node) {
            return Some((
                VolumeTarget::Route {
                    device_id,
                    index: route.index,
                    device: route.device,
                },
                route.volume.clone(),
            ));
        }
        node.props.clone().map(|v| (VolumeTarget::Node(id), v))
    }

    pub fn controls_hardware(&self, id: ObjectId) -> bool {
        self.nodes.get(&id).is_some_and(|n| n.alsa.is_some())
    }

    pub fn nodes_on_device(&self, device_id: ObjectId) -> Vec<ObjectId> {
        self.nodes
            .iter()
            .filter(|(_, n)| n.device.map(|(d, _)| d) == Some(device_id))
            .map(|(id, _)| *id)
            .collect()
    }

    pub fn set_route(&mut self, device_id: ObjectId, index: u32, route: RouteVolume) {
        let list = self.routes.entry(device_id).or_default();
        if index == 0 {
            list.clear();
        }
        list.retain(|r| r.device != route.device);
        list.push(route);
    }
}

pub fn scaled(volume: &NodeVolume, cubic_target: f32) -> Vec<f32> {
    let target = cubic_target.clamp(0.0, 1.0).powi(3);
    let max = volume.channels.iter().copied().fold(0.0f32, f32::max);
    if max <= f32::EPSILON {
        return vec![target; volume.channels.len()];
    }
    volume.channels.iter().map(|c| c / max * target).collect()
}

fn decode(bytes: &[u8]) -> Option<Value> {
    PodDeserializer::deserialize_any_from(bytes)
        .ok()
        .map(|(_, v)| v)
}

fn volume_from_props(props: &Object) -> Option<NodeVolume> {
    let mut channels = None;
    let mut mute = false;
    for p in &props.properties {
        match (p.key, &p.value) {
            (sys::SPA_PROP_channelVolumes, Value::ValueArray(ValueArray::Float(v))) => {
                channels = Some(v.clone())
            }
            (sys::SPA_PROP_mute, Value::Bool(b)) => mute = *b,
            _ => {}
        }
    }
    channels
        .filter(|c| !c.is_empty())
        .map(|channels| NodeVolume { channels, mute })
}

pub fn parse_props(bytes: &[u8]) -> Option<NodeVolume> {
    match decode(bytes)? {
        Value::Object(obj) => volume_from_props(&obj),
        _ => None,
    }
}

pub fn parse_route(bytes: &[u8]) -> Option<RouteVolume> {
    let Value::Object(obj) = decode(bytes)? else {
        return None;
    };
    let mut index = None;
    let mut device = None;
    let mut volume = None;
    for p in &obj.properties {
        match (p.key, &p.value) {
            (sys::SPA_PARAM_ROUTE_index, Value::Int(i)) => index = Some(*i),
            (sys::SPA_PARAM_ROUTE_device, Value::Int(d)) => device = Some(*d),
            (sys::SPA_PARAM_ROUTE_props, Value::Object(props)) => {
                volume = volume_from_props(props)
            }
            _ => {}
        }
    }
    Some(RouteVolume {
        index: index?,
        device: device?,
        volume: volume?,
    })
}

pub fn parse_profile(bytes: &[u8]) -> Option<DeviceProfile> {
    let Value::Object(obj) = decode(bytes)? else {
        return None;
    };
    let mut index = None;
    let mut name = String::new();
    let mut description = String::new();
    let mut available = 0;
    for p in &obj.properties {
        match (p.key, &p.value) {
            (sys::SPA_PARAM_PROFILE_index, Value::Int(i)) => index = Some(*i),
            (sys::SPA_PARAM_PROFILE_name, Value::String(s)) => name = s.clone(),
            (sys::SPA_PARAM_PROFILE_description, Value::String(s)) => description = s.clone(),
            (sys::SPA_PARAM_PROFILE_available, Value::Id(id)) => available = id.0,
            _ => {}
        }
    }
    Some(DeviceProfile {
        index: index?,
        name,
        description,
        available,
    })
}

pub fn profile_pod(index: i32) -> Option<Vec<u8>> {
    encode(&Value::Object(Object {
        type_: sys::SPA_TYPE_OBJECT_ParamProfile,
        id: sys::SPA_PARAM_Profile,
        properties: vec![
            Property::new(sys::SPA_PARAM_PROFILE_index, Value::Int(index)),
            Property::new(sys::SPA_PARAM_PROFILE_save, Value::Bool(true)),
        ],
    }))
}

fn props_object(id: u32, volume: &NodeVolume) -> Object {
    Object {
        type_: sys::SPA_TYPE_OBJECT_Props,
        id,
        properties: vec![
            Property::new(
                sys::SPA_PROP_channelVolumes,
                Value::ValueArray(ValueArray::Float(volume.channels.clone())),
            ),
            Property::new(sys::SPA_PROP_mute, Value::Bool(volume.mute)),
        ],
    }
}

fn encode(value: &Value) -> Option<Vec<u8>> {
    PodSerializer::serialize(Cursor::new(Vec::new()), value)
        .ok()
        .map(|(c, _)| c.into_inner())
}

pub fn process_latency_pod(samples: u32) -> Option<Vec<u8>> {
    encode(&Value::Object(Object {
        type_: sys::SPA_TYPE_OBJECT_ParamProcessLatency,
        id: sys::SPA_PARAM_ProcessLatency,
        properties: vec![
            Property::new(sys::SPA_PARAM_PROCESS_LATENCY_quantum, Value::Float(0.0)),
            Property::new(sys::SPA_PARAM_PROCESS_LATENCY_rate, Value::Int(samples as i32)),
            Property::new(sys::SPA_PARAM_PROCESS_LATENCY_ns, Value::Long(0)),
        ],
    }))
}

pub fn props_pod(volume: &NodeVolume) -> Option<Vec<u8>> {
    encode(&Value::Object(props_object(sys::SPA_PARAM_Props, volume)))
}

pub fn route_pod(index: i32, device: i32, volume: &NodeVolume) -> Option<Vec<u8>> {
    encode(&Value::Object(Object {
        type_: sys::SPA_TYPE_OBJECT_ParamRoute,
        id: sys::SPA_PARAM_Route,
        properties: vec![
            Property::new(sys::SPA_PARAM_ROUTE_index, Value::Int(index)),
            Property::new(sys::SPA_PARAM_ROUTE_device, Value::Int(device)),
            Property::new(
                sys::SPA_PARAM_ROUTE_props,
                Value::Object(props_object(sys::SPA_PARAM_Route, volume)),
            ),
            Property::new(sys::SPA_PARAM_ROUTE_save, Value::Bool(true)),
        ],
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vol(channels: &[f32], mute: bool) -> NodeVolume {
        NodeVolume {
            channels: channels.to_vec(),
            mute,
        }
    }

    #[test]
    fn props_round_trip() {
        let v = vol(&[0.373_226, 0.2], true);
        let bytes = props_pod(&v).unwrap();
        assert_eq!(parse_props(&bytes), Some(v));
    }

    #[test]
    fn route_round_trip() {
        let v = vol(&[0.5, 0.5], false);
        let bytes = route_pod(3, 1, &v).unwrap();
        assert_eq!(
            parse_route(&bytes),
            Some(RouteVolume {
                index: 3,
                device: 1,
                volume: v
            })
        );
    }

    #[test]
    fn profile_round_trip() {
        let bytes = profile_pod(7).unwrap();
        let parsed = parse_profile(&bytes).unwrap();
        assert_eq!(parsed.index, 7);
    }

    #[test]
    fn cubic_matches_wpctl() {
        assert!((vol(&[0.373_226, 0.373_226], false).level() - 0.72).abs() < 0.001);
    }

    #[test]
    fn scaling_keeps_balance() {
        let out = scaled(&vol(&[1.0, 0.5], false), 0.5);
        assert!((out[0] - 0.125).abs() < 1e-6);
        assert!((out[1] - 0.0625).abs() < 1e-6);
        assert_eq!(scaled(&vol(&[0.0, 0.0], false), 1.0), vec![1.0, 1.0]);
    }

    #[test]
    fn route_wins_over_node_props() {
        let mut m = Mixer::default();
        m.nodes.insert(
            10,
            NodeMix {
                device: Some((92, 0)),
                props: Some(vol(&[0.9], false)),
                ..Default::default()
            },
        );
        assert_eq!(m.effective(10).unwrap().0, VolumeTarget::Node(10));
        m.set_route(
            92,
            0,
            RouteVolume {
                index: 4,
                device: 0,
                volume: vol(&[0.3], false),
            },
        );
        let (target, v) = m.effective(10).unwrap();
        assert_eq!(
            target,
            VolumeTarget::Route {
                device_id: 92,
                index: 4,
                device: 0
            }
        );
        assert_eq!(v.channels, vec![0.3]);
    }
}
