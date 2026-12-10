use super::*;

pub struct MappingSwap {
    current: AtomicPtr<ResolvedMappings>,
    published: AtomicU64,
    rt_seen: AtomicU64,
    in_cycle: AtomicBool,
}

impl MappingSwap {
    pub fn new(initial: Arc<ResolvedMappings>) -> Self {
        Self {
            current: AtomicPtr::new(Arc::into_raw(initial) as *mut _),
            published: AtomicU64::new(0),
            rt_seen: AtomicU64::new(0),
            in_cycle: AtomicBool::new(false),
        }
    }

    pub fn publish(&self, new: Arc<ResolvedMappings>) -> (u64, Arc<ResolvedMappings>) {
        let old = self
            .current
            .swap(Arc::into_raw(new) as *mut _, Ordering::SeqCst);
        let epoch = self.published.fetch_add(1, Ordering::SeqCst) + 1;
        (epoch, unsafe { Arc::from_raw(old) })
    }

    pub fn rt_enter(&self) -> (u64, *const ResolvedMappings) {
        self.in_cycle.store(true, Ordering::SeqCst);
        let epoch = self.published.load(Ordering::SeqCst);
        let ptr = self.current.load(Ordering::SeqCst);
        (epoch, ptr)
    }

    pub fn rt_exit(&self, epoch: u64) {
        self.rt_seen.store(epoch, Ordering::SeqCst);
        self.in_cycle.store(false, Ordering::SeqCst);
    }

    pub(super) fn releasable(&self) -> impl Fn(u64) -> bool {
        let idle = !self.in_cycle.load(Ordering::SeqCst);
        let seen = self.rt_seen.load(Ordering::SeqCst);
        move |epoch| idle || epoch <= seen
    }
}

impl Drop for MappingSwap {
    fn drop(&mut self) {
        let p = *self.current.get_mut();
        if !p.is_null() {
            unsafe { drop(Arc::from_raw(p)) };
        }
    }
}
