use clap::Parser;

use super::*;
use crate::cli::Cli;

fn parse(args: &[&str]) -> Result<Request, String> {
    let cli = Cli::try_parse_from(std::iter::once("zbctl").chain(args.iter().copied())).map_err(|e| e.to_string())?;
    request_for(cli.command)
}

#[test]
fn commands_map_to_requests() {
    assert_eq!(parse(&["status"]).unwrap(), Request::Status);
    assert_eq!(
        parse(&["volume", "Speakers", "-5%"]).unwrap(),
        Request::Volume { node: "Speakers".into(), value: Some("-5%".into()), hw: false }
    );
    assert_eq!(
        parse(&["mute", "Speakers"]).unwrap(),
        Request::Mute { node: "Speakers".into(), state: Switch::Toggle, hw: false }
    );
    assert_eq!(
        parse(&["param", "eq", "gain", "-3"]).unwrap(),
        Request::Param { plugin: "eq".into(), param: "gain".into(), value: Some("-3".into()) }
    );
    assert_eq!(parse(&["param", "eq"]).unwrap(), Request::Params { plugin: "eq".into() });
    assert_eq!(
        parse(&["preset", "eq", "Warm", "--save"]).unwrap(),
        Request::PresetSave { plugin: "eq".into(), name: "Warm".into() }
    );
    assert_eq!(parse(&["plugins"]).unwrap(), Request::Plugins);
    assert_eq!(parse(&["rules"]).unwrap(), Request::Rules);
    assert_eq!(parse(&["rules", "exclusive"]).unwrap(), Request::Exclusive { state: None });
    assert_eq!(parse(&["session"]).unwrap(), Request::Sessions);
    assert_eq!(
        parse(&["session", "rename", "default", "Studio"]).unwrap(),
        Request::SessionRename { name: "default".into(), new_name: "Studio".into() }
    );
    assert_eq!(
        parse(&["session", "duplicate", "Studio", "Studio backup"]).unwrap(),
        Request::SessionDuplicate { name: "Studio".into(), new_name: "Studio backup".into() }
    );
    assert_eq!(
        parse(&["vdev", "add", "Mic Chain", "--source", "--channels", "1"]).unwrap(),
        Request::VdevAdd { name: "Mic Chain".into(), kind: VdevKind::Source, channels: 1 }
    );
    assert_eq!(parse(&["toggle"]).unwrap(), Request::Window { action: WindowAction::Toggle });
    assert_eq!(parse(&["restart", "--no-wait"]).unwrap(), Request::Restart);
}

#[test]
fn master_and_tray_commands_map_to_requests() {
    assert_eq!(parse(&["master"]).unwrap(), Request::Master { value: None });
    assert_eq!(parse(&["master", "-5%"]).unwrap(), Request::Master { value: Some("-5%".into()) });
    assert_eq!(parse(&["master", "+2dB"]).unwrap(), Request::Master { value: Some("+2dB".into()) });
    assert_eq!(parse(&["master", "--mute"]).unwrap(), Request::MasterMute { state: Switch::Toggle });
    assert_eq!(parse(&["master", "--mute", "on"]).unwrap(), Request::MasterMute { state: Switch::On });
    assert_eq!(
        parse(&["master", "--set", "Loudness"]).unwrap(),
        Request::MasterTarget { node: Some("Loudness".into()), clear: false }
    );
    assert_eq!(parse(&["master", "--clear"]).unwrap(), Request::MasterTarget { node: None, clear: true });
    assert_eq!(parse(&["tray"]).unwrap(), Request::Tray { node: None, state: None, look: TrayLook::default() });
    assert_eq!(
        parse(&["tray", "Speakers", "on"]).unwrap(),
        Request::Tray { node: Some("Speakers".into()), state: Some(Switch::On), look: TrayLook::default() }
    );
    assert_eq!(
        parse(&["tray", "Mic", "--style", "studio-mic", "--color", "#3b82f6", "--letter", "auto"]).unwrap(),
        Request::Tray {
            node: Some("Mic".into()),
            state: None,
            look: TrayLook {
                style: Some("studio-mic".into()),
                color: Some("#3b82f6".into()),
                letter: Some("auto".into()),
            },
        }
    );
    assert!(parse(&["tray", "--style", "mic"]).is_err());
}

#[test]
fn plugin_volume_commands_map_to_requests() {
    assert_eq!(
        parse(&["plugin", "volume", "loud", "volume", "--scale", "db"]).unwrap(),
        Request::PluginVolume {
            plugin: "loud".into(),
            param: Some("volume".into()),
            scale: Some("db".into()),
            clear: false,
            options: Default::default()
        }
    );
    assert_eq!(
        parse(&["plugin", "volume", "loud", "--clear"]).unwrap(),
        Request::PluginVolume { plugin: "loud".into(), param: None, scale: None, clear: true, options: Default::default() }
    );
    assert_eq!(
        parse(&["plugin", "volume", "loud", "--max", "-12", "--mute-mode", "both", "--mute-switch", "enabled"]).unwrap(),
        Request::PluginVolume {
            plugin: "loud".into(),
            param: None,
            scale: None,
            clear: false,
            options: zestbay_ctl::VolumeOptions {
                max: Some("-12".into()),
                mute: Some("both".into()),
                mute_switch: Some("enabled".into())
            }
        }
    );
}

#[test]
fn subgraph_commands_map_to_requests() {
    assert_eq!(parse(&["subgraph"]).unwrap(), Request::Subgraphs);
    assert_eq!(parse(&["subgraphs"]).unwrap(), Request::Subgraphs);
    assert_eq!(
        parse(&["subgraph", "bypass", "Listen"]).unwrap(),
        Request::SubgraphBypass { subgraph: "Listen".into(), state: Switch::On }
    );
    assert_eq!(
        parse(&["subgraph", "bypass", "Listen", "toggle"]).unwrap(),
        Request::SubgraphBypass { subgraph: "Listen".into(), state: Switch::Toggle }
    );
    assert_eq!(
        parse(&["subgraph", "unbypass", "Listen"]).unwrap(),
        Request::SubgraphBypass { subgraph: "Listen".into(), state: Switch::Off }
    );
    assert!(parse(&["subgraph", "bypass"]).is_err());
    assert_eq!(
        parse(&["subgraph", "disable", "Listen"]).unwrap(),
        Request::SubgraphOff { subgraph: "Listen".into(), state: Switch::On }
    );
    assert_eq!(
        parse(&["subgraph", "enable", "Listen"]).unwrap(),
        Request::SubgraphOff { subgraph: "Listen".into(), state: Switch::Off }
    );
    assert_eq!(
        parse(&["subgraph", "toggle", "Listen"]).unwrap(),
        Request::SubgraphOff { subgraph: "Listen".into(), state: Switch::Toggle }
    );
    assert!(!Request::SubgraphOff { subgraph: "x".into(), state: Switch::On }.is_read_only());
    assert!(Request::Subgraphs.is_read_only());
    assert!(!Request::SubgraphBypass { subgraph: "x".into(), state: Switch::On }.is_read_only());
}

#[test]
fn guarded_and_invalid_commands() {
    assert!(parse(&["rules", "snapshot"]).is_err());
    assert_eq!(parse(&["rules", "snapshot", "--yes"]).unwrap(), Request::RulesSnapshot);
    assert!(parse(&["default", "Speakers", "--clear"]).is_err());
    assert!(parse(&["preset", "eq", "--save"]).is_err());
    assert!(parse(&["vdev", "add", "X", "--channels", "0"]).is_err());
    assert!(parse(&["frobnicate"]).is_err());
    assert!(parse(&["master", "+5%", "--mute"]).is_err());
    assert!(parse(&["master", "--set", "x", "--clear"]).is_err());
    assert!(parse(&["plugin", "volume", "x", "gain", "--clear"]).is_err());
    assert!(parse(&["plugin", "volume", "x", "gain", "--scale", "loud"]).is_err());
}

#[test]
fn extension_commands_map_to_requests() {
    assert_eq!(parse(&["ext"]).unwrap(), Request::Extensions);
    assert_eq!(parse(&["extensions"]).unwrap(), Request::Extensions);
    assert_eq!(
        parse(&["ext", "enable", "chains"]).unwrap(),
        Request::ExtensionSet { extension: "chains".into(), state: Switch::On }
    );
    assert_eq!(
        parse(&["ext", "disable", "chains"]).unwrap(),
        Request::ExtensionSet { extension: "chains".into(), state: Switch::Off }
    );
    assert_eq!(parse(&["ext", "restart", "chains"]).unwrap(), Request::ExtensionRestart { extension: "chains".into() });
    assert_eq!(
        parse(&["ext", "run", "chains", "next"]).unwrap(),
        Request::ExtensionRun { extension: "chains".into(), action: "next".into() }
    );
    assert!(parse(&["ext", "run", "chains"]).is_err());
    assert_eq!(parse(&["ext", "search"]).unwrap(), Request::ExtensionMarket { query: None, refresh: false });
    assert_eq!(
        parse(&["ext", "search", "tray", "menu", "--refresh"]).unwrap(),
        Request::ExtensionMarket { query: Some("tray menu".into()), refresh: true }
    );
    assert_eq!(parse(&["ext", "install", "notifier"]).unwrap(), Request::ExtensionInstall { extension: "notifier".into() });
    assert_eq!(parse(&["ext", "uninstall", "notifier"]).unwrap(), Request::ExtensionUninstall { extension: "notifier".into() });
    assert_eq!(parse(&["notify", "Hi"]).unwrap(), Request::Notify { title: "Hi".into(), body: String::new() });
    assert_eq!(parse(&["watch"]).unwrap(), Request::Subscribe { events: Vec::new() });
    assert_eq!(
        parse(&["watch", "node", "plugin-changed"]).unwrap(),
        Request::Subscribe { events: vec!["node".into(), "plugin-changed".into()] }
    );
}
