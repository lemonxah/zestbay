use super::filter::FilterNode;

pub type ClapFilterNode = FilterNode<crate::clap::host::ClapPluginInstance>;
pub type Vst3FilterNode = FilterNode<crate::vst3::host::Vst3PluginInstance>;
pub type Vst2FilterNode = FilterNode<crate::vst2::host::Vst2PluginInstance>;
pub type Lv2FilterNode = FilterNode<crate::lv2::host::Lv2PluginInstance>;
pub type LadspaFilterNode = FilterNode<crate::ladspa::host::LadspaPluginInstance>;
