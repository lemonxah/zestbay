use std::path::PathBuf;

use clap::{Parser, Subcommand, ValueEnum};
use zestbay_ctl::Switch;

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
pub(crate) struct Cli {
    #[arg(long, global = true, help = "Print the reply as JSON")]
    pub(crate) json: bool,

    #[arg(
        long,
        global = true,
        value_name = "PATH",
        env = zestbay_ctl::SOCKET_ENV,
        help = "Control socket to use [default: the one for --config-dir]"
    )]
    pub(crate) socket: Option<PathBuf>,

    #[arg(
        long,
        global = true,
        value_name = "DIR",
        env = zestbay_ctl::CONFIG_DIR_ENV,
        help = "Talk to the ZestBay started with this --config-dir"
    )]
    pub(crate) config_dir: Option<PathBuf>,

    #[command(subcommand)]
    pub(crate) command: Command,
}

#[derive(Clone, Copy, Debug, ValueEnum)]
pub(crate) enum SwitchArg {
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
pub(crate) enum Command {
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
    #[command(
        about = "Show or change the tempo that tempo-synced plugins follow",
        long_about = "Show or change the shared tempo that tempo-synced plugins (delays, LFOs, arpeggiators and the like) follow. It only sets the tempo for plugins; ZestBay has no play, stop or record.\n\nBPM is a number from 20 to 400, or a change such as +2 or -0.5.\n\n--signature sets the time signature, such as 4/4, 3/4, 6/8 or 7/8.\n\n--follow picks whether plugins use a tempo another app has put on the PipeWire graph instead (on by default).\n\n--tap counts one tap of tap tempo: run it on each beat and the tempo follows after the second tap."
    )]
    Tempo {
        #[arg(allow_hyphen_values = true, conflicts_with = "tap")]
        bpm: Option<String>,
        #[arg(long, value_name = "N/D", conflicts_with = "tap", help = "Time signature, such as 4/4 or 7/8")]
        signature: Option<String>,
        #[arg(
            long,
            value_enum,
            num_args = 0..=1,
            default_missing_value = "toggle",
            conflicts_with = "tap",
            help = "Follow a tempo set on the PipeWire graph by another app (toggle when no state is given)"
        )]
        follow: Option<SwitchArg>,
        #[arg(long, help = "Count one tap of tap tempo")]
        tap: bool,
    },
    #[command(
        about = "List the nodes with a volume icon in the tray, or add or remove one",
        long_about = "List the nodes with a volume icon in the tray, add or remove one, or change how its icon looks.\n\n--style picks the icon: speaker, headphones, monitor, microphone, studio-mic or headset; auto picks speaker or microphone from the node.\n\n--color takes a name (zest, orange, lime, red, pink, purple, blue, cyan, yellow, white, grey) or a hex colour such as #3b82f6; zest is the default two-tone look.\n\n--letter puts a letter or digit in a corner badge: auto uses the first letter of the node's name, none removes it."
    )]
    Tray {
        node: Option<String>,
        #[arg(value_enum, requires = "node")]
        state: Option<SwitchArg>,
        #[arg(long, value_name = "STYLE", requires = "node", help = "Icon style, or auto")]
        style: Option<String>,
        #[arg(long, value_name = "COLOR", requires = "node", help = "Icon colour name or hex, or zest")]
        color: Option<String>,
        #[arg(long, value_name = "LETTER", requires = "node", help = "Badge letter, auto or none")]
        letter: Option<String>,
    },
    #[command(about = "Show or set the default node new streams are routed to, or the default MIDI device new MIDI inputs take")]
    Default {
        #[arg(conflicts_with = "clear")]
        node: Option<String>,
        #[arg(long, help = "Clear the default node and the default MIDI device")]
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
        long_about = "List a plugin's parameters and outputs, or show or set one. Outputs can only be read.\n\nVALUE: a number; =number (always absolute); +n or -n to change it (-n sets a negative value on a parameter that can go negative); n% of the range; +n% or -n%; min, max, default, on, off or toggle."
    )]
    Param {
        plugin: String,
        param: Option<String>,
        #[arg(allow_hyphen_values = true)]
        value: Option<String>,
        #[arg(long, requires = "param", conflicts_with = "value", help = "Keep running and print the value again each time it changes")]
        follow: bool,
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
    #[command(about = "Show the open session, or switch, create, rename, duplicate or delete one")]
    Session {
        #[command(subcommand)]
        action: Option<SessionCommand>,
    },
    #[command(visible_alias = "subgraphs", about = "List the subgraphs, or bypass or switch off one")]
    Subgraph {
        #[command(subcommand)]
        action: Option<SubgraphCommand>,
    },
    #[command(about = "List, add, change or remove virtual devices")]
    Vdev {
        #[command(subcommand)]
        action: Option<VdevCommand>,
    },
    #[command(
        visible_alias = "extensions",
        about = "List extensions, switch one on or off, or run one of its actions"
    )]
    Ext {
        #[command(subcommand)]
        action: Option<ExtCommand>,
    },
    #[command(
        about = "Print changes as they happen until stopped (Ctrl+C)",
        long_about = "Print changes as they happen until stopped (Ctrl+C): nodes, links, plugins and subgraphs that are added, changed or removed, and changes to the status (session, default node, rules).\n\nEVENT limits what is printed: a family such as node, link, plugin, subgraph or status, or one event such as node-added. With --json every event is printed as one line of JSON."
    )]
    Watch {
        #[arg(value_name = "EVENT")]
        events: Vec<String>,
    },
    #[command(about = "Show a desktop notification from ZestBay")]
    Notify {
        title: String,
        body: Option<String>,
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
pub(crate) enum PluginsCommand {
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
pub(crate) enum PluginCommand {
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
    #[command(about = "Start a stopped plugin again, or run one that is bypassed after crashing")]
    Start { plugin: String },
    #[command(about = "Open a plugin's own window")]
    Ui { plugin: String },
    #[command(
        about = "Assign a MIDI controller to a parameter: run it, then move the controller",
        long_about = "Assign a MIDI controller to a parameter. After this command the next controller or note that arrives on the plugin's MIDI input is assigned to the parameter, the same as pressing MIDI on the parameter in the plugin's window.\n\n--cancel stops waiting for a controller."
    )]
    Learn {
        #[arg(required_unless_present = "cancel")]
        plugin: Option<String>,
        #[arg(required_unless_present = "cancel")]
        param: Option<String>,
        #[arg(long, conflicts_with_all = ["plugin", "param"], help = "Stop waiting for a controller")]
        cancel: bool,
    },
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
pub(crate) enum RulesCommand {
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
pub(crate) enum RuleCommand {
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
pub(crate) enum SessionCommand {
    #[command(about = "Show the open session")]
    Show,
    #[command(about = "Switch to another session")]
    Switch { name: String },
    #[command(about = "Create an empty session")]
    Create { name: String },
    #[command(about = "Rename a session; the open one stops its plugins and loads again")]
    Rename { name: String, new_name: String },
    #[command(about = "Save a copy of a session under a new name")]
    Duplicate { name: String, new_name: String },
    #[command(about = "Delete a session that isn't open")]
    Delete { name: String },
}

#[derive(Subcommand, Debug)]
pub(crate) enum SubgraphCommand {
    #[command(about = "List the subgraphs")]
    List,
    #[command(
        about = "Bypass every plugin in a subgraph (on when no state is given)",
        long_about = "Bypass every plugin in a subgraph, nested subgraphs included. Audio passes through the plugins unprocessed. Each plugin keeps its own Bypass setting, and it applies again when the subgraph is no longer bypassed.\n\nSUBGRAPH is the subgraph's name, a unique part of it, or its id."
    )]
    Bypass {
        subgraph: String,
        #[arg(value_enum)]
        state: Option<SwitchArg>,
    },
    #[command(about = "Stop bypassing a subgraph")]
    Unbypass { subgraph: String },
    #[command(
        about = "Switch every plugin in a subgraph off, so the subgraph is silent",
        long_about = "Switch every plugin in a subgraph off, nested subgraphs included. The plugins stop processing and their outputs are silent, so the subgraph sends no audio and uses no CPU. Each plugin keeps its own On/Off setting, and it applies again when the subgraph is switched back on. A plugin starts from a clean state when it comes back on, so no audio from before it went off is played.\n\nSUBGRAPH is the subgraph's name, a unique part of it, or its id."
    )]
    Disable { subgraph: String },
    #[command(about = "Switch a subgraph back on")]
    Enable { subgraph: String },
    #[command(about = "Switch a subgraph off if it is on, on if it is off")]
    Toggle { subgraph: String },
}

#[derive(Subcommand, Debug)]
pub(crate) enum ExtCommand {
    #[command(about = "List the installed extensions")]
    List,
    #[command(about = "Switch an extension on and start it")]
    Enable { extension: String },
    #[command(about = "Stop an extension and switch it off")]
    Disable { extension: String },
    #[command(about = "Stop an extension and start it again")]
    Restart { extension: String },
    #[command(
        about = "Run one of an extension's actions",
        long_about = "Run one of an extension's actions. zbctl ext list shows the actions each running extension offers. Bind this command to a key in your desktop's settings to run an action from the keyboard."
    )]
    Run { extension: String, action: String },
    #[command(about = "Search the extension list")]
    Search {
        query: Vec<String>,
        #[arg(long, help = "Download the list again")]
        refresh: bool,
    },
    #[command(about = "Install an extension from the extension list, or update it. A new one stays off until you enable it")]
    Install { extension: String },
    #[command(about = "Stop an extension and delete it (its settings in extension-data are kept)")]
    Uninstall { extension: String },
}

#[derive(Subcommand, Debug)]
pub(crate) enum VdevCommand {
    #[command(about = "List the virtual devices")]
    List,
    #[command(about = "Add a virtual sink (or a source with --source)")]
    Add {
        name: String,
        #[arg(long, help = "Make a source (a microphone apps can record from)")]
        source: bool,
        #[arg(long, default_value_t = 2, value_parser = clap::value_parser!(u32).range(1..=16))]
        channels: u32,
    },
    #[command(about = "Rename a virtual device or change its channels")]
    Set {
        vdev: String,
        #[arg(long)]
        name: Option<String>,
        #[arg(long, value_parser = clap::value_parser!(u32).range(1..=16))]
        channels: Option<u32>,
    },
    #[command(about = "Remove a virtual device")]
    Remove { vdev: String },
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory;

    use super::*;

    #[test]
    fn definition_is_consistent() {
        Cli::command().debug_assert();
    }
}
