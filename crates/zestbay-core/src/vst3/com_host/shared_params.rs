use super::*;

pub struct Vst3SharedParams {
    pub port_updates: SharedPortUpdates,
    pub ids: Vec<ParamID>,
    pub id_index: Vec<(ParamID, usize)>,
    pub controller_bits: Vec<AtomicU32>,
    pub restart_flags: AtomicI32,
}

impl Vst3SharedParams {
    pub fn new(port_updates: SharedPortUpdates, ids: Vec<ParamID>) -> Self {
        let mut id_index: Vec<(ParamID, usize)> =
            ids.iter().enumerate().map(|(i, &id)| (id, i)).collect();
        id_index.sort_unstable_by_key(|&(id, _)| id);
        let controller_bits = port_updates
            .control_inputs
            .iter()
            .map(|s| AtomicU32::new(s.value.load().to_bits()))
            .collect();
        Self {
            port_updates,
            ids,
            id_index,
            controller_bits,
            restart_flags: AtomicI32::new(0),
        }
    }

    pub fn index_of(&self, id: ParamID) -> Option<usize> {
        self.id_index
            .binary_search_by_key(&id, |&(pid, _)| pid)
            .ok()
            .map(|pos| self.id_index[pos].1)
    }
}
