use super::*;

pub(super) struct TimerEntry {
    pub(super) plugin: *const ClapPlugin,
    pub(super) period: Duration,
    pub(super) next_due: Instant,
}

unsafe impl Send for TimerEntry {}

static TIMERS: Mutex<Option<HashMap<u32, TimerEntry>>> = Mutex::new(None);
static NEXT_TIMER_ID: Mutex<u32> = Mutex::new(1);

pub(super) fn with_timers<F, R>(f: F) -> R
where
    F: FnOnce(&mut HashMap<u32, TimerEntry>) -> R,
{
    let mut lock = TIMERS.lock().unwrap_or_else(|e| e.into_inner());
    let map = lock.get_or_insert_with(HashMap::new);
    f(map)
}

pub(super) fn fire_timers() {
    let now = Instant::now();
    let due: Vec<u32> = with_timers(|timers| {
        let mut due = Vec::new();
        for (&id, e) in timers.iter_mut() {
            if now >= e.next_due {
                e.next_due = now + e.period;
                due.push(id);
            }
        }
        due
    });
    for id in due {
        let Some(plugin) = with_timers(|t| t.get(&id).map(|e| e.plugin)) else {
            continue;
        };
        unsafe {
            let ext = plugin_ext::<clap_sys::ext::timer_support::clap_plugin_timer_support>(
                plugin,
                clap_sys::ext::timer_support::CLAP_EXT_TIMER_SUPPORT,
            );
            if let Some(on_timer) = ext.and_then(|e| e.on_timer) {
                on_timer(plugin, id);
            }
        }
    }
}

pub static CLAP_HOST_TIMER_SUPPORT: clap_sys::ext::timer_support::clap_host_timer_support =
    clap_sys::ext::timer_support::clap_host_timer_support {
        register_timer: Some(host_timer_register),
        unregister_timer: Some(host_timer_unregister),
    };

unsafe extern "C" fn host_timer_register(
    host: *const clap_sys::host::clap_host,
    period_ms: u32,
    timer_id: *mut u32,
) -> bool {
    if timer_id.is_null() {
        return false;
    }
    let plugin = unsafe { callback_plugin(host) };
    if plugin.is_null() {
        log::warn!("CLAP timer: cannot find plugin for host {:?}", host);
        return false;
    }
    let id = {
        let mut next = NEXT_TIMER_ID.lock().unwrap_or_else(|e| e.into_inner());
        let id = *next;
        *next = next.wrapping_add(1).max(1);
        id
    };
    let period = Duration::from_millis(period_ms.max(1) as u64);
    with_timers(|t| {
        t.insert(
            id,
            TimerEntry {
                plugin,
                period,
                next_due: Instant::now() + period,
            },
        );
    });
    unsafe {
        *timer_id = id;
    }
    log::debug!("CLAP timer registered: id={} period={}ms", id, period_ms);
    true
}

unsafe extern "C" fn host_timer_unregister(
    _host: *const clap_sys::host::clap_host,
    timer_id: u32,
) -> bool {
    let removed = with_timers(|timers| timers.remove(&timer_id).is_some());
    if removed {
        log::debug!("CLAP timer unregistered: id={}", timer_id);
    }
    removed
}
