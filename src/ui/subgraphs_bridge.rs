use std::collections::{HashMap, HashSet};
use std::pin::Pin;
use std::time::{Duration, Instant};

use cxx_qt::CxxQtType;
use cxx_qt_lib::QString;

use super::*;
use crate::patchbay::EndpointMap;
use crate::pipewire::OwnedNodeSpec;

#[path = "subgraphs_bridge/bypass.rs"]
mod bypass;
#[path = "subgraphs_bridge/create.rs"]
mod create;
#[path = "subgraphs_bridge/dialog_config.rs"]
mod dialog_config;
#[path = "subgraphs_bridge/dissolve.rs"]
mod dissolve;
#[path = "subgraphs_bridge/persistence.rs"]
mod persistence;
#[path = "subgraphs_bridge/port_mapping.rs"]
mod port_mapping;
#[path = "subgraphs_bridge/qml_json.rs"]
mod qml_json;
#[path = "subgraphs_bridge/rewiring.rs"]
mod rewiring;
#[path = "subgraphs_bridge/template.rs"]
mod template;
#[path = "subgraphs_bridge/template_insert.rs"]
mod template_insert;
#[path = "subgraphs_bridge/template_library.rs"]
mod template_library;
#[path = "subgraphs_bridge/update.rs"]
mod update;
#[path = "subgraphs_bridge/view.rs"]
mod view;
#[path = "subgraphs_bridge/virtual_devices.rs"]
mod virtual_devices;

use port_mapping::*;
use template::*;
