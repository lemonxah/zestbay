use super::*;

#[derive(Default)]
pub(super) struct Router {
    wake: Option<pipewire::channel::Sender<()>>,
    waiting: VecDeque<PwCommand>,
    deferred: Vec<PwCommand>,
}

#[derive(Debug, PartialEq, Eq)]
enum WhileDisconnected {
    Answer,
    Drop,
    Keep,
}

pub(super) fn lock(router: &Mutex<Router>) -> std::sync::MutexGuard<'_, Router> {
    router.lock().unwrap_or_else(|e| e.into_inner())
}

pub(super) fn route(router: &Mutex<Router>, cmd: PwCommand, event_tx: &Sender<PwEvent>) {
    let wake = lock(router).accept(cmd, event_tx);
    if let Some(wake) = wake
        && wake.send(()).is_err()
    {
        lock(router).disconnect(event_tx);
    }
}

fn value_slot(cmd: &PwCommand) -> Option<(u64, Option<usize>)> {
    match cmd {
        PwCommand::SetPluginParameter {
            instance_id,
            port_index,
            ..
        } => Some((*instance_id, Some(*port_index))),
        PwCommand::SetPluginBypass { instance_id, .. } => Some((*instance_id, None)),
        _ => None,
    }
}

fn keep_latest(deferred: &mut Vec<PwCommand>, cmd: PwCommand) {
    if let Some(slot) = value_slot(&cmd) {
        for earlier in deferred.iter_mut().rev() {
            match value_slot(earlier) {
                Some(other) if other == slot => {
                    *earlier = cmd;
                    return;
                }
                Some(_) => {}
                None => break,
            }
        }
    }
    deferred.push(cmd);
}

fn while_disconnected(cmd: &PwCommand) -> WhileDisconnected {
    match cmd {
        PwCommand::RequestPluginStates => WhileDisconnected::Answer,
        PwCommand::Connect { .. }
        | PwCommand::Disconnect { .. }
        | PwCommand::OpenPluginUI { .. }
        | PwCommand::ClosePluginUI { .. }
        | PwCommand::StartMidiLearn { .. }
        | PwCommand::CancelMidiLearn
        | PwCommand::SetMediaNames { .. }
        | PwCommand::ForceQuantum { .. }
        | PwCommand::ForceRate { .. }
        | PwCommand::ResetXruns
        | PwCommand::SetNodeVolume { .. }
        | PwCommand::SetNodeMute { .. }
        | PwCommand::SetNodeHwVolume { .. }
        | PwCommand::ResendNodeHwVolume { .. }
        | PwCommand::SetNodeHwMute { .. }
        | PwCommand::SetDeviceProfile { .. } => WhileDisconnected::Drop,
        _ => WhileDisconnected::Keep,
    }
}

impl Router {
    fn accept(
        &mut self,
        cmd: PwCommand,
        event_tx: &Sender<PwEvent>,
    ) -> Option<pipewire::channel::Sender<()>> {
        match self.wake.clone() {
            Some(wake) => {
                self.waiting.push_back(cmd);
                Some(wake)
            }
            None => {
                self.park(cmd, event_tx);
                None
            }
        }
    }

    fn park(&mut self, cmd: PwCommand, event_tx: &Sender<PwEvent>) {
        match while_disconnected(&cmd) {
            WhileDisconnected::Answer => {
                let _ = event_tx.send(PwEvent::Plugin(PluginEvent::PluginStatesDone));
            }
            WhileDisconnected::Drop => log::debug!("PipeWire disconnected; dropping {:?}", cmd),
            WhileDisconnected::Keep => keep_latest(&mut self.deferred, cmd),
        }
    }

    pub(super) fn disconnect(&mut self, event_tx: &Sender<PwEvent>) {
        self.wake = None;
        for cmd in std::mem::take(&mut self.waiting) {
            self.park(cmd, event_tx);
        }
    }

    pub(super) fn connect(&mut self, wake: pipewire::channel::Sender<()>) {
        self.waiting.extend(self.deferred.drain(..));
        self.wake = Some(wake);
    }

    pub(super) fn take_waiting(&mut self) -> Vec<PwCommand> {
        self.waiting.drain(..).collect()
    }
}

#[cfg(test)]
mod tests;
