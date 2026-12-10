use super::*;

#[test]
fn commands_in_flight_when_the_connection_drops_are_kept() {
    let (event_tx, event_rx) = std::sync::mpsc::channel();
    let mut router = Router::default();
    let (wake, _held) = pipewire::channel::channel::<()>();
    router.connect(wake);
    assert!(
        router
            .accept(PwCommand::RemovePlugin { instance_id: 4 }, &event_tx)
            .is_some()
    );
    router.accept(
        PwCommand::SetNodeVolume {
            node_id: 1,
            volume: 0.5,
        },
        &event_tx,
    );
    router.accept(PwCommand::RequestPluginStates, &event_tx);
    assert_eq!(router.waiting.len(), 3);
    router.disconnect(&event_tx);
    assert!(router.waiting.is_empty());
    assert!(matches!(
        router.deferred.as_slice(),
        [PwCommand::RemovePlugin { instance_id: 4 }]
    ));
    assert!(matches!(
        event_rx.try_recv(),
        Ok(PwEvent::Plugin(PluginEvent::PluginStatesDone))
    ));
    assert!(
        router
            .accept(PwCommand::RemovePlugin { instance_id: 5 }, &event_tx)
            .is_none()
    );
    let (wake, _held) = pipewire::channel::channel::<()>();
    router.connect(wake);
    let replayed = router.take_waiting();
    assert!(matches!(
        replayed.as_slice(),
        [
            PwCommand::RemovePlugin { instance_id: 4 },
            PwCommand::RemovePlugin { instance_id: 5 }
        ]
    ));
    assert!(router.deferred.is_empty());
}

#[test]
fn a_command_is_not_lost_when_the_loop_is_already_gone() {
    let (event_tx, _event_rx) = std::sync::mpsc::channel();
    let router = Mutex::new(Router::default());
    let (wake, gone) = pipewire::channel::channel::<()>();
    lock(&router).connect(wake);
    drop(gone);
    route(&router, PwCommand::RemovePlugin { instance_id: 8 }, &event_tx);
    let r = lock(&router);
    assert!(r.wake.is_none() || r.waiting.len() == 1);
    assert_eq!(r.waiting.len() + r.deferred.len(), 1);
}

fn parameter(instance_id: u64, port_index: usize, value: f32) -> PwCommand {
    PwCommand::SetPluginParameter {
        instance_id,
        port_index,
        value,
    }
}

fn kept_values(deferred: &[PwCommand]) -> Vec<(u64, usize, f32)> {
    deferred
        .iter()
        .filter_map(|cmd| match cmd {
            PwCommand::SetPluginParameter {
                instance_id,
                port_index,
                value,
            } => Some((*instance_id, *port_index, *value)),
            _ => None,
        })
        .collect()
}

#[test]
fn a_slider_dragged_during_an_outage_keeps_one_value() {
    let mut deferred = Vec::new();
    for step in 0..500 {
        keep_latest(&mut deferred, parameter(1, 0, step as f32));
        keep_latest(&mut deferred, parameter(1, 1, -(step as f32)));
        keep_latest(&mut deferred, parameter(2, 0, 0.5));
    }
    assert_eq!(
        kept_values(&deferred),
        vec![(1, 0, 499.0), (1, 1, -499.0), (2, 0, 0.5)]
    );
}

#[test]
fn a_value_set_after_another_command_is_not_moved_before_it() {
    let mut deferred = Vec::new();
    keep_latest(&mut deferred, parameter(1, 0, 0.1));
    keep_latest(&mut deferred, PwCommand::RemovePlugin { instance_id: 3 });
    keep_latest(&mut deferred, parameter(1, 0, 0.9));
    assert_eq!(deferred.len(), 3);
    assert_eq!(kept_values(&deferred), vec![(1, 0, 0.1), (1, 0, 0.9)]);
    assert!(matches!(
        deferred[1],
        PwCommand::RemovePlugin { instance_id: 3 }
    ));
}

#[test]
fn only_lasting_commands_wait_for_a_reconnect() {
    assert_eq!(
        while_disconnected(&PwCommand::RequestPluginStates),
        WhileDisconnected::Answer
    );
    assert_eq!(
        while_disconnected(&PwCommand::CancelMidiLearn),
        WhileDisconnected::Drop
    );
    assert_eq!(
        while_disconnected(&PwCommand::RemovePlugin { instance_id: 1 }),
        WhileDisconnected::Keep
    );
}
