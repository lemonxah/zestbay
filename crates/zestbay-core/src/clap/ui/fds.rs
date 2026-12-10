use super::*;

pub(super) struct FdEntry {
    pub(super) plugin: *const ClapPlugin,
    pub(super) fd: i32,
    pub(super) flags: u32,
}

unsafe impl Send for FdEntry {}

static FDS: Mutex<Vec<FdEntry>> = Mutex::new(Vec::new());

pub(super) fn with_fds<F, R>(f: F) -> R
where
    F: FnOnce(&mut Vec<FdEntry>) -> R,
{
    let mut lock = FDS.lock().unwrap_or_else(|e| e.into_inner());
    f(&mut lock)
}

pub(super) fn poll_fds() {
    use clap_sys::ext::posix_fd_support::*;

    let entries: Vec<(*const ClapPlugin, i32, u32)> =
        with_fds(|f| f.iter().map(|e| (e.plugin, e.fd, e.flags)).collect());
    if entries.is_empty() {
        return;
    }
    let mut pfds: Vec<libc::pollfd> = entries
        .iter()
        .map(|&(_, fd, flags)| {
            let mut events: libc::c_short = 0;
            if flags & CLAP_POSIX_FD_READ != 0 {
                events |= libc::POLLIN;
            }
            if flags & CLAP_POSIX_FD_WRITE != 0 {
                events |= libc::POLLOUT;
            }
            libc::pollfd {
                fd,
                events,
                revents: 0,
            }
        })
        .collect();
    let ready = unsafe { libc::poll(pfds.as_mut_ptr(), pfds.len() as libc::nfds_t, 0) };
    if ready <= 0 {
        return;
    }
    for (pfd, &(plugin, fd, _)) in pfds.iter().zip(entries.iter()) {
        if pfd.revents == 0 {
            continue;
        }
        let still_registered =
            with_fds(|f| f.iter().any(|e| std::ptr::eq(e.plugin, plugin) && e.fd == fd));
        if !still_registered {
            continue;
        }
        let mut flags = 0;
        if pfd.revents & libc::POLLIN != 0 {
            flags |= CLAP_POSIX_FD_READ;
        }
        if pfd.revents & libc::POLLOUT != 0 {
            flags |= CLAP_POSIX_FD_WRITE;
        }
        if pfd.revents & (libc::POLLERR | libc::POLLHUP | libc::POLLNVAL) != 0 {
            flags |= CLAP_POSIX_FD_ERROR;
        }
        unsafe {
            let ext = plugin_ext::<clap_plugin_posix_fd_support>(plugin, CLAP_EXT_POSIX_FD_SUPPORT);
            if let Some(on_fd) = ext.and_then(|e| e.on_fd) {
                on_fd(plugin, fd, flags);
            }
        }
    }
}

pub static CLAP_HOST_POSIX_FD_SUPPORT: clap_sys::ext::posix_fd_support::clap_host_posix_fd_support =
    clap_sys::ext::posix_fd_support::clap_host_posix_fd_support {
        register_fd: Some(host_register_fd),
        modify_fd: Some(host_modify_fd),
        unregister_fd: Some(host_unregister_fd),
    };

unsafe extern "C" fn host_register_fd(
    host: *const clap_sys::host::clap_host,
    fd: i32,
    flags: u32,
) -> bool {
    let plugin = unsafe { callback_plugin(host) };
    if plugin.is_null() || fd < 0 {
        return false;
    }
    with_fds(|f| {
        if f.iter().any(|e| std::ptr::eq(e.plugin, plugin) && e.fd == fd) {
            return false;
        }
        f.push(FdEntry { plugin, fd, flags });
        true
    })
}

unsafe extern "C" fn host_modify_fd(
    host: *const clap_sys::host::clap_host,
    fd: i32,
    flags: u32,
) -> bool {
    let plugin = unsafe { callback_plugin(host) };
    with_fds(|f| {
        match f.iter_mut().find(|e| std::ptr::eq(e.plugin, plugin) && e.fd == fd) {
            Some(e) => {
                e.flags = flags;
                true
            }
            None => false,
        }
    })
}

unsafe extern "C" fn host_unregister_fd(host: *const clap_sys::host::clap_host, fd: i32) -> bool {
    let plugin = unsafe { callback_plugin(host) };
    with_fds(|f| {
        let before = f.len();
        f.retain(|e| !(std::ptr::eq(e.plugin, plugin) && e.fd == fd));
        f.len() != before
    })
}
