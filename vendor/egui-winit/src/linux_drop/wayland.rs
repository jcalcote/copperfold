//! Copy-only text/uri-list receiver for one native Wayland viewport.
//! Winit owns display reads. The UI only dispatches pending messages from
//! our private queue, and never blocks on data from another client.
use raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle};
use std::{
    fs::File,
    io::Read as _,
    os::fd::AsFd as _,
    sync::Arc,
    time::{Duration, Instant},
};
use wayland_client::{
    Connection, Dispatch, EventQueue, Proxy, QueueHandle,
    protocol::{
        wl_data_device::{self, WlDataDevice},
        wl_data_device_manager::{DndAction, WlDataDeviceManager},
        wl_data_offer::{self, WlDataOffer},
        wl_registry::{self, WlRegistry},
        wl_seat::WlSeat,
    },
};
use winit::window::Window;

const MIME: &str = "text/uri-list";

use super::{Event, LIMIT};

pub struct Receiver {
    state: State,
    queue: EventQueue<State>,
    // Keep the window (and thus its display) alive until after both fields.
    _window: Arc<Window>,
}
struct Transfer {
    offer: WlDataOffer,
    file: File,
    point: [f64; 2],
    bytes: Vec<u8>,
    start: Instant,
}
#[derive(Default)]
struct State {
    surface: usize,
    manager: Option<WlDataDeviceManager>,
    seat: Option<WlSeat>,
    device: Option<WlDataDevice>,
    uri: Option<WlDataOffer>,
    active: Option<WlDataOffer>,
    copy: bool,
    point: [f64; 2],
    transfer: Option<Transfer>,
    events: Vec<Event>,
}

impl Receiver {
    #[expect(unsafe_code)]
    pub fn new(window: Arc<Window>) -> Option<Self> {
        let RawDisplayHandle::Wayland(display) = window.display_handle().ok()?.as_raw() else {
            return None;
        };
        let RawWindowHandle::Wayland(handle) = window.window_handle().ok()?.as_raw() else {
            return None;
        };
        // SAFETY: the winit display is valid for the life of the retained
        // window. The enclosing eframe event loop outlives this receiver.
        // All backend references stay inside this receiver and are dropped
        // before _window. No proxies, connections or queues escape poll().
        let backend = unsafe {
            wayland_backend::sys::client::Backend::from_foreign_display(
                display.display.as_ptr().cast(),
            )
        };
        let conn = Connection::from_backend(backend);
        let queue = conn.new_event_queue();
        conn.display().get_registry(&queue.handle(), ());
        Some(Self {
            state: State {
                surface: handle.surface.as_ptr() as usize,
                ..State::default()
            },
            queue,
            _window: window,
        })
    }

    pub fn poll(&mut self) -> Result<Vec<Event>, wayland_client::DispatchError> {
        let s = &mut self.state;
        self.queue.dispatch_pending(s)?;
        self.queue.flush()?;
        if let Some(mut t) = s.transfer.take() {
            let read = (&mut t.file)
                .take((LIMIT + 1 - t.bytes.len()) as u64)
                .read_to_end(&mut t.bytes);
            let result = if t.bytes.len() > LIMIT {
                Err("File list too large")
            } else if t.start.elapsed() > Duration::from_secs(5) {
                Err("File transfer timed out")
            } else if read.is_ok() {
                t.offer.finish();
                Ok(t.bytes)
            } else if read.is_err_and(|e| e.kind() == std::io::ErrorKind::WouldBlock) {
                s.transfer = Some(t);
                return Ok(std::mem::take(&mut s.events));
            } else {
                Err("Cannot read file list")
            };
            t.offer.destroy();
            s.events.push(Event::Drop(t.point, result));
        }
        Ok(std::mem::take(&mut s.events))
    }
}

impl Drop for Receiver {
    fn drop(&mut self) {
        let s = &mut self.state;
        if let Some(t) = s.transfer.take() {
            t.offer.destroy();
        }
        if let Some(o) = s.active.take() {
            o.destroy();
        }
        if let Some(d) = s.device.take() {
            d.release();
        }
        if let Some(seat) = s.seat.take() {
            seat.release();
        }
    }
}

impl Dispatch<WlRegistry, ()> for State {
    fn event(
        s: &mut Self,
        reg: &WlRegistry,
        event: wl_registry::Event,
        (): &(),
        _: &Connection,
        q: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = event
        {
            match interface.as_str() {
                "wl_seat" if version >= 5 && s.seat.is_none() => {
                    s.seat = Some(reg.bind(name, 5, q, ()))
                }
                "wl_data_device_manager" if version >= 3 && s.manager.is_none() => {
                    s.manager = Some(reg.bind(name, 3, q, ()))
                }
                _ => return,
            }
            if let (Some(m), Some(seat)) = (&s.manager, &s.seat) {
                s.device = Some(m.get_data_device(seat, q, ()));
            }
        }
    }
}
wayland_client::delegate_noop!(State: ignore WlSeat);
wayland_client::delegate_noop!(State: ignore WlDataDeviceManager);

impl Dispatch<WlDataOffer, ()> for State {
    fn event(
        s: &mut Self,
        o: &WlDataOffer,
        event: wl_data_offer::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_data_offer::Event::Offer { mime_type } if mime_type == MIME => {
                s.uri = Some(o.clone())
            }
            wl_data_offer::Event::Action { dnd_action } if s.active.as_ref() == Some(o) => {
                s.copy = dnd_action == wayland_client::WEnum::Value(DndAction::Copy);
            }
            _ => {}
        }
    }
}
impl Dispatch<WlDataDevice, ()> for State {
    wayland_client::event_created_child!(State,WlDataDevice,[
        wl_data_device::EVT_DATA_OFFER_OPCODE => (WlDataOffer,())
    ]);
    fn event(
        s: &mut Self,
        _: &WlDataDevice,
        event: wl_data_device::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            // Leave clipboard offers to the regular clipboard integration.
            wl_data_device::Event::Selection { id: Some(o) } => o.destroy(),
            wl_data_device::Event::Enter {
                serial,
                surface,
                x,
                y,
                id: Some(o),
            } => {
                if surface.id().as_ptr() as usize == s.surface
                    && s.uri.as_ref() == Some(&o)
                    && s.transfer.is_none()
                {
                    o.set_actions(DndAction::Copy, DndAction::Copy);
                    o.accept(serial, Some(MIME.into()));
                    s.copy = false;
                    s.active = Some(o);
                    s.point = [x, y];
                    s.events.push(Event::Enter);
                } else {
                    o.destroy();
                }
            }
            wl_data_device::Event::Motion { x, y, .. } => s.point = [x, y],
            wl_data_device::Event::Leave => {
                if let Some(o) = s.active.take() {
                    o.destroy();
                    s.events.push(Event::Leave);
                }
            }
            wl_data_device::Event::Drop => {
                let Some(o) = s.active.take() else { return };
                if s.copy
                    && let Ok(file) = receive(&o)
                {
                    s.transfer = Some(Transfer {
                        offer: o,
                        file,
                        point: s.point,
                        bytes: Vec::new(),
                        start: Instant::now(),
                    });
                } else {
                    o.destroy();
                    s.events.push(Event::Drop(
                        s.point,
                        Err("Cannot copy files from this source"),
                    ));
                }
            }
            _ => {}
        }
    }
}

fn receive(offer: &WlDataOffer) -> rustix::io::Result<File> {
    use rustix::{
        fs::{OFlags, fcntl_setfl},
        pipe::{PipeFlags, pipe_with},
    };
    let (input, output) = pipe_with(PipeFlags::CLOEXEC)?;
    fcntl_setfl(&input, OFlags::NONBLOCK)?;
    offer.receive(MIME.into(), output.as_fd());
    Ok(input.into())
}
