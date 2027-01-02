use zestbay_ctl::{PluginAction, Request, Switch, TrayLook, VdevKind, WindowAction};

use crate::cli::{
    Command, ExtCommand, PluginCommand, PluginsCommand, RuleCommand, RulesCommand, SessionCommand, SubgraphCommand, SwitchArg,
    VdevCommand,
};

#[cfg(test)]
mod tests;

pub(crate) fn request_for(command: Command) -> Result<Request, String> {
    Ok(match command {
        Command::Status => Request::Status,
        Command::Nodes => Request::Nodes,
        Command::Node { node } => Request::Node { node },
        Command::Links => Request::Links,
        Command::Connect { output, input } => Request::Connect { output, input },
        Command::Disconnect { from, to } => Request::Disconnect { from, to },
        Command::Volume { node, value, hw } => Request::Volume { node, value, hw },
        Command::Mute { node, state, hw } => Request::Mute {
            node,
            state: state.map(Switch::from).unwrap_or(Switch::Toggle),
            hw,
        },
        Command::Master { value, mute, set, clear } => master_request(value, mute, set, clear),
        Command::Tempo { bpm, signature, follow, tap } => Request::Tempo {
            bpm,
            signature,
            follow: follow.map(Switch::from),
            tap,
        },
        Command::Tray { node, state, style, color, letter } => Request::Tray {
            node,
            state: state.map(Switch::from),
            look: TrayLook { style, color, letter },
        },
        Command::Default { node, clear } => Request::Default { node, clear },
        Command::Plugins { action } => plugins_request(action.unwrap_or(PluginsCommand::List)),
        Command::Plugin { action } => plugin_request(action),
        Command::Param { plugin, param, value, .. } => match param {
            None => Request::Params { plugin },
            Some(param) => Request::Param { plugin, param, value },
        },
        Command::Preset { plugin, name, save } => match (name, save) {
            (None, _) => Request::Presets { plugin },
            (Some(name), false) => Request::PresetLoad { plugin, name },
            (Some(name), true) => Request::PresetSave { plugin, name },
        },
        Command::Rules { action } => rules_request(action.unwrap_or(RulesCommand::List))?,
        Command::Rule { action } => rule_request(action),
        Command::Sessions => Request::Sessions,
        Command::Session { action } => session_request(action.unwrap_or(SessionCommand::Show)),
        Command::Subgraph { action } => subgraph_request(action.unwrap_or(SubgraphCommand::List)),
        Command::Vdev { action } => vdev_request(action.unwrap_or(VdevCommand::List)),
        Command::Ext { action } => ext_request(action.unwrap_or(ExtCommand::List)),
        Command::Watch { events } => Request::Subscribe { events },
        Command::Notify { title, body } => Request::Notify { title, body: body.unwrap_or_default() },
        Command::Show => Request::Window { action: WindowAction::Show },
        Command::Hide => Request::Window { action: WindowAction::Hide },
        Command::Toggle => Request::Window { action: WindowAction::Toggle },
        Command::Quit => Request::Quit,
        Command::Restart { .. } => Request::Restart,
        Command::Completions { .. } => unreachable!(),
    })
}

fn master_request(value: Option<String>, mute: Option<SwitchArg>, set: Option<String>, clear: bool) -> Request {
    match (mute, set) {
        (Some(state), _) => Request::MasterMute { state: state.into() },
        (None, Some(node)) => Request::MasterTarget { node: Some(node), clear: false },
        (None, None) if clear => Request::MasterTarget { node: None, clear: true },
        (None, None) => Request::Master { value },
    }
}

fn plugins_request(action: PluginsCommand) -> Request {
    match action {
        PluginsCommand::List => Request::Plugins,
        PluginsCommand::Search { query, format } => Request::Catalog { query, format },
        PluginsCommand::Rescan => Request::Rescan,
    }
}

fn plugin_request(action: PluginCommand) -> Request {
    match action {
        PluginCommand::Add { query, format } => Request::PluginAdd { query, format },
        PluginCommand::Remove { plugin } => Request::PluginRemove { plugin },
        PluginCommand::Show { plugin } => Request::PluginShow { plugin },
        PluginCommand::Enable { plugin } => Request::PluginState { plugin, action: PluginAction::Enable },
        PluginCommand::Disable { plugin } => Request::PluginState { plugin, action: PluginAction::Disable },
        PluginCommand::Toggle { plugin } => Request::PluginState { plugin, action: PluginAction::Toggle },
        PluginCommand::Bypass { plugin } => Request::PluginState { plugin, action: PluginAction::Bypass },
        PluginCommand::Unbypass { plugin } => Request::PluginState { plugin, action: PluginAction::Unbypass },
        PluginCommand::Start { plugin } => Request::PluginState { plugin, action: PluginAction::Start },
        PluginCommand::Ui { plugin } => Request::PluginUi { plugin },
        PluginCommand::Learn { plugin, param, .. } => Request::PluginLearn { plugin, param },
        PluginCommand::Volume { plugin, param, scale, max, mute_mode, mute_switch, clear } => Request::PluginVolume {
            plugin,
            param,
            scale,
            clear,
            options: zestbay_ctl::VolumeOptions { max, mute: mute_mode, mute_switch },
        },
    }
}

fn rules_request(action: RulesCommand) -> Result<Request, String> {
    Ok(match action {
        RulesCommand::List => Request::Rules,
        RulesCommand::On => Request::RulesSet { state: Switch::On },
        RulesCommand::Off => Request::RulesSet { state: Switch::Off },
        RulesCommand::Toggle => Request::RulesSet { state: Switch::Toggle },
        RulesCommand::Exclusive { state } => Request::Exclusive { state: state.map(Switch::from) },
        RulesCommand::Apply => Request::RulesApply,
        RulesCommand::Snapshot { yes } => {
            if !yes {
                return Err("snapshot replaces every rule with the current connections; run it again with --yes to go ahead".into());
            }
            Request::RulesSnapshot
        }
    })
}

fn rule_request(action: RuleCommand) -> Request {
    match action {
        RuleCommand::Enable { id } => Request::RuleSet { id, state: Switch::On },
        RuleCommand::Disable { id } => Request::RuleSet { id, state: Switch::Off },
        RuleCommand::Toggle { id } => Request::RuleSet { id, state: Switch::Toggle },
        RuleCommand::Remove { id } => Request::RuleRemove { id },
    }
}

fn session_request(action: SessionCommand) -> Request {
    match action {
        SessionCommand::Show => Request::Sessions,
        SessionCommand::Switch { name } => Request::SessionSwitch { name },
        SessionCommand::Create { name } => Request::SessionCreate { name },
        SessionCommand::Rename { name, new_name } => Request::SessionRename { name, new_name },
        SessionCommand::Duplicate { name, new_name } => Request::SessionDuplicate { name, new_name },
        SessionCommand::Delete { name } => Request::SessionDelete { name },
    }
}

fn subgraph_request(action: SubgraphCommand) -> Request {
    match action {
        SubgraphCommand::List => Request::Subgraphs,
        SubgraphCommand::Bypass { subgraph, state } => Request::SubgraphBypass {
            subgraph,
            state: state.map(Switch::from).unwrap_or(Switch::On),
        },
        SubgraphCommand::Unbypass { subgraph } => Request::SubgraphBypass { subgraph, state: Switch::Off },
        SubgraphCommand::Disable { subgraph } => Request::SubgraphOff { subgraph, state: Switch::On },
        SubgraphCommand::Enable { subgraph } => Request::SubgraphOff { subgraph, state: Switch::Off },
        SubgraphCommand::Toggle { subgraph } => Request::SubgraphOff { subgraph, state: Switch::Toggle },
    }
}

fn ext_request(action: ExtCommand) -> Request {
    match action {
        ExtCommand::List => Request::Extensions,
        ExtCommand::Enable { extension } => Request::ExtensionSet { extension, state: Switch::On },
        ExtCommand::Disable { extension } => Request::ExtensionSet { extension, state: Switch::Off },
        ExtCommand::Restart { extension } => Request::ExtensionRestart { extension },
        ExtCommand::Run { extension, action } => Request::ExtensionRun { extension, action },
        ExtCommand::Search { query, refresh } => Request::ExtensionMarket {
            query: (!query.is_empty()).then(|| query.join(" ")),
            refresh,
        },
        ExtCommand::Install { extension } => Request::ExtensionInstall { extension },
        ExtCommand::Uninstall { extension } => Request::ExtensionUninstall { extension },
    }
}

fn vdev_request(action: VdevCommand) -> Request {
    match action {
        VdevCommand::List => Request::Vdevs,
        VdevCommand::Add { name, source, channels } => Request::VdevAdd {
            name,
            kind: if source { VdevKind::Source } else { VdevKind::Sink },
            channels,
        },
        VdevCommand::Set { vdev, name, channels } => Request::VdevSet { vdev, name, channels },
        VdevCommand::Remove { vdev } => Request::VdevRemove { vdev },
    }
}
