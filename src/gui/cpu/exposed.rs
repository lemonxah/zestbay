use iced::advanced::graphics::compositor;
use iced::window::raw_window_handle::RawWindowHandle;
use x11rb::connection::Connection;
use x11rb::errors::{ConnectionError, ReplyError};
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{ChangeWindowAttributesAux, ConnectionExt, EventMask};
use x11rb::rust_connection::RustConnection;

pub struct Exposed {
    connection: Option<RustConnection>,
}

impl Exposed {
    pub fn watch(window: &impl compositor::Window) -> Option<Self> {
        let id = match window.window_handle().ok()?.as_raw() {
            RawWindowHandle::Xlib(handle) => u32::try_from(handle.window).ok(),
            RawWindowHandle::Xcb(handle) => Some(handle.window.get()),
            _ => return None,
        };
        let connection = id.and_then(|id| {
            listen(id)
                .inspect_err(|error| log::warn!("Every frame is sent whole, X11 does not tell what it lost: {error}"))
                .ok()
        });
        Some(Self { connection })
    }

    pub fn lost(&mut self) -> bool {
        let Some(connection) = &self.connection else {
            return true;
        };
        match exposures(connection) {
            Ok(lost) => lost,
            Err(error) => {
                log::warn!("Every frame is sent whole, X11 stopped telling what it lost: {error}");
                self.connection = None;
                true
            }
        }
    }
}

fn listen(window: u32) -> Result<RustConnection, Box<dyn std::error::Error>> {
    let (connection, _) = x11rb::connect(None)?;
    let wanted = ChangeWindowAttributesAux::new().event_mask(EventMask::EXPOSURE);
    connection.change_window_attributes(window, &wanted)?.check()?;
    Ok(connection)
}

fn exposures(connection: &RustConnection) -> Result<bool, ReplyError> {
    connection.get_input_focus()?.reply()?;
    let events = std::iter::from_fn(|| connection.poll_for_event().transpose());
    let lost = events
        .map(|event| event.map(|event| matches!(event, Event::Expose(_))))
        .collect::<Result<Vec<_>, ConnectionError>>()?;
    Ok(lost.contains(&true))
}
