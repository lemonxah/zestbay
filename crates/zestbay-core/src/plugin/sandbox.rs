use std::io::Write;
use std::process::Command;
use std::time::{Duration, Instant};

use serde::Deserialize;
#[cfg(test)]
use serde::Serialize;

#[derive(Debug)]
pub enum SandboxResult<T> {
    Ok(T),
    #[allow(dead_code)]
    Crashed {
        signal: Option<i32>,
        description: String,
    },
    Timeout,
    #[allow(dead_code)]
    ForkFailed(String),
}

pub fn exec_scan(format: &str, path: &std::path::Path) -> SandboxResult<Vec<crate::plugin::PluginInfo>> {
    use std::os::fd::AsRawFd;
    let exe = match std::env::current_exe() {
        Ok(exe) => exe,
        Err(e) => return SandboxResult::ForkFailed(e.to_string()),
    };
    let mut child = match Command::new(exe)
        .arg("--scan-plugin")
        .arg(format)
        .arg(path)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .spawn()
    {
        Ok(child) => child,
        Err(e) => return SandboxResult::ForkFailed(e.to_string()),
    };
    let stdout = child.stdout.take().expect("scanner stdout is piped");
    let (result, data) = collect_child_output(
        child.id() as i32,
        stdout.as_raw_fd(),
        Some(Instant::now() + Duration::from_secs(10)),
    );
    decode_scan_result(result, &data)
}

pub fn run_scan_main(args: &[String]) -> ! {
    use std::os::fd::FromRawFd;
    if args.len() != 2 {
        crate::exit_now(2);
    }
    unsafe {
        libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
        if libc::getppid() == 1 { libc::_exit(1); }
    }
    let result_fd = unsafe { libc::fcntl(libc::STDOUT_FILENO, libc::F_DUPFD_CLOEXEC, 3) };
    if result_fd < 0 || unsafe { libc::dup2(libc::STDERR_FILENO, libc::STDOUT_FILENO) } < 0 {
        crate::exit_now(1);
    }
    let mut result = unsafe { std::fs::File::from_raw_fd(result_fd) };
    let mut plugins = Vec::new();
    let path = std::path::Path::new(&args[1]);
    match args[0].as_str() {
        "clap" => crate::clap::scanner::scan_clap_file(path, &mut plugins),
        "vst3" => crate::vst3::scanner::scan_vst3_bundle(path, &mut plugins),
        "vst2" => crate::vst2::scanner::scan_vst2_file(path, &mut plugins),
        "ladspa" => crate::ladspa::scanner::scan_ladspa_file(path, &mut plugins),
        _ => crate::exit_now(2),
    }
    let ok = serde_json::to_writer(&mut result, &plugins).is_ok() && result.flush().is_ok();
    crate::exit_now(if ok { 0 } else { 1 });
}

fn decode_scan_result<T: for<'de> Deserialize<'de>>(result: WaitResult, data: &[u8]) -> SandboxResult<T> {
    match result {
        WaitResult::Exited(0) => match serde_json::from_slice(data) {
            Ok(value) => SandboxResult::Ok(value),
            Err(e) => SandboxResult::Crashed {
                signal: None,
                description: format!("invalid scanner output: {e}"),
            },
        },
        WaitResult::Exited(code) => SandboxResult::Crashed {
            signal: None,
            description: format!("scanner exited with code {code}"),
        },
        WaitResult::Signaled(sig) => SandboxResult::Crashed {
            signal: Some(sig),
            description: signal_name(sig).to_string(),
        },
        WaitResult::Timeout => SandboxResult::Timeout,
        WaitResult::Error(e) => SandboxResult::ForkFailed(e),
    }
}

#[cfg(test)]
pub fn fork_scan<T, F>(closure: F, timeout: Option<Duration>) -> SandboxResult<T>
where
    T: Serialize + for<'de> Deserialize<'de>,
    F: FnOnce() -> T,
{
    let mut pipe_fds = [0i32; 2];
    if unsafe { libc::pipe2(pipe_fds.as_mut_ptr(), libc::O_CLOEXEC) } != 0 {
        return SandboxResult::ForkFailed(format!(
            "pipe2() failed: {}",
            std::io::Error::last_os_error()
        ));
    }
    let (read_fd, write_fd) = (pipe_fds[0], pipe_fds[1]);

    let pid = unsafe { libc::fork() };

    match pid {
        -1 => {
            unsafe {
                libc::close(read_fd);
                libc::close(write_fd);
            }
            SandboxResult::ForkFailed("fork() failed".to_string())
        }

        0 => {
            unsafe { libc::close(read_fd) };

            unsafe {
                libc::signal(libc::SIGSEGV, libc::SIG_DFL);
                libc::signal(libc::SIGABRT, libc::SIG_DFL);
                libc::signal(libc::SIGBUS, libc::SIG_DFL);
                libc::signal(libc::SIGFPE, libc::SIG_DFL);
            }

            let result = closure();

            if let Ok(json) = serde_json::to_vec(&result) {
                let mut file = unsafe { std::os::unix::io::FromRawFd::from_raw_fd(write_fd) };
                let _: std::io::Result<()> = (|| {
                    let file: &mut std::fs::File = &mut file;
                    file.write_all(&json)?;
                    file.flush()?;
                    Ok(())
                })();
                std::mem::forget(file);
            }

            unsafe { libc::close(write_fd) };

            unsafe { libc::_exit(0) };
        }

        child_pid => {
            unsafe { libc::close(write_fd) };

            let deadline = timeout.map(|d| Instant::now() + d);
            let (wait_result, pipe_data) = collect_child_output(child_pid, read_fd, deadline);
            unsafe { libc::close(read_fd) };

            match wait_result {
                WaitResult::Exited(0) => {
                    match serde_json::from_slice(&pipe_data) {
                        Ok(value) => SandboxResult::Ok(value),
                        Err(e) => SandboxResult::Crashed {
                            signal: None,
                            description: format!(
                                "child exited OK but output deserialization failed: {}",
                                e
                            ),
                        },
                    }
                }
                WaitResult::Exited(code) => SandboxResult::Crashed {
                    signal: None,
                    description: format!("child exited with code {}", code),
                },
                WaitResult::Signaled(sig) => SandboxResult::Crashed {
                    signal: Some(sig),
                    description: format!("child killed by signal {} ({})", sig, signal_name(sig)),
                },
                WaitResult::Timeout => SandboxResult::Timeout,
                WaitResult::Error(e) => SandboxResult::ForkFailed(format!("waitpid failed: {}", e)),
            }
        }
    }
}

enum WaitResult {
    Exited(i32),
    Signaled(i32),
    Timeout,
    Error(String),
}

fn decode_status(status: i32) -> WaitResult {
    if libc::WIFEXITED(status) {
        WaitResult::Exited(libc::WEXITSTATUS(status))
    } else if libc::WIFSIGNALED(status) {
        WaitResult::Signaled(libc::WTERMSIG(status))
    } else {
        WaitResult::Exited(-1)
    }
}

fn try_reap(pid: i32) -> Option<WaitResult> {
    loop {
        let mut status = 0i32;
        let ret = unsafe { libc::waitpid(pid, &mut status, libc::WNOHANG) };
        if ret < 0 {
            let errno = std::io::Error::last_os_error();
            if errno.raw_os_error() == Some(libc::EINTR) {
                continue;
            }
            return Some(WaitResult::Error(errno.to_string()));
        }
        if ret == pid {
            return Some(decode_status(status));
        }
        return None;
    }
}

fn kill_and_reap(pid: i32) {
    unsafe { libc::kill(pid, libc::SIGKILL) };
    loop {
        let mut status = 0i32;
        let ret = unsafe { libc::waitpid(pid, &mut status, 0) };
        if ret < 0 && std::io::Error::last_os_error().raw_os_error() == Some(libc::EINTR) {
            continue;
        }
        break;
    }
}

fn drain_nonblocking(fd: i32, out: &mut Vec<u8>) -> bool {
    let mut chunk = [0u8; 16384];
    loop {
        let n = unsafe { libc::read(fd, chunk.as_mut_ptr().cast(), chunk.len()) };
        if n > 0 {
            out.extend_from_slice(&chunk[..n as usize]);
            continue;
        }
        if n == 0 {
            return true;
        }
        match std::io::Error::last_os_error().raw_os_error() {
            Some(libc::EINTR) => continue,
            Some(libc::EAGAIN) => return false,
            _ => return true,
        }
    }
}

fn collect_child_output(
    pid: i32,
    read_fd: i32,
    deadline: Option<Instant>,
) -> (WaitResult, Vec<u8>) {
    unsafe {
        let flags = libc::fcntl(read_fd, libc::F_GETFL);
        libc::fcntl(read_fd, libc::F_SETFL, flags | libc::O_NONBLOCK);
    }

    let mut data = Vec::new();
    let mut eof = false;
    loop {
        if !eof {
            eof = drain_nonblocking(read_fd, &mut data);
        }

        if let Some(res) = try_reap(pid) {
            if !eof {
                drain_nonblocking(read_fd, &mut data);
            }
            return (res, data);
        }

        let wait_ms = match deadline {
            Some(dl) => {
                let now = Instant::now();
                if now >= dl {
                    kill_and_reap(pid);
                    return (WaitResult::Timeout, data);
                }
                (dl - now).as_millis().min(50) as i32
            }
            None => 50,
        };

        if eof {
            std::thread::sleep(Duration::from_millis(wait_ms.clamp(1, 5) as u64));
        } else {
            let mut pfd = libc::pollfd {
                fd: read_fd,
                events: libc::POLLIN,
                revents: 0,
            };
            unsafe { libc::poll(&mut pfd, 1, wait_ms.max(1)) };
        }
    }
}

pub(crate) fn signal_name(sig: i32) -> &'static str {
    match sig {
        libc::SIGSEGV => "SIGSEGV (segmentation fault)",
        libc::SIGABRT => "SIGABRT (aborted)",
        libc::SIGBUS => "SIGBUS (bus error)",
        libc::SIGFPE => "SIGFPE (floating point exception)",
        libc::SIGKILL => "SIGKILL (killed)",
        libc::SIGILL => "SIGILL (illegal instruction)",
        libc::SIGTERM => "SIGTERM (terminated)",
        _ => "unknown signal",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fork_scan_returns_value() {
        match fork_scan(|| vec![1u32, 2, 3], Some(Duration::from_secs(10))) {
            SandboxResult::Ok(v) => assert_eq!(v, vec![1, 2, 3]),
            other => panic!("unexpected {:?}", other),
        }
    }

    #[test]
    fn fork_scan_large_output_succeeds() {
        let res = fork_scan(|| "x".repeat(1024 * 1024), Some(Duration::from_secs(20)));
        match res {
            SandboxResult::Ok(s) => assert_eq!(s.len(), 1024 * 1024),
            other => panic!("unexpected {:?}", other),
        }
    }

    #[test]
    fn fork_scan_hung_child_times_out_promptly() {
        let start = Instant::now();
        let res: SandboxResult<u32> = fork_scan(
            || loop {
                unsafe { libc::sleep(1000) };
            },
            Some(Duration::from_millis(300)),
        );
        assert!(matches!(res, SandboxResult::Timeout), "got {:?}", res);
        assert!(start.elapsed() < Duration::from_secs(5), "took {:?}", start.elapsed());
    }

    #[test]
    fn fork_scan_reports_signal() {
        let res: SandboxResult<u32> = fork_scan(
            || {
                unsafe { libc::raise(libc::SIGSEGV) };
                0
            },
            Some(Duration::from_secs(10)),
        );
        match res {
            SandboxResult::Crashed { signal, .. } => assert_eq!(signal, Some(libc::SIGSEGV)),
            other => panic!("unexpected {:?}", other),
        }
    }

}
