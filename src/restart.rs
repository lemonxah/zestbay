use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

const WAIT_ENV: &str = "ZESTBAY_RESTART_WAIT_PID";

static ORIGINAL_ARGS: OnceLock<Vec<OsString>> = OnceLock::new();

pub fn remember_args() {
    let _ = ORIGINAL_ARGS.set(std::env::args_os().skip(1).collect());
}

pub fn wait_for_previous() {
    let Some(pid) = std::env::var(WAIT_ENV).ok().and_then(|v| v.parse::<i32>().ok()) else {
        return;
    };
    unsafe { std::env::remove_var(WAIT_ENV) };
    let started = Instant::now();
    while unsafe { libc::kill(pid, 0) } == 0 && started.elapsed() < Duration::from_secs(20) {
        std::thread::sleep(Duration::from_millis(100));
    }
}

const VALUE_FLAGS: [&str; 4] = ["--session", "--profile", "--session-path", "--session_path"];
const WINDOW_FLAGS: [&str; 3] = ["--hidden", "--daemon", "--show"];

pub fn relaunch_args(
    original: &[OsString],
    session: Option<&str>,
    session_dir: &Path,
    hidden: bool,
) -> Vec<OsString> {
    let mut out: Vec<OsString> = Vec::new();
    let mut rest: Vec<OsString> = Vec::new();
    let mut iter = original.iter();
    while let Some(arg) = iter.next() {
        let text = arg.to_string_lossy();
        if text == "--" {
            rest.push(arg.clone());
            rest.extend(iter.by_ref().cloned());
            break;
        }
        if VALUE_FLAGS.contains(&text.as_ref()) {
            iter.next();
            continue;
        }
        if VALUE_FLAGS.iter().any(|f| text.starts_with(&format!("{f}="))) {
            continue;
        }
        if WINDOW_FLAGS.contains(&text.as_ref()) {
            continue;
        }
        out.push(arg.clone());
    }
    match session {
        Some(name) => {
            out.push("--session".into());
            out.push(name.into());
        }
        None => {
            out.push("--session-path".into());
            out.push(session_dir.as_os_str().to_os_string());
        }
    }
    out.push(if hidden { "--hidden" } else { "--show" }.into());
    out.extend(rest);
    out
}

fn executable() -> std::io::Result<PathBuf> {
    let exe = std::env::current_exe()?;
    let text = exe.as_os_str().to_string_lossy();
    match text.strip_suffix(" (deleted)") {
        Some(path) => Ok(PathBuf::from(path)),
        None => Ok(exe),
    }
}

pub fn spawn_replacement(session: Option<&str>, session_dir: &Path, hidden: bool) -> std::io::Result<()> {
    use std::os::unix::process::CommandExt;
    let original = ORIGINAL_ARGS.get().cloned().unwrap_or_default();
    let args = relaunch_args(&original, session, session_dir, hidden);
    let exe = executable()?;
    log::info!(
        "Restarting: {} {}",
        exe.display(),
        args.iter().map(|a| a.to_string_lossy()).collect::<Vec<_>>().join(" ")
    );
    let mut command = std::process::Command::new(&exe);
    crate::renderer::forget_choice(&mut command);
    command
        .args(&args)
        .env(WAIT_ENV, std::process::id().to_string())
        .stdin(std::process::Stdio::null())
        .process_group(0)
        .spawn()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsStr;

    fn os(list: &[&str]) -> Vec<OsString> {
        list.iter().map(|s| OsStr::new(s).to_os_string()).collect()
    }

    #[test]
    fn relaunch_keeps_options_and_reopens_the_current_session() {
        let args = relaunch_args(
            &os(&["--no-rules", "--session", "old", "--hidden", "-v", "--", "-platform", "xcb"]),
            Some("live"),
            Path::new("/unused"),
            false,
        );
        assert_eq!(args, os(&["--no-rules", "-v", "--session", "live", "--show", "--", "-platform", "xcb"]));
    }

    #[test]
    fn relaunch_uses_the_folder_for_path_sessions() {
        let args = relaunch_args(
            &os(&["--profile=old", "--session_path", "/x", "--daemon"]),
            None,
            Path::new("/data/set"),
            true,
        );
        assert_eq!(args, os(&["--session-path", "/data/set", "--hidden"]));
    }
}
