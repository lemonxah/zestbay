use super::*;
use crate::plugin::types::PortUpdates;

fn request() -> (OpenUiRequest, std::sync::mpsc::Receiver<PwEvent>) {
    let (cmd_tx, _) = std::sync::mpsc::channel();
    let (event_tx, events) = std::sync::mpsc::channel();
    let req = OpenUiRequest {
        plugin_uri: "urn:zestbay:test:window".into(),
        instance_id: 7,
        cmd_tx,
        event_tx,
        control_values: Vec::new(),
        port_updates: Arc::new(PortUpdates {
            control_inputs: Vec::new(),
            control_outputs: Vec::new(),
            atom_outputs: Vec::new(),
            atom_inputs: Vec::new(),
        }),
        urid_mapper: Arc::new(UridMapper::new()),
        lv2_handle: ptr::null_mut(),
        extension_data_fn: None,
        sample_rate: 48000.0,
    };
    (req, events)
}

fn controller(req: &OpenUiRequest, closing: &Arc<AtomicBool>) -> (*mut c_void, Box<UiHostFeatures>) {
    let features = UiHostFeatures::new(&req.urid_mapper, None, ptr::null_mut(), req.sample_rate);
    let controller = Box::new(UiController {
        instance_id: req.instance_id,
        cmd_tx: req.cmd_tx.clone(),
        symbol_to_index: Vec::new(),
        port_updates: None,
        closing: closing.clone(),
        ui_closed: AtomicBool::new(false),
    });
    (Box::into_raw(controller) as *mut c_void, features)
}

unsafe extern "C" fn crashing_show(_widget: *mut ExternalUiWidget) {
    unsafe { libc::raise(libc::SIGSEGV) };
}

#[test]
fn a_window_that_crashes_while_showing_is_reported_as_crashed() {
    let (req, events) = request();
    let mut widget = ExternalUiWidget { run: None, show: Some(crashing_show), hide: None };
    assert_eq!(unsafe { show_external_ui(&req, &mut widget) }, Err(OpenFailure::Crashed));
    assert!(matches!(
        events.try_recv(),
        Ok(PwEvent::Plugin(PluginEvent::PluginError { instance_id: Some(7), fatal: false, .. }))
    ));
    widget.show = None;
    assert_eq!(unsafe { show_external_ui(&req, &mut widget) }, Ok(()));
}

#[test]
fn a_crashed_window_keeps_the_memory_its_plugin_may_still_use() {
    let (req, _events) = request();
    let closing = Arc::new(AtomicBool::new(false));
    let (controller_ptr, features) = controller(&req, &closing);
    let mapper = Arc::downgrade(&req.urid_mapper);
    discard_failed_window(OpenFailure::Crashed, controller_ptr, features, &closing);
    drop(req);
    assert!(mapper.upgrade().is_some());
    assert_eq!(Arc::strong_count(&closing), 2);
    assert!(closing.load(Ordering::Acquire));
    unsafe { external_ui_closed(controller_ptr) };
    unsafe { drop(Box::from_raw(controller_ptr as *mut UiController)) };
}

#[test]
fn a_window_that_only_failed_to_open_is_freed() {
    let (req, _events) = request();
    let closing = Arc::new(AtomicBool::new(false));
    let (controller_ptr, features) = controller(&req, &closing);
    let mapper = Arc::downgrade(&req.urid_mapper);
    discard_failed_window(OpenFailure::Failed, controller_ptr, features, &closing);
    drop(req);
    assert!(mapper.upgrade().is_none());
    assert_eq!(Arc::strong_count(&closing), 1);
}
