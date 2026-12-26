//! Native copy-only URI drops for the main Copperfold window.
mod wayland;
mod x11;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{
    sync::{Arc, mpsc},
    thread,
    time::Duration,
};
use winit::window::Window;

/// Upper bound for a URI list including escaping and line endings.
const LIMIT: usize = 256 * 1024;

/// Coordinates returned by Receiver::poll are in egui points.
pub enum Event {
    Enter,
    Leave,
    Drop([f64; 2], Result<Vec<u8>, &'static str>),
}

enum Backend {
    X11(x11::Receiver),
    Wayland(wayland::Receiver),
}

impl Backend {
    fn poll(&mut self) -> Result<Vec<Event>, Box<dyn std::error::Error>> {
        match self {
            Self::X11(r) => r.poll(),
            Self::Wayland(r) => Ok(r.poll()?),
        }
    }
}

/// Only wake winit on a delivery or target change. The guest queue does not
/// have a dedicated readable fd: winit reads the shared Wayland socket.
pub struct Receiver {
    events: mpsc::Receiver<Result<Vec<Event>, String>>,
    stop: mpsc::Sender<()>,
    worker: Option<thread::JoinHandle<()>>,
    logical: bool,
}

impl Receiver {
    pub fn new(window: Arc<Window>) -> Option<Self> {
        let xid = match window.window_handle().ok()?.as_raw() {
            RawWindowHandle::Xlib(h) => Some(u32::try_from(h.window).ok()?),
            RawWindowHandle::Xcb(h) => Some(h.window.get()),
            RawWindowHandle::Wayland(_) => None,
            _ => return None,
        };
        let (send, events) = mpsc::sync_channel(16);
        let (stop, shutdown) = mpsc::channel();
        let worker = thread::Builder::new()
            .name("file-drop".into())
            .spawn(move || {
                let backend = match xid {
                    Some(id) => x11::Receiver::new(id).ok().map(Backend::X11),
                    None => wayland::Receiver::new(window.clone()).map(Backend::Wayland),
                };
                let Some(mut backend) = backend else {
                    let _ = send.try_send(Err("Cannot register file drop target".into()));
                    window.request_redraw();
                    return;
                };
                let mut active = false;
                loop {
                    let result = backend.poll().map_err(|e| e.to_string());
                    let failed = result.is_err();
                    if let Ok(batch) = &result {
                        for event in batch {
                            active = matches!(event, Event::Enter);
                        }
                    }
                    if !matches!(&result,Ok(batch) if batch.is_empty()) {
                        // Never wait for a frame (including during teardown).
                        if send.try_send(result).is_err() {
                            break;
                        }
                        window.request_redraw();
                        if failed {
                            break;
                        }
                    }
                    let delay = Duration::from_millis(if active { 10 } else { 50 });
                    if !matches!(
                        shutdown.recv_timeout(delay),
                        Err(mpsc::RecvTimeoutError::Timeout)
                    ) {
                        break;
                    }
                }
            })
            .ok()?;
        Some(Self {
            events,
            stop,
            worker: Some(worker),
            logical: xid.is_none(),
        })
    }

    /// Return one delivery at a time, in order, with release position in egui points.
    pub fn poll(&self, ctx: &egui::Context) -> Result<Vec<Event>, String> {
        let mut events = match self.events.try_recv() {
            Ok(batch) => batch?,
            Err(mpsc::TryRecvError::Empty) => return Ok(Vec::new()),
            Err(mpsc::TryRecvError::Disconnected) => {
                return Err("File drop receiver stopped".into());
            }
        };
        // Multiple requests for redraw can coalesce into a single frame.
        ctx.request_repaint();
        let scale = if self.logical {
            ctx.zoom_factor()
        } else {
            ctx.pixels_per_point()
        };
        for event in &mut events {
            if let Event::Drop([x, y], _) = event {
                *x /= f64::from(scale);
                *y /= f64::from(scale);
            }
        }
        Ok(events)
    }
}

impl Drop for Receiver {
    fn drop(&mut self) {
        let _ = self.stop.send(());
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

pub fn native_file(path: std::path::PathBuf) -> Arc<dyn egui::DroppedFile + Send + Sync> {
    Arc::new(super::NativeFile::from(path))
}
