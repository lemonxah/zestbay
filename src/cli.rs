use std::path::PathBuf;
use std::sync::OnceLock;

use clap::{ArgAction, CommandFactory, Parser};
use zestbay_core::plugin::paths::{self, Format};
use zestbay_core::session;

const AFTER_HELP: &str = "\
Arguments after -- are passed to Qt (for example: zestbay -- -platform xcb).

Plugin folder flags add to the folders set in Preferences, the matching
environment variable (LV2_PATH, CLAP_PATH, VST3_PATH, VST_PATH, LADSPA_PATH)
and the standard locations. They can be repeated or given as a:b:c list.";

#[derive(Parser, Debug)]
#[command(
    name = "zestbay",
    version,
    about = "A PipeWire patchbay with LV2, CLAP, VST3, VST2 and LADSPA plugin hosting",
    after_help = AFTER_HELP
)]
pub struct Cli {
    #[arg(
        long,
        visible_alias = "profile",
        value_name = "NAME",
        conflicts_with = "session_path",
        help = "Open the named session for this run (created if it doesn't exist)"
    )]
    pub session: Option<String>,

    #[arg(
        long,
        alias = "session_path",
        value_name = "DIR",
        help = "Use a folder as the session for this run"
    )]
    pub session_path: Option<PathBuf>,

    #[arg(
        long,
        value_name = "DIR",
        env = session::CONFIG_DIR_ENV,
        help = "Configuration folder [default: $XDG_CONFIG_HOME/zestbay]"
    )]
    pub config_dir: Option<PathBuf>,

    #[arg(
        long,
        visible_alias = "read-only",
        help = "Don't save settings, sessions, rules or layout changes during this run"
    )]
    pub no_save: bool,

    #[arg(long, help = "Start without restoring saved plugins (they stay in plugins.json)")]
    pub safe_mode: bool,

    #[arg(long, help = "Start with the patchbay rules turned off for this run")]
    pub no_rules: bool,

    #[arg(
        long,
        visible_alias = "daemon",
        conflicts_with_all = ["show", "no_tray"],
        help = "Start with the window hidden in the tray"
    )]
    pub hidden: bool,

    #[arg(long, help = "Show the window at startup, even if \"Start minimized to tray\" is on")]
    pub show: bool,

    #[arg(long, help = "Don't show a tray icon; closing the window quits")]
    pub no_tray: bool,

    #[arg(
        long,
        value_name = "PORT",
        value_parser = clap::value_parser!(u16).range(1024..),
        conflicts_with = "no_osc",
        help = "Enable OSC remote control on this UDP port for this run"
    )]
    pub osc_port: Option<u16>,

    #[arg(long, help = "Disable OSC remote control for this run")]
    pub no_osc: bool,

    #[arg(
        long,
        value_name = "LEVEL",
        conflicts_with_all = ["verbose", "quiet"],
        help = "Log level: off, error, warn, info, debug or trace; RUST_LOG-style filters such as zestbay=debug also work"
    )]
    pub log_level: Option<String>,

    #[arg(
        short,
        long,
        action = ArgAction::Count,
        conflicts_with = "quiet",
        help = "Log more (-v debug, -vv trace)"
    )]
    pub verbose: u8,

    #[arg(
        short,
        long,
        action = ArgAction::Count,
        help = "Log less (-q warn, -qq error, -qqq off)"
    )]
    pub quiet: u8,

    #[arg(long, value_name = "DIR", value_delimiter = ':', help = "Extra LV2 plugin folder")]
    pub lv2_path: Vec<String>,

    #[arg(long, value_name = "DIR", value_delimiter = ':', help = "Extra CLAP plugin folder")]
    pub clap_path: Vec<String>,

    #[arg(long, value_name = "DIR", value_delimiter = ':', help = "Extra VST3 plugin folder")]
    pub vst3_path: Vec<String>,

    #[arg(
        long,
        visible_alias = "vst-path",
        value_name = "DIR",
        value_delimiter = ':',
        help = "Extra VST2 plugin folder"
    )]
    pub vst2_path: Vec<String>,

    #[arg(long, value_name = "DIR", value_delimiter = ':', help = "Extra LADSPA plugin folder")]
    pub ladspa_path: Vec<String>,

    #[arg(
        long,
        help = "Don't search the standard plugin locations (~/.lv2, /usr/lib/lv2, ...) for this run"
    )]
    pub no_standard_plugin_paths: bool,

    #[arg(long, help = "Print the saved sessions and exit")]
    pub list_sessions: bool,

    #[arg(long, help = "Print the folders searched for each plugin format and exit")]
    pub list_plugin_paths: bool,

    #[arg(long, value_name = "SHELL", hide = true)]
    pub completions: Option<clap_complete::Shell>,

    #[arg(last = true, value_name = "QT_ARGS")]
    pub qt_args: Vec<String>,
}

impl Cli {
    pub fn session_choice(&self) -> session::Choice {
        match (&self.session, &self.session_path) {
            (Some(name), _) => session::Choice::Name(name.clone()),
            (None, Some(path)) => session::Choice::Path(path.clone()),
            (None, None) => session::Choice::Remembered,
        }
    }

    pub fn log_filter(&self) -> Option<String> {
        if let Some(level) = &self.log_level {
            return Some(level.clone());
        }
        const LEVELS: [&str; 6] = ["off", "error", "warn", "info", "debug", "trace"];
        if self.verbose == 0 && self.quiet == 0 {
            return None;
        }
        let index = (3 + self.verbose as i32 - self.quiet as i32).clamp(0, 5) as usize;
        Some(LEVELS[index].to_string())
    }

    pub fn plugin_path_overrides(&self) -> Vec<(Format, Vec<PathBuf>)> {
        let expand = |dirs: &[String]| -> Vec<PathBuf> {
            dirs.iter()
                .filter(|d| !d.is_empty())
                .map(|d| paths::expand(d))
                .collect()
        };
        vec![
            (Format::Lv2, expand(&self.lv2_path)),
            (Format::Clap, expand(&self.clap_path)),
            (Format::Vst3, expand(&self.vst3_path)),
            (Format::Vst2, expand(&self.vst2_path)),
            (Format::Ladspa, expand(&self.ladspa_path)),
        ]
    }

    pub fn options(&self) -> RunOptions {
        RunOptions {
            no_rules: self.no_rules,
            start_hidden: if self.hidden {
                Some(true)
            } else if self.show {
                Some(false)
            } else {
                None
            },
            no_tray: self.no_tray,
            osc: if self.no_osc {
                OscOverride::Off
            } else if let Some(port) = self.osc_port {
                OscOverride::Port(port)
            } else {
                OscOverride::None
            },
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum OscOverride {
    #[default]
    None,
    Off,
    Port(u16),
}

#[derive(Debug, Clone, Default)]
pub struct RunOptions {
    pub no_rules: bool,
    pub start_hidden: Option<bool>,
    pub no_tray: bool,
    pub osc: OscOverride,
}

static OPTIONS: OnceLock<RunOptions> = OnceLock::new();

pub fn set_options(options: RunOptions) {
    let _ = OPTIONS.set(options);
}

pub fn options() -> RunOptions {
    OPTIONS.get().cloned().unwrap_or_default()
}

pub fn hand_over(cli: &Cli, socket: &std::path::Path) -> ! {
    use zestbay_ctl::{Request, WindowAction, call};
    let timeout = std::time::Duration::from_secs(5);
    let mut code = 0;
    if cli.session_path.is_some() {
        eprintln!(
            "zestbay: ZestBay is already running. A folder session can only be opened at startup; quit it first with: zbctl quit"
        );
        zestbay_core::exit_now(1);
    }
    if let Some(name) = &cli.session {
        match call(socket, &Request::SessionSwitch { name: name.clone() }, timeout) {
            Ok(reply) if reply.ok => println!("Switching the running ZestBay to session \"{name}\""),
            Ok(reply) => {
                eprintln!("zestbay: {}", reply.error.unwrap_or_default());
                code = 1;
            }
            Err(e) => {
                eprintln!("zestbay: {e}");
                zestbay_core::exit_now(1);
            }
        }
    }
    if !cli.hidden {
        let _ = call(socket, &Request::Window { action: WindowAction::Show }, timeout);
    }
    println!(
        "ZestBay is already running{}. Use zbctl to control it.",
        if cli.hidden { "" } else { "; showed its window" }
    );
    zestbay_core::exit_now(code);
}

pub fn print_completions(shell: clap_complete::Shell) {
    clap_complete::generate(shell, &mut Cli::command(), "zestbay", &mut std::io::stdout());
}

pub fn print_sessions() {
    let remembered = session::remembered_name();
    let names = session::list();
    if names.is_empty() {
        println!("{} (not created yet)", session::DEFAULT_NAME);
        return;
    }
    for name in names {
        let marker = if name == remembered { "*" } else { " " };
        println!("{marker} {name}");
    }
}

pub fn print_plugin_paths() {
    for format in Format::ALL {
        println!("{}:", format.label());
        let dirs = paths::search_dirs(format);
        if dirs.is_empty() {
            println!("  (none)");
        }
        for dir in dirs {
            let note = if dir.is_dir() { "" } else { "  (missing)" };
            println!("  {}{note}", dir.display());
        }
    }
}

pub fn load_saved_plugin_paths() -> paths::PluginPaths {
    std::fs::read_to_string(session::root_dir().join("preferences.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .and_then(|mut v| v.get_mut("plugin_paths").map(serde_json::Value::take))
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Cli, clap::Error> {
        Cli::try_parse_from(std::iter::once("zestbay").chain(args.iter().copied()))
    }

    #[test]
    fn definition_is_consistent() {
        Cli::command().debug_assert();
    }

    #[test]
    fn sessions() {
        assert_eq!(parse(&[]).unwrap().session_choice(), session::Choice::Remembered);
        assert_eq!(
            parse(&["--session", "studio"]).unwrap().session_choice(),
            session::Choice::Name("studio".into())
        );
        assert_eq!(
            parse(&["--profile=live"]).unwrap().session_choice(),
            session::Choice::Name("live".into())
        );
        assert_eq!(
            parse(&["--session_path", "/tmp/x"]).unwrap().session_choice(),
            session::Choice::Path("/tmp/x".into())
        );
        assert_eq!(
            parse(&["--session-path=/tmp/y"]).unwrap().session_choice(),
            session::Choice::Path("/tmp/y".into())
        );
        assert!(parse(&["--session"]).is_err());
        assert!(parse(&["--session", "a", "--session-path", "/b"]).is_err());
    }

    #[test]
    fn unknown_flags_are_rejected() {
        assert!(parse(&["--frobnicate"]).is_err());
    }

    #[test]
    fn window_flags() {
        assert_eq!(parse(&["--daemon"]).unwrap().options().start_hidden, Some(true));
        assert_eq!(parse(&["--show"]).unwrap().options().start_hidden, Some(false));
        assert_eq!(parse(&[]).unwrap().options().start_hidden, None);
        assert!(parse(&["--hidden", "--show"]).is_err());
        assert!(parse(&["--hidden", "--no-tray"]).is_err());
    }

    #[test]
    fn osc_flags() {
        assert_eq!(parse(&["--osc-port", "9001"]).unwrap().options().osc, OscOverride::Port(9001));
        assert_eq!(parse(&["--no-osc"]).unwrap().options().osc, OscOverride::Off);
        assert!(parse(&["--osc-port", "80"]).is_err());
        assert!(parse(&["--osc-port", "9001", "--no-osc"]).is_err());
    }

    #[test]
    fn log_levels() {
        assert_eq!(parse(&[]).unwrap().log_filter(), None);
        assert_eq!(parse(&["-v"]).unwrap().log_filter().as_deref(), Some("debug"));
        assert_eq!(parse(&["-vvv"]).unwrap().log_filter().as_deref(), Some("trace"));
        assert_eq!(parse(&["-qq"]).unwrap().log_filter().as_deref(), Some("error"));
        assert_eq!(parse(&["-qqqq"]).unwrap().log_filter().as_deref(), Some("off"));
        assert_eq!(
            parse(&["--log-level", "zestbay=debug"]).unwrap().log_filter().as_deref(),
            Some("zestbay=debug")
        );
        assert!(parse(&["-v", "-q"]).is_err());
    }

    #[test]
    fn plugin_paths_split_and_repeat() {
        let cli = parse(&["--clap-path", "/a:/b", "--clap-path=/c", "--vst-path", "/v"]).unwrap();
        let overrides = cli.plugin_path_overrides();
        let clap = &overrides.iter().find(|(f, _)| *f == Format::Clap).unwrap().1;
        assert_eq!(clap, &vec![PathBuf::from("/a"), PathBuf::from("/b"), PathBuf::from("/c")]);
        let vst2 = &overrides.iter().find(|(f, _)| *f == Format::Vst2).unwrap().1;
        assert_eq!(vst2, &vec![PathBuf::from("/v")]);
    }

    #[test]
    fn qt_arguments_after_double_dash() {
        let cli = parse(&["--no-rules", "--", "-platform", "xcb"]).unwrap();
        assert!(cli.no_rules);
        assert_eq!(cli.qt_args, vec!["-platform".to_string(), "xcb".to_string()]);
    }
}
