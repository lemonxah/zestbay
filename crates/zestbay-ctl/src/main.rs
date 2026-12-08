use std::path::PathBuf;
use std::time::Duration;

use clap::{CommandFactory, Parser, Subcommand, ValueEnum};
use serde_json::Value;
use zestbay_ctl::{CallError, PluginAction, Request, Switch, VdevKind, WindowAction};

const AFTER_HELP: &str = "\
NODE can be a node id, its name (\"Speakers\"), its ZestBay key (\"Sink:Speakers\")
or a unique part of its name. PORT is NODE:port, for example \"Firefox:output_FL\",
or a port id. PLUGIN is a plugin's name, its OSC key (\"lsp_mixer_x4_stereo\") or
its node id.

Exit status: 0 on success, 1 when ZestBay refuses the command, 2 for a usage
error, 3 when ZestBay is not running.";

#[derive(Parser, Debug)]
#[command(
    name = "zbctl",
    version,
    about = "Control a running ZestBay from the command line",
    after_help = AFTER_HELP
)]
struct Cli {
    #[arg(long, global = true, help = "Print the reply as JSON")]
    json: bool,

    #[arg(
        long,
        global = true,
        value_name = "PATH",
        env = zestbay_ctl::SOCKET_ENV,
        help = "Control socket to use [default: the one for --config-dir]"
    )]
    socket: Option<PathBuf>,

    #[arg(
        long,
        global = true,
        value_name = "DIR",
        env = zestbay_ctl::CONFIG_DIR_ENV,
        help = "Talk to the ZestBay started with this --config-dir"
    )]
    config_dir: Option<PathBuf>,

    #[command(subcommand)]
    command: Command,
}

#[derive(Clone, Copy, Debug, ValueEnum)]
enum SwitchArg {
    On,
    Off,
    Toggle,
}

impl From<SwitchArg> for Switch {
    fn from(s: SwitchArg) -> Self {
        match s {
            SwitchArg::On => Switch::On,
            SwitchArg::Off => Switch::Off,
            SwitchArg::Toggle => Switch::Toggle,
        }
    }
}

#[derive(Subcommand, Debug)]
enum Command {
    #[command(about = "Show the session, rules, plugin and graph summary")]
    Status,
    #[command(about = "List the nodes ZestBay sees")]
    Nodes,
    #[command(about = "Show one node with its ports and links")]
    Node { node: String },
    #[command(about = "List the links")]
    Links,
    #[command(about = "Connect an output to an input: two ports, or two nodes (channels are paired in order)")]
    Connect {
        #[arg(value_name = "OUTPUT")]
        output: String,
        #[arg(value_name = "INPUT")]
        input: String,
    },
    #[command(about = "Remove links: a link id, everything on a port or node, or everything between two")]
    Disconnect {
        #[arg(value_name = "LINK|PORT|NODE")]
        from: String,
        #[arg(value_name = "PORT|NODE")]
        to: Option<String>,
    },
    #[command(
        about = "Show or set a node's volume: 50%, 0.5, +5%, -5%, +2dB, -2dB or =-6dB",
        long_about = "Show or set a node's volume.\n\nVALUE: 50% or 0.5 (absolute), +5% or -5% (relative), +2dB or -2dB (relative, in decibels), =-6dB or 0dB (absolute, in decibels).\n\nA plugin has a volume once one of its parameters is picked as its volume (zbctl plugin volume)."
    )]
    Volume {
        node: String,
        #[arg(allow_hyphen_values = true)]
        value: Option<String>,
        #[arg(long, help = "Use the device's hardware volume")]
        hw: bool,
    },
    #[command(about = "Mute, unmute or toggle a node (toggle when no state is given)")]
    Mute {
        node: String,
        #[arg(value_enum)]
        state: Option<SwitchArg>,
        #[arg(long, help = "Use the device's hardware mute")]
        hw: bool,
    },
    #[command(
        about = "Show or change the master volume, the one global volume keys should drive",
        long_about = "Show or change the master volume: the node marked for global volume control, or the default node when none is marked.\n\nVALUE works like zbctl volume: 50%, +5%, -5%, +2dB, -2dB or =-6dB.\n\nBind your desktop's volume keys to \"zbctl master +5%\", \"zbctl master -5%\" and \"zbctl master --mute\" to make them drive this node."
    )]
    Master {
        #[arg(allow_hyphen_values = true, conflicts_with_all = ["mute", "set", "clear"])]
        value: Option<String>,
        #[arg(
            long,
            value_enum,
            num_args = 0..=1,
            default_missing_value = "toggle",
            conflicts_with_all = ["set", "clear"],
            help = "Mute, unmute or toggle the master volume (toggle when no state is given)"
        )]
        mute: Option<SwitchArg>,
        #[arg(long, value_name = "NODE", conflicts_with = "clear", help = "Make NODE the master volume")]
        set: Option<String>,
        #[arg(long, help = "Stop marking a node; the default node is used again")]
        clear: bool,
    },
    #[command(about = "List the nodes with a volume icon in the tray, or add or remove one")]
    Tray {
        node: Option<String>,
        #[arg(value_enum, requires = "node")]
        state: Option<SwitchArg>,
    },
    #[command(about = "Show or set the default node new streams are routed to")]
    Default {
        #[arg(conflicts_with = "clear")]
        node: Option<String>,
        #[arg(long, help = "Clear the default node")]
        clear: bool,
    },
    #[command(about = "List the loaded plugins, search the catalog or rescan it")]
    Plugins {
        #[command(subcommand)]
        action: Option<PluginsCommand>,
    },
    #[command(about = "Add, remove, switch or inspect one plugin")]
    Plugin {
        #[command(subcommand)]
        action: PluginCommand,
    },
    #[command(
        about = "List a plugin's parameters, or show or set one",
        long_about = "List a plugin's parameters, or show or set one.\n\nVALUE: a number; =number (always absolute); +n or -n to change it (-n sets a negative value on a parameter that can go negative); n% of the range; +n% or -n%; min, max, default, on, off or toggle."
    )]
    Param {
        plugin: String,
        param: Option<String>,
        #[arg(allow_hyphen_values = true)]
        value: Option<String>,
    },
    #[command(about = "List a plugin's presets, load one, or save the current settings with --save")]
    Preset {
        plugin: String,
        name: Option<String>,
        #[arg(long, requires = "name", help = "Save the current settings as this preset")]
        save: bool,
    },
    #[command(about = "Show the patchbay rules or switch them on and off")]
    Rules {
        #[command(subcommand)]
        action: Option<RulesCommand>,
    },
    #[command(about = "Enable, disable, toggle or remove one rule (by id or the start of it)")]
    Rule {
        #[command(subcommand)]
        action: RuleCommand,
    },
    #[command(about = "List the sessions")]
    Sessions,
    #[command(about = "Show the open session, or switch, create or delete one")]
    Session {
        #[command(subcommand)]
        action: Option<SessionCommand>,
    },
    #[command(about = "List, add, change or remove virtual devices")]
    Vdev {
        #[command(subcommand)]
        action: Option<VdevCommand>,
    },
    #[command(about = "Show the ZestBay window")]
    Show,
    #[command(about = "Hide the ZestBay window")]
    Hide,
    #[command(about = "Show or hide the ZestBay window")]
    Toggle,
    #[command(about = "Quit ZestBay")]
    Quit,
    #[command(about = "Restart ZestBay with the same session, options and window state")]
    Restart {
        #[arg(long, help = "Don't wait for the new ZestBay to come up")]
        no_wait: bool,
    },
    #[command(about = "Print a shell completion script")]
    Completions {
        #[arg(value_enum)]
        shell: clap_complete::Shell,
    },
}

#[derive(Subcommand, Debug)]
enum PluginsCommand {
    #[command(about = "List the loaded plugins")]
    List,
    #[command(about = "Search the installed plugin catalog")]
    Search {
        query: Option<String>,
        #[arg(long, value_name = "FORMAT", help = "LV2, CLAP, VST3, VST2 or LADSPA")]
        format: Option<String>,
    },
    #[command(about = "Rescan the installed plugins")]
    Rescan,
}

#[derive(Subcommand, Debug)]
enum PluginCommand {
    #[command(about = "Add a plugin by URI or name from the catalog")]
    Add {
        query: String,
        #[arg(long, value_name = "FORMAT", help = "LV2, CLAP, VST3, VST2 or LADSPA")]
        format: Option<String>,
    },
    #[command(about = "Remove a plugin")]
    Remove { plugin: String },
    #[command(about = "Show a plugin with its parameters and presets")]
    Show { plugin: String },
    #[command(about = "Turn a plugin on")]
    Enable { plugin: String },
    #[command(about = "Turn a plugin off")]
    Disable { plugin: String },
    #[command(about = "Turn a plugin on or off")]
    Toggle { plugin: String },
    #[command(about = "Bypass a plugin")]
    Bypass { plugin: String },
    #[command(about = "Stop bypassing a plugin")]
    Unbypass { plugin: String },
    #[command(about = "Open a plugin's own window")]
    Ui { plugin: String },
    #[command(
        about = "Show or pick the parameter that acts as a plugin's volume",
        long_about = "Show or pick the parameter that acts as a plugin's volume. Once picked, zbctl volume, zbctl mute, the mixer, the tray and the master volume drive that parameter.\n\nSCALE: db (the parameter is in decibels; 100% is 0 dB), gain (a linear gain; 100% is 1.0) or range (0% to 100% covers the whole range). It is guessed from the parameter when not given; db is only used for parameters that go below 0.\n\n--max sets what 100% is, in the parameter's own unit (for example --max -12 for a dB volume), and --max default puts it back.\n\n--mute-mode picks what mute does: lower (set the volume parameter to its lowest value), off (switch the plugin off, which makes it silent) or both. --mute-switch also flips one of the plugin's on/off parameters while muted; none stops that."
    )]
    Volume {
        plugin: String,
        param: Option<String>,
        #[arg(long, value_name = "SCALE", value_parser = ["db", "gain", "range"])]
        scale: Option<String>,
        #[arg(long, value_name = "VALUE|default", allow_hyphen_values = true, help = "What 100% is, in the parameter's own unit")]
        max: Option<String>,
        #[arg(long, value_name = "MODE", value_parser = ["lower", "off", "both"], help = "What mute does: lower, off or both")]
        mute_mode: Option<String>,
        #[arg(long, value_name = "PARAM|none", help = "An on/off parameter to flip while muted")]
        mute_switch: Option<String>,
        #[arg(long, conflicts_with_all = ["param", "scale", "max", "mute_mode", "mute_switch"], help = "Stop using a parameter as the volume")]
        clear: bool,
    },
}

#[derive(Subcommand, Debug)]
enum RulesCommand {
    #[command(about = "List the rules")]
    List,
    #[command(about = "Turn the patchbay rules on")]
    On,
    #[command(about = "Turn the patchbay rules off")]
    Off,
    #[command(about = "Turn the patchbay rules on or off")]
    Toggle,
    #[command(about = "Show or set exclusive mode (rules remove links they don't allow)")]
    Exclusive {
        #[arg(value_enum)]
        state: Option<SwitchArg>,
    },
    #[command(about = "Apply the rules now")]
    Apply,
    #[command(about = "Replace every rule with the current connections")]
    Snapshot {
        #[arg(long, help = "Confirm replacing all rules")]
        yes: bool,
    },
}

#[derive(Subcommand, Debug)]
enum RuleCommand {
    #[command(about = "Enable a rule")]
    Enable { id: String },
    #[command(about = "Disable a rule")]
    Disable { id: String },
    #[command(about = "Enable or disable a rule")]
    Toggle { id: String },
    #[command(about = "Remove a rule")]
    Remove { id: String },
}

#[derive(Subcommand, Debug)]
enum SessionCommand {
    #[command(about = "Show the open session")]
    Show,
    #[command(about = "Switch to another session")]
    Switch { name: String },
    #[command(about = "Create an empty session")]
    Create { name: String },
    #[command(about = "Delete a session that isn't open")]
    Delete { name: String },
}

#[derive(Subcommand, Debug)]
enum VdevCommand {
    #[command(about = "List the virtual devices")]
    List,
    #[command(about = "Add a virtual sink (or a source with --source)")]
    Add {
        name: String,
        #[arg(long, help = "Make a source (a microphone apps can record from)")]
        source: bool,
        #[arg(long, default_value_t = 2, value_parser = clap::value_parser!(u32).range(1..=64))]
        channels: u32,
    },
    #[command(about = "Rename a virtual device or change its channels")]
    Set {
        vdev: String,
        #[arg(long)]
        name: Option<String>,
        #[arg(long, value_parser = clap::value_parser!(u32).range(1..=64))]
        channels: Option<u32>,
    },
    #[command(about = "Remove a virtual device")]
    Remove { vdev: String },
}

fn request_for(command: Command) -> Result<Request, String> {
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
        Command::Master { value, mute, set, clear } => match (mute, set) {
            (Some(state), _) => Request::MasterMute { state: state.into() },
            (None, Some(node)) => Request::MasterTarget { node: Some(node), clear: false },
            (None, None) if clear => Request::MasterTarget { node: None, clear: true },
            (None, None) => Request::Master { value },
        },
        Command::Tray { node, state } => Request::Tray { node, state: state.map(Switch::from) },
        Command::Default { node, clear } => Request::Default { node, clear },
        Command::Plugins { action } => match action.unwrap_or(PluginsCommand::List) {
            PluginsCommand::List => Request::Plugins,
            PluginsCommand::Search { query, format } => Request::Catalog { query, format },
            PluginsCommand::Rescan => Request::Rescan,
        },
        Command::Plugin { action } => match action {
            PluginCommand::Add { query, format } => Request::PluginAdd { query, format },
            PluginCommand::Remove { plugin } => Request::PluginRemove { plugin },
            PluginCommand::Show { plugin } => Request::PluginShow { plugin },
            PluginCommand::Enable { plugin } => Request::PluginState { plugin, action: PluginAction::Enable },
            PluginCommand::Disable { plugin } => Request::PluginState { plugin, action: PluginAction::Disable },
            PluginCommand::Toggle { plugin } => Request::PluginState { plugin, action: PluginAction::Toggle },
            PluginCommand::Bypass { plugin } => Request::PluginState { plugin, action: PluginAction::Bypass },
            PluginCommand::Unbypass { plugin } => Request::PluginState { plugin, action: PluginAction::Unbypass },
            PluginCommand::Ui { plugin } => Request::PluginUi { plugin },
            PluginCommand::Volume { plugin, param, scale, max, mute_mode, mute_switch, clear } => Request::PluginVolume {
                plugin,
                param,
                scale,
                clear,
                options: zestbay_ctl::VolumeOptions { max, mute: mute_mode, mute_switch },
            },
        },
        Command::Param { plugin, param, value } => match param {
            None => Request::Params { plugin },
            Some(param) => Request::Param { plugin, param, value },
        },
        Command::Preset { plugin, name, save } => match (name, save) {
            (None, _) => Request::Presets { plugin },
            (Some(name), false) => Request::PresetLoad { plugin, name },
            (Some(name), true) => Request::PresetSave { plugin, name },
        },
        Command::Rules { action } => match action.unwrap_or(RulesCommand::List) {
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
        },
        Command::Rule { action } => match action {
            RuleCommand::Enable { id } => Request::RuleSet { id, state: Switch::On },
            RuleCommand::Disable { id } => Request::RuleSet { id, state: Switch::Off },
            RuleCommand::Toggle { id } => Request::RuleSet { id, state: Switch::Toggle },
            RuleCommand::Remove { id } => Request::RuleRemove { id },
        },
        Command::Sessions => Request::Sessions,
        Command::Session { action } => match action.unwrap_or(SessionCommand::Show) {
            SessionCommand::Show => Request::Sessions,
            SessionCommand::Switch { name } => Request::SessionSwitch { name },
            SessionCommand::Create { name } => Request::SessionCreate { name },
            SessionCommand::Delete { name } => Request::SessionDelete { name },
        },
        Command::Vdev { action } => match action.unwrap_or(VdevCommand::List) {
            VdevCommand::List => Request::Vdevs,
            VdevCommand::Add { name, source, channels } => Request::VdevAdd {
                name,
                kind: if source { VdevKind::Source } else { VdevKind::Sink },
                channels,
            },
            VdevCommand::Set { vdev, name, channels } => Request::VdevSet { vdev, name, channels },
            VdevCommand::Remove { vdev } => Request::VdevRemove { vdev },
        },
        Command::Show => Request::Window { action: WindowAction::Show },
        Command::Hide => Request::Window { action: WindowAction::Hide },
        Command::Toggle => Request::Window { action: WindowAction::Toggle },
        Command::Quit => Request::Quit,
        Command::Restart { .. } => Request::Restart,
        Command::Completions { .. } => unreachable!(),
    })
}

fn s(v: &Value, key: &str) -> String {
    match &v[key] {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn b(v: &Value, key: &str) -> bool {
    v[key].as_bool().unwrap_or(false)
}

fn f(v: &Value, key: &str) -> Option<f64> {
    v[key].as_f64()
}

fn pct(level: f64) -> String {
    format!("{:.0}%", level * 100.0)
}

fn num(x: f64) -> String {
    let text = format!("{x:.3}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0".into() } else { text.to_string() }
}

fn port_text(v: &Value) -> String {
    format!("{}:{}", s(v, "node"), s(v, "port"))
}

fn on_off(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

fn print_human(request: &Request, data: &Value) {
    match request {
        Request::Ping => println!("ZestBay {}", s(data, "version")),
        Request::Status => {
            println!("ZestBay {}", s(data, "version"));
            let session = s(data, "session");
            println!(
                "Session   {} ({})",
                if session.is_empty() { "opened from a folder".into() } else { session },
                s(data, "sessionPath")
            );
            println!(
                "Rules     {}{}",
                on_off(b(data, "rulesEnabled")),
                if b(data, "exclusive") { ", exclusive" } else { "" }
            );
            println!(
                "Plugins   {} loaded ({} on, {} bypassed); {} installed{}",
                s(data, "plugins"),
                s(data, "pluginsEnabled"),
                s(data, "pluginsBypassed"),
                s(data, "catalog"),
                if b(data, "scanning") { ", scanning" } else { "" }
            );
            println!("Graph     {} nodes, {} links", s(data, "nodes"), s(data, "links"));
            let default = s(data, "defaultNode");
            println!("Default   {}", if default.is_empty() { "none".into() } else { default });
            println!("CPU       {}%", num(f(data, "cpu").unwrap_or(0.0)));
            println!("Window    {}", if b(data, "windowVisible") { "shown" } else { "hidden" });
            if b(data, "readOnly") {
                println!("Saving    off (--no-save)");
            }
            let manager = s(data, "sessionManager");
            if !manager.is_empty() {
                println!("Managed   by {manager} as {}", s(data, "nsmClientId"));
            }
            if b(data, "switchingSession") {
                println!("Note      switching sessions");
            }
        }
        Request::Nodes => {
            println!("{:>5}  {:<12} {:<5} {:>6}  NAME", "ID", "TYPE", "MEDIA", "VOLUME");
            for n in data.as_array().into_iter().flatten() {
                let volume = f(n, "volume").map(pct).unwrap_or_default();
                let mut name = s(n, "name");
                if b(n, "default") {
                    name = format!("{name} *");
                }
                if b(n, "muted") {
                    name = format!("{name} [muted]");
                }
                let media_name = s(n, "mediaName");
                if !media_name.is_empty() {
                    name = format!("{name} \u{2014} {media_name}");
                }
                println!(
                    "{:>5}  {:<12} {:<5} {:>6}  {}",
                    s(n, "id"),
                    s(n, "type"),
                    s(n, "media"),
                    volume,
                    name
                );
            }
        }
        Request::Node { .. } => {
            println!("{} (id {})", s(data, "name"), s(data, "id"));
            println!("  key     {}", s(data, "key"));
            println!("  type    {} {}", s(data, "media"), s(data, "type"));
            if let Some(v) = f(data, "volume") {
                println!("  volume  {}{}", pct(v), if b(data, "muted") { " (muted)" } else { "" });
            }
            if let Some(v) = f(data, "hwVolume") {
                println!("  hw      {}{}", pct(v), if b(data, "hwMuted") { " (muted)" } else { "" });
            }
            if b(data, "default") {
                println!("  default node");
            }
            if !data["plugin"].is_null() {
                let p = &data["plugin"];
                println!("  plugin  {} {} ({})", s(p, "format"), s(p, "uri"), s(p, "key"));
            }
            for p in data["ports"].as_array().into_iter().flatten() {
                let arrow = if s(p, "direction") == "Output" { "->" } else { "<-" };
                let peers: Vec<String> = p["links"].as_array().into_iter().flatten().map(port_text).collect();
                println!(
                    "  {:>5} {:<6} {:<5} {}{}",
                    s(p, "id"),
                    s(p, "direction"),
                    s(p, "media"),
                    s(p, "name"),
                    if peers.is_empty() { String::new() } else { format!(" {arrow} {}", peers.join(", ")) }
                );
            }
        }
        Request::Links => {
            for l in data.as_array().into_iter().flatten() {
                println!(
                    "{:>5}  {} -> {}{}",
                    s(l, "id"),
                    port_text(&l["output"]),
                    port_text(&l["input"]),
                    if b(l, "active") { "" } else { " (inactive)" }
                );
            }
        }
        Request::Connect { .. } => {
            for row in data["connected"].as_array().into_iter().flatten() {
                println!("Connected {} -> {}", port_text(&row["output"]), port_text(&row["input"]));
            }
            for row in data["alreadyConnected"].as_array().into_iter().flatten() {
                println!("Already connected {} -> {}", port_text(&row["output"]), port_text(&row["input"]));
            }
        }
        Request::Disconnect { .. } => {
            for l in data["disconnected"].as_array().into_iter().flatten() {
                println!("Disconnected {} -> {}", port_text(&l["output"]), port_text(&l["input"]));
            }
        }
        Request::Volume { .. } | Request::Master { .. } | Request::MasterMute { .. } => println!("{}", level_text(data)),
        Request::MasterTarget { .. } => {
            let node = s(data, "node");
            let state = if f(data, "volume").is_some() { format!(" ({})", level_only(data)) } else { String::new() };
            match (b(data, "fallback"), node.is_empty()) {
                (false, false) => println!("Master volume: {node}{state}"),
                (false, true) => println!("Master volume: {} (not here right now)", s(data, "key")),
                (true, false) => println!("Master volume: {node}{state}, the default node (none marked)"),
                (true, true) => println!("No master volume: none marked and no default node"),
            }
        }
        Request::PluginVolume { .. } => {
            let p = &data["param"];
            if p.is_null() {
                println!("{}: no volume parameter", s(data, "plugin"));
            } else {
                let name = s(p, "name");
                println!(
                    "{}: volume is {}{} ({} scale){}",
                    s(data, "plugin"),
                    s(p, "symbol"),
                    if name.is_empty() { String::new() } else { format!(" \"{name}\"") },
                    s(p, "scale"),
                    if f(data, "volume").is_some() { format!(", now {}", level_only(data)) } else { String::new() }
                );
                if let Some(top) = f(p, "top") {
                    let unit = if s(p, "scale") == "db" { " dB" } else { "" };
                    let note = if p["ceiling"].is_null() { " (default)" } else { "" };
                    println!("  100% is {top}{unit}{note}");
                }
                let mute = s(data, "mute");
                if !mute.is_empty() {
                    let how = match mute.as_str() {
                        "off" => "switches the plugin off",
                        "both" => "lowers the volume and switches the plugin off",
                        _ => "lowers the volume",
                    };
                    let switch = s(data, "muteSwitch");
                    if switch.is_empty() {
                        println!("  Mute {how}");
                    } else {
                        println!("  Mute {how} and flips {switch}");
                    }
                }
            }
        }
        Request::Tray { node: None, .. } => {
            for n in data["nodes"].as_array().into_iter().flatten() {
                let name = s(n, "node");
                println!(
                    "{}  ({})",
                    if name.is_empty() { "not here right now".into() } else { name },
                    s(n, "key")
                );
            }
            if !b(data, "trayAvailable") {
                eprintln!("ZestBay was started with --no-tray, so these icons are not shown.");
            }
        }
        Request::Tray { .. } => {
            println!("{}: {}", s(data, "node"), if b(data, "tray") { "in the tray" } else { "not in the tray" });
            if b(data, "tray") && !b(data, "trayAvailable") {
                eprintln!("ZestBay was started with --no-tray, so the icon is not shown.");
            }
        }
        Request::Mute { .. } => println!(
            "{}{}: {}",
            s(data, "node"),
            if b(data, "hw") { " (hardware)" } else { "" },
            if b(data, "muted") { "muted" } else { "unmuted" }
        ),
        Request::Default { .. } => {
            let key = s(data, "key");
            if key.is_empty() {
                println!("No default node");
            } else {
                let name = s(data, "name");
                println!(
                    "Default: {} ({key})",
                    if name.is_empty() { "not present right now".into() } else { name }
                );
            }
        }
        Request::Plugins => {
            for p in data.as_array().into_iter().flatten() {
                let state = if !b(p, "enabled") {
                    "off"
                } else if b(p, "bypassed") {
                    "bypassed"
                } else {
                    "on"
                };
                let preset = s(p, "preset");
                println!(
                    "{:<6} {:<9} {:<28} {}{}",
                    s(p, "format"),
                    state,
                    s(p, "key"),
                    s(p, "name"),
                    if preset.is_empty() { String::new() } else { format!(" [{preset}]") }
                );
            }
        }
        Request::Catalog { .. } => {
            for p in data["plugins"].as_array().into_iter().flatten() {
                println!(
                    "{:<6} {:<40} {}{}",
                    s(p, "format"),
                    s(p, "name"),
                    s(p, "uri"),
                    if b(p, "compatible") { "" } else { " (unsupported)" }
                );
            }
            if b(data, "scanning") {
                eprintln!("The plugin scan is still running; the list may be incomplete.");
            }
        }
        Request::Rescan => println!("Rescanning plugins"),
        Request::PluginShow { .. } => {
            println!("{} ({})", s(data, "name"), s(data, "key"));
            println!("  {} {}", s(data, "format"), s(data, "uri"));
            println!(
                "  {}{}, node {}",
                if b(data, "enabled") { "on" } else { "off" },
                if b(data, "bypassed") { ", bypassed" } else { "" },
                if data["nodeId"].is_null() { "none".into() } else { s(data, "nodeId") }
            );
            let presets = &data["presets"];
            if presets.is_object() {
                let names: Vec<String> = presets["presets"].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(str::to_string)).collect();
                if !names.is_empty() {
                    println!("  presets: {}", names.join(", "));
                }
                let selected = s(presets, "selected");
                if !selected.is_empty() {
                    println!("  preset:  {selected}");
                }
            }
            print_params(&data["params"]);
        }
        Request::PluginAdd { .. } => println!("Added {} ({} {})", s(data, "name"), s(data, "format"), s(data, "uri")),
        Request::PluginRemove { .. } => println!("Removed {}", s(data, "removed")),
        Request::PluginState { .. } => println!(
            "{}: {}{}",
            s(data, "name"),
            on_off(b(data, "enabled")),
            if b(data, "bypassed") { ", bypassed" } else { "" }
        ),
        Request::PluginUi { .. } => println!("Opened {}", s(data, "opened")),
        Request::Params { .. } => print_params(&data["params"]),
        Request::Param { .. } => {
            let p = &data["param"];
            println!(
                "{} = {}  ({} .. {}, default {})",
                s(p, "symbol"),
                num(f(p, "value").unwrap_or(0.0)),
                num(f(p, "min").unwrap_or(0.0)),
                num(f(p, "max").unwrap_or(0.0)),
                num(f(p, "default").unwrap_or(0.0))
            );
        }
        Request::Presets { .. } => {
            let selected = s(data, "selected");
            let default = s(data, "default");
            for name in data["presets"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                println!(
                    "{} {}{}",
                    if name == selected { "*" } else { " " },
                    name,
                    if name == default { " (default)" } else { "" }
                );
            }
        }
        Request::PresetLoad { .. } => println!("{}: loaded preset \"{}\"", s(data, "plugin"), s(data, "preset")),
        Request::PresetSave { .. } => println!("{}: saved preset \"{}\"", s(data, "plugin"), s(data, "preset")),
        Request::Rules => {
            println!(
                "Rules {}{}",
                on_off(b(data, "enabled")),
                if b(data, "exclusive") { ", exclusive" } else { "" }
            );
            if data["rules"].as_array().is_some_and(|a| a.is_empty()) {
                println!("  no rules yet");
            }
            for r in data["rules"].as_array().into_iter().flatten() {
                let id = s(r, "id");
                let short: String = id.chars().take(8).collect();
                println!(
                    "  {short}  {:<8} {:<7} {} -> {}",
                    if b(r, "enabled") { "enabled" } else { "disabled" },
                    s(r, "action"),
                    s(r, "sourceLabel"),
                    s(r, "targetLabel")
                );
            }
        }
        Request::RulesSet { .. } => println!("Rules {}", on_off(b(data, "enabled"))),
        Request::Exclusive { .. } => println!("Exclusive mode {}", on_off(b(data, "exclusive"))),
        Request::RulesApply => println!("Applied the rules"),
        Request::RulesSnapshot => println!("Replaced the rules with the current connections ({} rules)", s(data, "rules")),
        Request::RuleSet { .. } => println!(
            "Rule {} {}",
            s(data, "id"),
            if b(data, "enabled") { "enabled" } else { "disabled" }
        ),
        Request::RuleRemove { .. } => println!("Removed rule {}", s(data, "removed")),
        Request::Sessions => {
            let current = s(data, "current");
            for name in data["sessions"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                println!("{} {}", if name == current { "*" } else { " " }, name);
            }
            if current.is_empty() {
                println!("Open: {} (a folder)", s(data, "path"));
            }
        }
        Request::SessionSwitch { .. } => println!("Switching to session \"{}\"", s(data, "switching")),
        Request::SessionCreate { .. } => println!("Created session \"{}\"", s(data, "created")),
        Request::SessionDelete { .. } => println!("Deleted session \"{}\"", s(data, "deleted")),
        Request::Vdevs => {
            for v in data.as_array().into_iter().flatten() {
                println!("{:<7} {:>2} ch  {}  ({})", s(v, "kind"), s(v, "channels"), s(v, "name"), s(v, "id"));
            }
        }
        Request::VdevAdd { .. } | Request::VdevSet { .. } => {
            println!("{} {} ({} ch, {})", s(data, "kind"), s(data, "name"), s(data, "channels"), s(data, "id"))
        }
        Request::VdevRemove { .. } => println!("Removed {}", s(data, "removed")),
        Request::Window { .. } => println!("Window {}", if b(data, "visible") { "shown" } else { "hidden" }),
        Request::Quit => println!("ZestBay is quitting"),
        Request::Restart => println!("ZestBay is restarting"),
    }
}

fn level_only(data: &Value) -> String {
    let mut text = pct(f(data, "volume").unwrap_or(0.0));
    if let Some(db) = f(data, "db") {
        text = format!("{text} ({} dB)", num(db));
    }
    if b(data, "muted") {
        text = format!("{text}, muted");
    }
    text
}

fn level_text(data: &Value) -> String {
    let param = s(data, "param");
    format!(
        "{}{}{}: {}",
        s(data, "node"),
        if b(data, "hw") { " (hardware)" } else { "" },
        if param.is_empty() { String::new() } else { format!(" [{param}]") },
        level_only(data)
    )
}

fn print_params(params: &Value) {
    for p in params.as_array().into_iter().flatten() {
        println!(
            "  {:>4}  {:<24} {:>10}  {} .. {}  {}",
            s(p, "index"),
            s(p, "symbol"),
            num(f(p, "value").unwrap_or(0.0)),
            num(f(p, "min").unwrap_or(0.0)),
            num(f(p, "max").unwrap_or(0.0)),
            s(p, "name")
        );
    }
}

fn empty_note(request: &Request, data: &Value) -> Option<&'static str> {
    let empty = |v: &Value| v.as_array().is_some_and(|a| a.is_empty());
    match request {
        Request::Nodes if empty(data) => Some("No nodes"),
        Request::Links if empty(data) => Some("No links"),
        Request::Plugins if empty(data) => Some("No plugins loaded"),
        Request::Catalog { .. } if empty(&data["plugins"]) => Some("No plugins match"),
        Request::Vdevs if empty(data) => Some("No virtual devices"),
        Request::Tray { node: None, .. } if empty(&data["nodes"]) => Some("No volume icons in the tray"),
        Request::Presets { .. } if empty(&data["presets"]) => Some("No presets"),
        Request::Params { .. } if empty(&data["params"]) => Some("No parameters"),
        Request::Sessions if empty(&data["sessions"]) && !data["current"].is_null() => Some("No sessions"),
        _ => None,
    }
}

fn wait_until_restarted(path: &std::path::Path) -> bool {
    let started = std::time::Instant::now();
    while zestbay_ctl::is_running(path) {
        if started.elapsed() > Duration::from_secs(15) {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    while started.elapsed() < Duration::from_secs(30) {
        if zestbay_ctl::is_running(path) {
            println!("ZestBay is back");
            return true;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    false
}

fn main() {
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
    }
    let cli = Cli::parse();
    if let Command::Completions { shell } = cli.command {
        clap_complete::generate(shell, &mut Cli::command(), "zbctl", &mut std::io::stdout());
        return;
    }
    let path = zestbay_ctl::resolve_socket(cli.socket.as_deref(), cli.config_dir.as_deref());
    let json = cli.json;
    let wait_for_restart = matches!(cli.command, Command::Restart { no_wait: false });
    let request = match request_for(cli.command) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("zbctl: {e}");
            std::process::exit(2);
        }
    };
    match zestbay_ctl::call(&path, &request, Duration::from_secs(25)) {
        Ok(reply) if reply.ok => {
            if json {
                println!("{}", serde_json::to_string_pretty(&reply.data).unwrap_or_default());
            } else {
                print_human(&request, &reply.data);
                if let Some(note) = empty_note(&request, &reply.data) {
                    println!("{note}");
                }
            }
            if wait_for_restart && !wait_until_restarted(&path) {
                eprintln!("zbctl: ZestBay did not come back within 30 seconds; check its log");
                std::process::exit(1);
            }
        }
        Ok(reply) => {
            eprintln!("zbctl: {}", reply.error.unwrap_or_else(|| "ZestBay refused the command".into()));
            std::process::exit(1);
        }
        Err(e @ CallError::NotRunning(_)) => {
            eprintln!("zbctl: {e}");
            eprintln!("zbctl: looked for {}", path.display());
            std::process::exit(3);
        }
        Err(e) => {
            eprintln!("zbctl: {e}");
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Request, String> {
        let cli = Cli::try_parse_from(std::iter::once("zbctl").chain(args.iter().copied())).map_err(|e| e.to_string())?;
        request_for(cli.command)
    }

    #[test]
    fn definition_is_consistent() {
        Cli::command().debug_assert();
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
            parse(&["vdev", "add", "Mic Chain", "--source", "--channels", "1"]).unwrap(),
            Request::VdevAdd { name: "Mic Chain".into(), kind: VdevKind::Source, channels: 1 }
        );
        assert_eq!(parse(&["toggle"]).unwrap(), Request::Window { action: WindowAction::Toggle });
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
        assert_eq!(parse(&["tray"]).unwrap(), Request::Tray { node: None, state: None });
        assert_eq!(
            parse(&["tray", "Speakers", "on"]).unwrap(),
            Request::Tray { node: Some("Speakers".into()), state: Some(Switch::On) }
        );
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
        assert_eq!(parse(&["restart", "--no-wait"]).unwrap(), Request::Restart);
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
    fn numbers_print_compactly() {
        assert_eq!(num(3.0), "3");
        assert_eq!(num(-0.0001), "0");
        assert_eq!(num(0.125), "0.125");
        assert_eq!(pct(0.554), "55%");
    }
}
