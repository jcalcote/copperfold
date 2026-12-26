//! XdndProxy on the application's own window. Use a dedicated requestor
//! so winit never has to canonicalize missing files on hover.
use super::{Event, LIMIT};
use std::time::{Duration, Instant};
use x11rb::{
    connection::Connection,
    protocol::{Event as XEvent, xproto::*},
    rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
x11rb::atom_manager! {
    Atoms: Cookies {
        XdndAware, XdndProxy, XdndEnter, XdndLeave, XdndPosition, XdndDrop,
        XdndTypeList, XdndSelection, XdndActionCopy, XdndStatus, XdndFinished,
        Uri: b"text/uri-list",
    }
}

pub struct Receiver {
    conn: RustConnection,
    atoms: Atoms,
    window: Window,
    proxy: Window,
    source: Option<Window>,
    point: Option<[f64; 2]>,
    // Reject late SelectionNotify events after a timeout and retry.
    pending: Option<(Instant, Timestamp)>,
}
impl Receiver {
    pub(super) fn new(window: Window) -> Result<Self> {
        let (conn, screen) = x11rb::connect(None)?;
        let atoms = Atoms::new(&conn)?.reply()?;
        let proxy = conn.generate_id()?;
        conn.create_window(
            0,
            proxy,
            conn.setup().roots[screen].root,
            0,
            0,
            1,
            1,
            0,
            WindowClass::INPUT_ONLY,
            0,
            &CreateWindowAux::default(),
        )?
        .check()?;
        conn.change_property32(
            PropMode::REPLACE,
            proxy,
            atoms.XdndAware,
            AtomEnum::ATOM,
            &[5],
        )?
        .check()?;
        for target in [proxy, window] {
            conn.change_property32(
                PropMode::REPLACE,
                target,
                atoms.XdndProxy,
                AtomEnum::WINDOW,
                &[proxy],
            )?
            .check()?;
        }
        Ok(Self {
            conn,
            atoms,
            window,
            proxy,
            source: None,
            point: None,
            pending: None,
        })
    }
    fn reply(&self, atom: Atom, data: [u32; 5]) -> Result<()> {
        if let Some(source) = self.source {
            self.conn.send_event(
                false,
                source,
                EventMask::NO_EVENT,
                ClientMessageEvent::new(32, source, atom, data),
            )?;
        }
        Ok(())
    }
    fn finish(
        &mut self,
        events: &mut Vec<Event>,
        data: std::result::Result<Vec<u8>, &'static str>,
    ) -> Result<()> {
        let ok = data.is_ok();
        self.reply(
            self.atoms.XdndFinished,
            [
                self.window,
                u32::from(ok),
                if ok { self.atoms.XdndActionCopy } else { 0 },
                0,
                0,
            ],
        )?;
        if let Some(point) = self.point.take() {
            events.push(Event::Drop(point, data));
        }
        self.pending = None;
        self.source = None;
        Ok(())
    }
    pub(super) fn poll(&mut self) -> Result<Vec<Event>> {
        let mut events = vec![];
        for _ in 0..128 {
            let Some(event) = self.conn.poll_for_event()? else {
                break;
            };
            let a = &self.atoms;
            match event {
                XEvent::ClientMessage(e) if e.format == 32 && e.window == self.window => {
                    let [source, flags, xy, time, action] = e.data.as_data32();
                    if e.type_ == a.XdndEnter && self.pending.is_none() {
                        self.point = None;
                        self.source = None;
                        let uri = if flags & 1 == 0 {
                            [xy, time, action].contains(&a.Uri)
                        } else {
                            self.conn
                                .get_property(
                                    false,
                                    source,
                                    a.XdndTypeList,
                                    AtomEnum::ATOM,
                                    0,
                                    256,
                                )?
                                .reply()
                                .ok()
                                .and_then(|p| p.value32().map(|mut v| v.any(|t| t == a.Uri)))
                                .unwrap_or(false)
                        };
                        if uri && flags >> 24 >= 3 {
                            self.source = Some(source);
                            events.push(Event::Enter);
                        }
                    } else if self.source == Some(source) && self.pending.is_none() {
                        if e.type_ == a.XdndLeave {
                            self.source = None;
                            self.point = None;
                            events.push(Event::Leave);
                        } else if e.type_ == a.XdndPosition {
                            let accepted = action == a.XdndActionCopy;
                            self.point = accepted
                                .then_some([f64::from((xy >> 16) as i16), f64::from(xy as i16)]);
                            self.reply(
                                a.XdndStatus,
                                [
                                    self.window,
                                    2 | u32::from(accepted),
                                    0,
                                    0,
                                    if accepted { a.XdndActionCopy } else { 0 },
                                ],
                            )?;
                        } else if e.type_ == a.XdndDrop
                            && let Some([x, y]) = self.point
                        {
                            let root = self.conn.get_geometry(self.window)?.reply()?.root;
                            let pos = self
                                .conn
                                .translate_coordinates(root, self.window, x as i16, y as i16)?
                                .reply()?;
                            self.point = Some([f64::from(pos.dst_x), f64::from(pos.dst_y)]);
                            self.pending = Some((Instant::now(), xy));
                            self.conn.convert_selection(
                                self.proxy,
                                a.XdndSelection,
                                a.Uri,
                                a.XdndSelection,
                                xy,
                            )?;
                        }
                    }
                }
                XEvent::SelectionNotify(e)
                    if self
                        .pending
                        .is_some_and(|(_, timestamp)| timestamp == e.time)
                        && e.requestor == self.proxy
                        && e.selection == a.XdndSelection
                        && e.target == a.Uri =>
                {
                    let data = if e.property == a.XdndSelection {
                        let p = self
                            .conn
                            .get_property(
                                true,
                                self.proxy,
                                e.property,
                                a.Uri,
                                0,
                                (LIMIT / 4) as u32,
                            )?
                            .reply()?;
                        if p.type_ == a.Uri && p.format == 8 && p.bytes_after == 0 {
                            Ok(p.value)
                        } else {
                            Err("Invalid or oversized file list")
                        }
                    } else {
                        Err("Cannot read file list")
                    };
                    self.finish(&mut events, data)?;
                }
                _ => {}
            }
        }
        if self
            .pending
            .is_some_and(|(t, _)| t.elapsed() > Duration::from_secs(5))
        {
            self.finish(&mut events, Err("File transfer timed out"))?;
        }
        self.conn.flush()?;
        Ok(events)
    }
}

impl Drop for Receiver {
    fn drop(&mut self) {
        let _ = self.conn.delete_property(self.window, self.atoms.XdndProxy);
        let _ = self.conn.flush();
    }
}
