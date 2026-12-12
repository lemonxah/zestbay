mod callbacks;
mod descriptor;
mod embedded;
mod external;
mod gtk;
mod lv2;
mod open;
mod pipe;
mod protocol;
mod urid;
mod window;

use protocol::{BridgeMessage, HostMessage};
use std::collections::HashMap;
use std::ffi::{CStr, CString, c_void};
use std::io::Write;
use std::os::raw::{c_char, c_int, c_uint};
use std::ptr;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use callbacks::*;
use descriptor::*;
use embedded::*;
use external::*;
use gtk::*;
use lv2::*;
use open::*;
use pipe::*;
use urid::*;
use window::*;

enum Flow {
    Continue,
    Quit,
}

fn handle_message(msg: HostMessage, windows: &mut HashMap<u64, Box<PluginUiWindow>>) -> Flow {
    match msg {
        HostMessage::Quit => return Flow::Quit,
        HostMessage::Open { .. } => {
            let result = open_ui(msg, windows);
            send_message(&result);
        }
        HostMessage::PortEvent { instance_id, port_index, value } => {
            if let Some(win) = windows.get(&instance_id) {
                port_event(win, port_index, value);
            }
        }
        HostMessage::Close { instance_id } => {
            if let Some(mut win) = windows.remove(&instance_id) {
                close_window(&mut win);
                send_message(&BridgeMessage::Closed { instance_id });
            }
        }
    }
    Flow::Continue
}

fn main() {
    let mut windows: HashMap<u64, Box<PluginUiWindow>> = HashMap::new();

    unsafe {
        let fd = libc::STDIN_FILENO;
        let flags = libc::fcntl(fd, libc::F_GETFL);
        libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK);
    }

    send_message(&BridgeMessage::Ready);

    let mut inbuf: Vec<u8> = Vec::new();
    loop {
        let stdin_open = read_stdin(&mut inbuf);

        let mut quit = false;
        while let Some(line) = take_line(&mut inbuf) {
            if line.is_empty() {
                continue;
            }
            match serde_json::from_slice::<HostMessage>(&line) {
                Ok(msg) => {
                    if let Flow::Quit = handle_message(msg, &mut windows) {
                        quit = true;
                        break;
                    }
                }
                Err(e) => eprintln!("zestbay-ui-bridge: invalid message: {}", e),
            }
        }

        if quit || !stdin_open {
            break;
        }

        let mut closed_ids = Vec::new();
        for (id, win) in windows.iter_mut() {
            idle_window(win);
            if win.closed {
                closed_ids.push(*id);
            }
        }

        for id in closed_ids {
            if let Some(mut win) = windows.remove(&id) {
                close_window(&mut win);
                send_message(&BridgeMessage::Closed { instance_id: id });
            }
        }

        if let Some(gtk) = zestbay_ui_toolkit::loaded_gtk3() {
            gtk.pump();
        }

        std::thread::sleep(std::time::Duration::from_millis(16));
    }

    for (_, mut win) in windows.drain() {
        close_window(&mut win);
    }
}
