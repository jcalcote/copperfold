//! One document per editor. The partial state supplies only that document to
//! existing engine operations. No project session, peer files or inferred rules.
use super::*;
use cfb::NativeDocument;
use sha2::{Digest, Sha256};
use std::{fs, io::Write, sync::Arc};

fn no_links(path: &Path) -> Result<()> {
    for p in path.ancestors().filter(|p| !p.as_os_str().is_empty()) {
        ensure!(
            !p.is_symlink(),
            "Symbolic link · use Save As to an independent path"
        );
    }
    Ok(())
}

fn independent(path: &Path, existing: bool) -> Result<()> {
    no_links(path)?;
    if existing {
        let m = path.symlink_metadata()?;
        ensure!(
            m.is_file() && !m.permissions().readonly(),
            "Read-only file · use Save As"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            ensure!(
                m.nlink() == 1,
                "Hard links · use Save As to an independent path"
            );
        }
        #[cfg(windows)]
        {
            let file = winsafe::File::open(
                path.to_str().context("Invalid path")?,
                winsafe::FileAccess::ExistingReadOnly,
            )?;
            ensure!(
                file.hfile().GetFileInformationByHandle()?.nNumberOfLinks == 1,
                "Hard links · use Save As"
            );
        }
        fs::OpenOptions::new()
            .write(true)
            .open(path)
            .context("Read-only file · use Save As")?;
    }
    let parent = path.parent().context("Missing folder")?;
    ensure!(
        !parent.metadata()?.permissions().readonly(),
        "Read-only folder · use Save As"
    );
    for folder in parent.ancestors() {
        for entry in fs::read_dir(folder)
            .with_context(|| format!("Cannot check ownership in {}", folder.display()))?
        {
            let p = entry?.path();
            if !p
                .extension()
                .is_some_and(|x| eda_format::native::PROJECT.matches(x))
            {
                continue;
            }
            // An unrelated dropped FIFO can itself have a manifest suffix.
            // Fail closed for editing without opening it during ownership checks.
            ensure!(p.is_file(), "Cannot verify owner {}", p.display());
            let owner = fs::read_to_string(&p)
                .map_err(anyhow::Error::from)
                .and_then(|text| Ok(eda_format::manifest::parse_project(&text)?))
                .with_context(|| format!("Cannot verify owner {}", p.display()))?;
            for d in owner.documents {
                let member = folder.join(&d.path);
                ensure!(
                    !special_file(&member),
                    "Cannot verify member {}",
                    member.display()
                );
                ensure!(
                    normalized(&member) != path
                        && !same_file::is_same_file(path, &member).unwrap_or(false),
                    "Project member · open {} or use Save As",
                    p.display()
                );
            }
        }
    }
    Ok(())
}

#[derive(Default)]
struct HistoryWorker {
    pending: std::collections::VecDeque<eda_format::recovery::Ticket>,
    running: Option<std::thread::JoinHandle<Vec<String>>>,
}
thread_local! {
    static HISTORY:std::cell::RefCell<HistoryWorker>=std::cell::RefCell::new(HistoryWorker::default());
}
impl Files {
    // Free files share one window thread. Queue after durable replacement,
    // and drain remaining requests when that window closes.
    pub(in crate::desktop::ui) fn service_history(wait: bool) -> (bool, Vec<String>) {
        HISTORY.with_borrow_mut(|worker| {
            let mut messages = vec![];
            loop {
                if let Some(job) = &worker.running {
                    if !wait && !job.is_finished() {
                        return (true, messages);
                    }
                    match worker.running.take().unwrap().join() {
                        Ok(warnings) => messages.extend(warnings),
                        Err(_) => messages.push(
                            "Local History interrupted. Native files retained for retry.".into(),
                        ),
                    }
                }
                let Some(ticket) = worker.pending.pop_front() else {
                    return (false, messages);
                };
                match std::thread::Builder::new().spawn(move || {
                    ticket.finish_background();
                    eda_format::recovery::warnings()
                }) {
                    Ok(job) => worker.running = Some(job),
                    Err(e) => messages.push(format!(
                        "Local History worker unavailable: {e}. Native files retained for retry."
                    )),
                }
            }
        })
    }
}

fn archive(path: &Path, id: Id, bytes: &[u8]) -> Result<PathBuf> {
    let key = format!("{:x}", Sha256::digest(path.as_os_str().as_encoded_bytes()));
    let dir = path
        .parent()
        .unwrap()
        .join(".eda/free-history")
        .join(key)
        .join(id.to_string());
    no_links(&dir)?;
    fs::create_dir_all(&dir)?;
    let time = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_nanos();
    let backup = dir.join(format!("{time}-{}.bak", Id::new_v4()));
    let mut temp = tempfile::NamedTempFile::new_in(&dir)?;
    temp.write_all(bytes)?;
    temp.as_file().sync_all()?;
    temp.persist_noclobber(&backup)?;
    #[cfg(unix)]
    for d in dir.ancestors().take(5) {
        fs::File::open(d)?.sync_all()?;
    }
    ensure!(fs::read(&backup)? == bytes, "Invalid native backup");
    Ok(backup)
}

#[derive(Clone, Copy)]
pub(super) struct Pickup {
    id: Id,
    segment: usize,
    origin: Point,
    press: egui::Pos2,
}

// A library canvas can branch from a point with redo entries. Keep references
// to that whole branch so cancelling cannot expose any discarded changes.
pub(super) struct Checkpoint {
    history: Vec<Arc<ProjectState>>,
    cursor: usize,
}
pub(super) struct Draft {
    pub(super) pcb: bool,
    pub(super) library: Option<bool>,
    pub(super) unsaved: bool,
    pub(super) sources: HashMap<Id, place::Definition>,
    pub(super) placing: Option<place::Placement>,
    bytes: Vec<u8>,
    history: Vec<Arc<ProjectState>>,
    cursor: usize,
    saved: Arc<ProjectState>,
    writer: bool,
    restricted: Option<String>,
    pub(super) reason: Option<String>,
    uncertain: bool,
    pub(super) pickup: Option<Pickup>,
    pub(super) message: String,
}

impl Draft {
    pub(super) fn open(
        path: &Path,
        lease: &Lease,
        bytes: Vec<u8>,
        state: ProjectState,
        pcb: bool,
    ) -> Self {
        let restricted = no_links(path)
            .and_then(|_| independent(&lease.path, true))
            .err()
            .map(|e| format!("{e:#}"));
        let reason = Self::supported(&state, pcb).err().map(|e| e.to_string());
        let saved = Arc::new(state);
        Self {
            pcb,
            library: None,
            unsaved: false,
            sources: HashMap::new(),
            placing: None,
            bytes,
            history: vec![saved.clone()],
            cursor: 0,
            saved,
            writer: false,
            restricted,
            reason,
            uncertain: false,
            pickup: None,
            message: String::new(),
        }
    }
    pub(super) fn unnamed(name: String, state: ProjectState) -> Result<Snapshot> {
        let mut doc = codec::encode_schematic(&state.schematic)?;
        doc.revision = 1;
        let tmp = tempfile::NamedTempFile::new()?;
        cfb::write(tmp.path(), &doc)?;
        let lease = Lease::unnamed(name);
        let page = &state.schematic.sheets[0];
        let pages = vec![(page.name.clone(), Design::sheet(&state.schematic, page)?)];
        let mut d = Self::open(&lease.path, &lease, fs::read(tmp.path())?, state, false);
        d.unsaved = true;
        d.restricted = None;
        Ok(Snapshot {
            settings_digest: None,
            key: Id::new_v4(),
            lease,
            kind: 0,
            data: Content::Design(pages, 0),
            draft: Some(d),
        })
    }
    pub(super) fn library(&mut self, pcb: bool, doc: &NativeDocument) {
        self.library = Some(pcb);
        self.reason = parts::supported(self.current(), pcb, doc)
            .err()
            .map(|e| format!("{e:#}"));
    }
    pub(super) fn restore(&mut self, doc: &NativeDocument) {
        match place::decode(self.current(), doc) {
            Ok((state, sources)) => {
                self.sources = sources;
                self.reason = Self::supported(&state, false).err().map(|e| e.to_string());
                self.saved = Arc::new(state);
                self.history[0] = self.saved.clone();
            }
            Err(e) => self.reason = Some(format!("{e:#}")),
        }
    }
    pub(super) fn supported(state: &ProjectState, pcb: bool) -> Result<()> {
        if pcb {
            let b = &state.pcb;
            ensure!(
                b.components.is_empty()
                    && b.pads.is_empty()
                    && b.nets.iter().all(|n| n.member_pad_ids.is_empty()),
                "Missing footprint or pad dependencies"
            );
            ensure!(
                b.board.pours.polygons.is_empty() && b.board.primitives.is_empty(),
                "Unsupported polygon or primitive obstacles"
            );
            ensure!(
                b.tracks.iter().all(|t| t.width > 0
                    && t.vertices.len() >= 2
                    && b.nets.iter().any(|n| n.id == t.net_id))
                    && b.vias
                        .iter()
                        .all(|v| b.nets.iter().any(|n| n.id == v.net_id)),
                "Invalid track geometry or missing net"
            );
        } else {
            let s = &state.schematic;
            ensure!(
                s.components.iter().all(|c| state
                    .symbols
                    .symbols
                    .iter()
                    .any(|sym| sym.id == c.symbol_id))
                    && s.bindings.is_empty(),
                "Missing symbol definitions"
            );
            ensure!(
                s.sheets
                    .iter()
                    .all(|p| p.symbols.is_empty() && p.file.is_none()),
                "Hierarchy needs its owning project"
            );
            ensure!(
                s.wires
                    .iter()
                    .all(|w| w.vertices.len() >= 2 && s.sheets.iter().any(|p| p.id == w.sheet_id)),
                "Invalid wire geometry or missing sheet"
            );
        }
        Ok(())
    }
    pub(super) fn generation(&self) -> u64 {
        Arc::as_ptr(&self.history[self.cursor]) as usize as u64
    }
    pub(super) fn current(&self) -> &ProjectState {
        &self.history[self.cursor]
    }
    pub(super) fn dirty(&self) -> bool {
        self.unsaved || self.uncertain || *self.saved != *self.current()
    }
    pub(super) fn source_digest(&self) -> [u8; 32] {
        Sha256::digest(&self.bytes).into()
    }
    pub(super) fn released(&mut self, lease: &Lease) {
        self.restricted = independent(&lease.path, true)
            .err()
            .map(|e| format!("{e:#}"));
    }
    pub(super) fn check_source(&self, lease: &Lease) -> Result<()> {
        ensure!(
            normalized(&lease.path) == lease.path
                && Handle::from_path(&lease.path).ok().as_ref() == lease.identity.as_deref()
                && fs::read(&lease.path)? == self.bytes,
            "File changed externally · review disk or use Save As"
        );
        Ok(())
    }
    pub(super) fn authorize(&mut self, lease: &mut Lease) -> Result<()> {
        if self.unsaved {
            return Ok(());
        }
        if let Some(reason) = self.reason.as_ref().or(self.restricted.as_ref()) {
            anyhow::bail!("{reason} · open the owning project or use Save As")
        }
        independent(&lease.path, true)?;
        if !self.writer {
            lease.promote()?;
            self.writer = true;
        }
        self.check_source(lease)
    }
    fn encoded(&self) -> Result<NativeDocument> {
        // Patch only fields changed by the operation. The original record
        // order, opaque fields (including nested settings) and optional tags
        // remain byte-for-byte intact even on older native documents.
        let mut doc = cfb::read_bytes(&self.bytes)?;
        if let Some(pcb) = self.library {
            let mut next = parts::encoded(self.current(), &self.saved, pcb)?;
            next.revision = doc
                .revision
                .checked_add(1)
                .context("Native revision exhausted")?;
            return Ok(next);
        }
        let encode = |state: &ProjectState| {
            if self.pcb {
                codec::encode_pcb(&state.pcb)
            } else {
                codec::encode_schematic(&state.schematic)
            }
        };
        let before = encode(&self.saved)?;
        let after = encode(self.current())?;
        for (name, rows) in &before.streams {
            let original = doc.streams.get_mut(name).context("Missing native stream")?;
            let next = &after.streams[name];
            let component = |r: &cfb::Record| !self.pcb && r.tag == 2;
            if !self.pcb {
                let keep: HashSet<_> = next.iter().filter(|r| component(r)).map(|r| r.id).collect();
                original.retain(|r| !component(r) || keep.contains(&r.id));
                let known: HashSet<_> =
                    rows.iter().filter(|r| component(r)).map(|r| r.id).collect();
                original.extend(
                    next.iter()
                        .filter(|r| component(r) && !known.contains(&r.id))
                        .cloned(),
                );
            }
            let mut indexes = HashMap::new();
            for (i, r) in original.iter().enumerate() {
                ensure!(
                    indexes.insert((r.tag, r.id), i).is_none(),
                    "Duplicate record identity"
                );
            }
            for (old, new) in rows
                .iter()
                .filter(|r| !component(r))
                .zip(next.iter().filter(|r| !component(r)))
            {
                if old == new {
                    continue;
                }
                ensure!(
                    old.tag == new.tag && old.id == new.id && old.fields.len() == new.fields.len(),
                    "Edit would change record identity"
                );
                let i = *indexes
                    .get(&(old.tag, old.id))
                    .context("Missing native record")?;
                for (a, b) in old.fields.iter().zip(&new.fields) {
                    if a == b {
                        continue;
                    }
                    let mut fields = original[i].fields.iter_mut().filter(|f| f.id == a.id);
                    let f = fields.next().context("Missing field context")?;
                    ensure!(
                        fields.next().is_none() && a.id == b.id && *f == *a,
                        "Cannot safely preserve extended record"
                    );
                    *f = b.clone();
                }
            }
        }
        doc.revision = doc
            .revision
            .checked_add(1)
            .context("Native revision exhausted")?;
        if self.pcb {
            let mut expected = self.current().pcb.clone();
            expected.revision = doc.revision;
            ensure!(
                codec::decode_pcb(&doc)? == expected,
                "PCB cannot round-trip"
            );
        } else {
            self.embed(&mut doc)?;
            let mut expected = self.current().schematic.clone();
            expected.revision = doc.revision;
            ensure!(
                codec::decode_schematic(&doc)? == expected,
                "Schematic cannot round-trip"
            );
        }
        Ok(doc)
    }

    // A successful rename is a publication even if the directory sync fails.
    // Keep that baseline so retry never blindly overwrites a later disk edit.
    pub(super) fn publish(
        &mut self,
        lease: &mut Lease,
        dest: Option<&Path>,
        copy: bool,
    ) -> Result<()> {
        ensure!(!self.unsaved || dest.is_some(), "Choose a destination");
        self.publish_with_sync(lease, dest, copy, |parent| {
            #[cfg(unix)]
            fs::File::open(parent)?.sync_all()?;
            #[cfg(not(unix))]
            let _ = parent;
            Ok(())
        })
    }
    fn publish_with_sync(
        &mut self,
        lease: &mut Lease,
        dest: Option<&Path>,
        copy: bool,
        sync: impl FnOnce(&Path) -> std::io::Result<()>,
    ) -> Result<()> {
        let mut target = None;
        if let Some(p) = dest {
            no_links(p)?;
            if !self.unsaved && p == lease.path {
                ensure!(!copy, "Copy requires a separate path");
            } else {
                ensure!(
                    !p.try_exists()? && !p.is_symlink(),
                    "Destination exists · choose an unused name"
                );
                eda_engine::commands::attachments::fresh_destination(p)?;
                let l = Lease::acquire(p, true)?;
                ensure!(
                    l.identity.is_none(),
                    "Destination changed · choose an unused name"
                );
                independent(&l.path, false)?;
                target = Some(l);
            }
        }
        let current_source = !self.unsaved && target.is_some() && self.check_source(lease).is_ok();
        if target.is_none() {
            if !self.dirty() {
                return self.check_source(lease);
            }
            self.authorize(lease)?;
        }
        let out = target.as_ref().unwrap_or(lease);
        let path = out.path.clone();
        let parent = path.parent().unwrap();
        let changed = *self.saved != *self.current();
        let mut temp = tempfile::NamedTempFile::new_in(parent)?;
        if changed {
            let doc = self.encoded()?;
            cfb::write(temp.path(), &doc)?;
            ensure!(
                cfb::read(temp.path())? == doc,
                "Cannot verify staged native data"
            );
        } else {
            temp.write_all(&self.bytes)?;
        }
        temp.as_file().sync_all()?;
        let bytes = fs::read(temp.path())?;
        let next = out.saved(temp.path())?;
        let mut native = None;
        if target.is_some() {
            if current_source {
                self.check_source(lease)?;
            }
            independent(&path, false)?;
            ensure!(normalized(dest.unwrap()) == path, "Destination changed");
            temp.persist_noclobber(&path)?;
        } else {
            let doc = cfb::read_bytes(&self.bytes)?;
            native = Some((archive(&path, doc.id, &self.bytes)?, doc));
            self.authorize(lease)?;
            replace_saved(temp, &path)?;
        }
        let published = Handle::from_path(&path).ok().as_ref() == next.identity.as_deref()
            && fs::read(&path).is_ok_and(|disk| disk == bytes);
        ensure!(
            published,
            "Published file changed externally · verify destination before retry"
        );
        // A failed Save As must keep the old writer and its undo history.
        if let Err(e) = sync(parent) {
            if target.is_some() {
                return Err(e).with_context(||format!("{} published but durability uncertain · inspect it before retrying under another name",path.display()));
            }
            *lease = next;
            self.saved = self.history[self.cursor].clone();
            self.bytes = bytes;
            self.uncertain = true;
            return Err(e).with_context(|| {
                format!(
                    "{} replaced but durability uncertain · verify or retry",
                    path.display()
                )
            });
        }
        if let Some((backup, doc)) = native {
            let ticket = eda_format::recovery::Ticket::queue(
                eda_format::recovery::Source {
                    project: None,
                    path: path.clone(),
                    id: doc.id,
                    revision: doc.revision,
                },
                backup,
                &self.bytes,
            );
            HISTORY.with_borrow_mut(|worker| worker.pending.push_back(ticket));
        }
        if !copy {
            self.unsaved = false;
            *lease = next;
            self.writer = true;
            self.restricted = None;
            self.saved = self.history[self.cursor].clone();
            self.bytes = bytes;
            self.uncertain = false;
        }
        Ok(())
    }
}

impl Draft {
    pub(super) fn grid(&self, index: usize) -> i64 {
        if self.pcb {
            100_000
        } else {
            self.current().schematic.sheets[index]
                .snap_grid_native
                .clamp(1, 400_000_000)
        }
    }
    pub(super) fn header(&self, ui: &mut egui::Ui) {
        if let Some(reason) = self.reason.as_ref().or(self.restricted.as_ref()) {
            ui.label(format!(
                "Inspection only · {reason} · open project or Save As"
            ));
        } else if self.library.is_some() {
            ui.label("Local library");
        } else if self.pcb {
            ui.label("Slide track · hold Ctrl after pickup for no grid");
        } else {
            ui.label("Select wire then drag a segment");
        }
    }
    fn trial(&self, pick: Pickup, target: Point) -> Result<ProjectState> {
        let mut state = self.current().clone();
        if self.pcb {
            let offset = Point::new(target.x - pick.origin.x, target.y - pick.origin.y);
            let changed = eda_engine::route_nodes::slide_tracks(
                &mut state,
                pick.id,
                pick.segment,
                offset,
                false,
            )?;
            eda_engine::route_nodes::validate(self.current(), &state, &changed)?;
            for t in &self.current().pcb.tracks {
                ensure!(!t.locked || state.pcb.tracks.contains(t), "Locked track");
            }
        } else {
            eda_engine::commands::move_schematic_wire_segment(
                &mut state,
                pick.id,
                pick.segment,
                target,
            )?;
        }
        ensure!(state != *self.current(), "No change");
        Ok(state)
    }
    pub(super) fn travel(&mut self, redo: bool, lease: &mut Lease) -> Result<()> {
        self.pickup = None;
        let next = if redo {
            self.cursor + 1
        } else {
            self.cursor.wrapping_sub(1)
        };
        ensure!(next < self.history.len(), "No further history");
        self.authorize(lease)?;
        self.cursor = next;
        Ok(())
    }
    pub(super) fn checkpoint(&self) -> Checkpoint {
        Checkpoint {
            history: self.history.clone(),
            cursor: self.cursor,
        }
    }
    pub(super) fn rollback(&mut self, checkpoint: Checkpoint) {
        self.history = checkpoint.history;
        self.cursor = checkpoint.cursor;
    }
    pub(super) fn edit_entry(
        &mut self,
        s: ProjectState,
        lease: &mut Lease,
        merge: bool,
    ) -> Result<()> {
        if !merge || self.cursor == 0 || self.saved == self.history[self.cursor] {
            return self.commit(s, lease);
        }
        self.authorize(lease)?;
        self.history[self.cursor] = Arc::new(s);
        Ok(())
    }
    pub(super) fn commit(&mut self, state: ProjectState, lease: &mut Lease) -> Result<()> {
        self.authorize(lease)?;
        self.cursor += 1;
        self.history.truncate(self.cursor);
        self.history.push(Arc::new(state));
        Ok(())
    }
    pub(super) fn refresh(&self, d: &mut Design, index: usize) -> Result<()> {
        let state = self.current();
        let mut next = if self.pcb {
            Design::board(&state.pcb)?
        } else {
            Design::sheet(&state.schematic, &state.schematic.sheets[index])?
        };
        if !self.pcb {
            self.details(&mut next, index)?;
        }
        next.camera = d.camera;
        next.selected = d.selected.and_then(|i| {
            let shape = d.objects.get(i)?;
            if let Some(id) = shape.route {
                next.objects.iter().position(|s| s.route == Some(id))
            } else {
                (i < next.objects.len()).then_some(i)
            }
        });
        *d = next;
        Ok(())
    }
    pub(super) fn pick(&mut self, d: &Design, v: &View, pos: egui::Pos2, ctrl: bool) -> bool {
        let mut best = 9.;
        let mut found = None;
        for (i, o) in d.objects.iter().enumerate() {
            let Some(id) = o.route else { continue };
            for (segment, pair) in o.path.windows(2).enumerate() {
                let a = v.screen(pair[0]);
                let b = v.screen(pair[1]);
                let delta = b - a;
                let t = ((pos - a).dot(delta) / delta.length_sq().max(0.00001)).clamp(0., 1.);
                let dist = pos.distance(a + delta * t);
                if dist <= best {
                    best = dist;
                    found = Some((i, id, segment, pos.distance(a).min(pos.distance(b)) <= 5.));
                }
            }
        }
        let Some((i, id, segment, end)) = found else {
            return false;
        };
        self.message = if self.pcb && ctrl {
            "Ctrl pickup move unavailable · drag without Ctrl".into()
        } else if !self.pcb && d.selected != Some(i) {
            "Click to select before dragging a wire segment".into()
        } else if end {
            "Vertex editing unavailable · drag inside a segment".into()
        } else if let Some(reason) = self.reason.as_ref().or(self.restricted.as_ref()) {
            format!("{reason} · use Save As")
        } else if self.pcb
            && self
                .current()
                .pcb
                .tracks
                .iter()
                .any(|t| t.id == id && t.locked)
        {
            "Locked track · unlock in project".into()
        } else {
            self.pickup = Some(Pickup {
                id,
                segment,
                origin: d.objects[i].path[segment],
                press: pos,
            });
            "Drag segment · Esc cancels".into()
        };
        true
    }

    pub(super) fn preview(
        &mut self,
        ui: &egui::Ui,
        v: &View,
        p: &egui::Painter,
        lease: &mut Lease,
        index: usize,
    ) -> bool {
        let Some(pick) = self.pickup else {
            return false;
        };
        let (pos, down, released, ctrl, abort) = ui.input(|i| {
            (
                i.pointer.interact_pos(),
                i.pointer.primary_down(),
                i.pointer.primary_released(),
                i.modifiers.ctrl,
                i.key_pressed(Key::Escape)
                    || i.key_pressed(Key::Tab)
                    || i.modifiers.shift && i.key_pressed(Key::R)
                    || i.pointer.secondary_pressed()
                    || !i.focused,
            )
        });
        self.pickup = None;
        if abort
            || !ui.is_enabled()
            || ui.memory(|m| m.top_modal_layer().is_some())
            || !down && !released
        {
            self.message =
                "Slide cancelled · Tab properties and Shift+R routing modes unavailable".into();
            return false;
        }
        let Some(pos) = pos else { return false };
        if down {
            self.pickup = Some(pick);
        }
        if pos.distance(pick.press) < 2. {
            return false;
        }
        let step = if self.pcb && ctrl {
            1
        } else {
            self.grid(index)
        };
        let target = v.native_at_step(pos, step);
        p.circle_stroke(v.screen(target), 5., (1., Color32::YELLOW));
        let mut applied = false;
        let result = (|| -> Result<()> {
            let state = self.trial(pick, target)?;
            if !self.writer {
                self.authorize(lease)?;
            }
            let draw = |points: &[Point]| {
                for edge in points.windows(2) {
                    p.line_segment(
                        [v.screen(edge[0]), v.screen(edge[1])],
                        (3., Color32::YELLOW),
                    );
                }
            };
            if self.pcb {
                for (t, old) in state.pcb.tracks.iter().zip(&self.current().pcb.tracks) {
                    if t != old {
                        draw(&t.vertices);
                    }
                }
            } else {
                for (w, old) in state
                    .schematic
                    .wires
                    .iter()
                    .zip(&self.current().schematic.wires)
                {
                    if w != old {
                        draw(&w.vertices);
                    }
                }
            }
            if released {
                self.commit(state, lease)?;
                applied = true;
            }
            Ok(())
        })();
        let detail = match result {
            Err(e) => format!("{e:#}"),
            Ok(()) if applied => "Committed".into(),
            Ok(()) => "Release to apply".into(),
        };
        self.message = format!(
            "({:.2}, {:.2}) mil · {detail}",
            target.x as f64 / 1e4,
            target.y as f64 / 1e4
        );
        ui.ctx().request_repaint();
        applied
    }
}

#[derive(Copy, Clone, PartialEq)]
pub(in crate::desktop::ui) enum Action {
    Save,
    As,
    Copy,
    Undo,
    Redo,
}
use Action::*;

impl Snapshot {
    pub(super) fn dirty(&self) -> bool {
        self.draft.as_ref().is_some_and(Draft::dirty)
    }
    fn publish_settings(&mut self, path: &Path, copy: bool) -> Result<()> {
        let check = || -> Result<Vec<u8>> {
            let bytes = fs::read(&self.lease.path)?;
            ensure!(
                Some(Sha256::digest(&bytes).into()) == self.settings_digest
                    && Handle::from_path(&self.lease.path).ok().as_ref()
                        == self.lease.identity.as_deref(),
                "Source changed. Reopen before saving."
            );
            Ok(bytes)
        };
        let bytes = check()?;
        if !copy && path == self.lease.path {
            return Ok(());
        }
        ensure!(
            path.extension()
                .is_some_and(|e| TYPES[self.kind].0.matches(e)),
            "Keep the native extension"
        );
        eda_engine::commands::attachments::fresh_destination(path)?;
        let target = Lease::acquire(path, true)?;
        ensure!(target.identity.is_none(), "Choose a fresh filename");
        let parent = path.parent().unwrap();
        let mut stage = tempfile::NamedTempFile::new_in(parent)?;
        stage.write_all(&bytes)?;
        stage.as_file().sync_all()?;
        let next = target.saved(stage.path())?;
        check()?;
        stage.persist_noclobber(path)?;
        #[cfg(unix)]
        fs::File::open(parent)?.sync_all().with_context(|| {
            format!(
                "Published {}. Verify durability before retrying.",
                path.display()
            )
        })?;
        ensure!(
            next.identity.as_deref() == Some(&Handle::from_path(path)?) && fs::read(path)? == bytes,
            "Destination changed · verify {}",
            path.display()
        );
        if !copy {
            self.lease = next;
        }
        Ok(())
    }
    fn execute(&mut self, action: Action) -> Result<bool> {
        if self.draft.is_none() && matches!(action, As | Copy) {
            let Some(path) = choose(self.kind, self.lease.path.parent().unwrap(), action == Copy)?
            else {
                return Ok(false);
            };
            self.publish_settings(&path, action == Copy)?;
            return Ok(true);
        }
        let Some(draft) = &mut self.draft else {
            anyhow::bail!("Inspection only · open the project")
        };
        draft.pickup = None;
        if matches!(action, Undo | Redo) {
            draft.placing = None;
            draft.travel(action == Redo, &mut self.lease)?;
            if let Content::Design(pages, _) = &mut self.data {
                for (i, (_, page)) in pages.iter_mut().enumerate() {
                    draft.refresh(page, i)?;
                }
            }
            draft.message = if action == Undo { "Undo" } else { "Redo" }.into();
            return Ok(true);
        }
        let dest = if action == Save && !draft.unsaved {
            None
        } else {
            let parent = if draft.unsaved {
                startup::default_parent()
            } else {
                self.lease.path.parent().unwrap().into()
            };
            let Some(p) = choose(self.kind, &parent, action == Copy)? else {
                return Ok(false);
            };
            Some(p)
        };
        draft.publish(&mut self.lease, dest.as_deref(), action == Copy)?;
        if action != Copy
            && let Content::Library(lib) = &mut self.data
        {
            lib.checkpoint(draft);
        }
        draft.message = if action == Copy {
            "Copy saved"
        } else {
            "Saved"
        }
        .into();
        Ok(true)
    }
}

fn choose(kind: usize, parent: &Path, copy: bool) -> Result<Option<PathBuf>> {
    let (ext, name) = TYPES[kind];
    let Some(mut path) = crate::desktop::file_dialog()
        .set_title(if copy { "Save Copy As" } else { "Save As" })
        .set_directory(parent)
        .add_filter(name, &ext.0)
        .save_file()
    else {
        return Ok(None);
    };
    if path.extension().is_none() {
        path.set_extension(ext.primary());
    }
    ensure!(
        path.extension().is_some_and(|e| ext.matches(e)),
        "Choose a .{} file",
        ext.primary()
    );
    if (copy || kind >= 4) && !super::super::documents::confirm_copy(&path, kind, false) {
        return Ok(None);
    }
    Ok(Some(path))
}

pub(in crate::desktop::ui) fn save_menu(ui: &mut egui::Ui, editable: bool) -> Option<Action> {
    for (name, action) in [("Save", Save), ("Save As…", As), ("Save Copy As…", Copy)] {
        if (editable || action != Save) && ui.button((surface::gutter(""), name)).clicked() {
            ui.close();
            return Some(action);
        }
    }
    None
}
impl Files {
    #[cfg(test)]
    pub(in crate::desktop::ui) fn has_dirty(&self) -> bool {
        self.tabs.iter().any(Snapshot::dirty)
    }
    pub(in crate::desktop::ui) fn cancel_drag(&mut self) {
        for tab in &mut self.tabs {
            if let Some(d) = &mut tab.draft {
                d.pickup = None;
                d.placing = None;
            }
        }
    }
    pub(in crate::desktop::ui) fn design(&self, id: Id) -> bool {
        self.tabs.iter().any(|s| s.key == id && s.draft.is_some())
    }
    pub(in crate::desktop::ui) fn gesture(&self) -> bool {
        self.tabs.iter().any(|s| {
            s.draft
                .as_ref()
                .is_some_and(|d| d.pickup.is_some() || d.placing.is_some())
                || matches!(&s.data,Content::Library(l) if l.busy())
        })
    }
    pub(in crate::desktop::ui) fn execute(&mut self, id: Id, action: Action) -> bool {
        if matches!(action, As | Copy) && self.gesture() {
            rfd::MessageDialog::new()
                .set_description("Finish or cancel the current command before saving.")
                .show();
            return false;
        }
        let Some(s) = self.tabs.iter_mut().find(|s| s.key == id) else {
            return false;
        };
        match s.execute(action) {
            Ok(done) => done,
            Err(e) if matches!(action, Undo | Redo) => {
                if let Some(d) = &mut s.draft {
                    d.message = format!("{e:#}");
                }
                false
            }
            Err(e) => {
                #[cfg(test)]
                eprintln!("{}: {e:#}", s.label());
                #[cfg(not(test))]
                rfd::MessageDialog::new()
                    .set_title("Free Documents")
                    .set_description(format!(
                        "{}\n{e:#}\nKeep inspecting, retry or use Save As to an unused path.",
                        s.label()
                    ))
                    .show();
                false
            }
        }
    }

    pub(super) fn save_selected(&mut self, ids: &[Id]) {
        let mut saved = vec![];
        for (id, label) in self.dirty_files() {
            if ids.contains(&id) {
                if !self.execute(id, Save) {
                    break;
                }
                saved.push(label);
            }
        }
        self.workspace.message = format!(
            "Saved {}. Remaining unsaved: {}",
            saved.join(", "),
            self.dirty_files()
                .into_iter()
                .map(|(_, s)| s)
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    fn active_action(&mut self, a: Action) {
        if let Some(id) = self.active {
            self.execute(id, a);
        }
    }
    pub(in crate::desktop::ui) fn project_button(&mut self, ui: &mut egui::Ui) {
        if let Some(id) = self.focus
            && ui
                .add_enabled_ui(self.design(id), |ui| {
                    project_row::action(ui, "Save", "Save focused free document")
                })
                .inner
        {
            self.execute(id, Save);
        }
    }
    pub(in crate::desktop::ui) fn save_all(&mut self) {
        self.save_all_with(|files, id| files.execute(id, Save));
    }
    fn save_all_with(&mut self, mut save: impl FnMut(&mut Self, Id) -> bool) {
        let mut saved = vec![];
        let result = (|| -> Result<()> {
            for (id, label) in self.dirty_files() {
                ensure!(save(self, id), "Save cancelled or failed for {label}");
                saved.push(label);
            }
            if self.workspace.dirty(&[]) {
                self.workspace.publish(&[], false)?;
            }
            Ok(())
        })();
        if let Err(e) = result {
            let mut remaining: Vec<_> = self
                .dirty_files()
                .into_iter()
                .map(|(_, label)| label)
                .collect();
            if self.workspace.dirty(&[]) {
                remaining.push(format!(
                    "Project group {}",
                    self.workspace.path().unwrap().display()
                ));
            }
            self.workspace.message = format!(
                "{e:#}. Completed saves retained: {}. Remaining unsaved: {}",
                saved.join(", "),
                remaining.join(", ")
            );
        }
    }
    pub(super) fn quick_save(&mut self, ui: &mut egui::Ui, mixed: bool) {
        if surface::quick(
            ui,
            "Save",
            "Save active document (Ctrl+S)",
            self.active.is_some_and(|id| self.design(id)),
        ) {
            self.active_action(Save)
        }
        if !mixed && surface::quick(ui, "Save All", "Save All Documents", true) {
            self.save_all()
        }
    }
    pub(super) fn file_menu(&mut self, ui: &mut egui::Ui, mixed: bool) {
        if let Some(id) = self.active
            && let Some(a) = save_menu(ui, self.design(id))
        {
            self.active_action(a)
        }
        if !mixed && ui.button((surface::gutter(""), "Save All")).clicked() {
            ui.close();
            self.save_all()
        }
    }
    pub(super) fn edit_menu(&mut self, ui: &mut egui::Ui) {
        if self.active.and_then(|id| self.named(id)).is_some_and(|f| {
            f.path
                .extension()
                .is_some_and(|x| eda_format::native::BOARD.matches(x))
        }) {
            ui.menu_button("Design", |ui| {
                ui.add_enabled(false, egui::Button::new("Layer Stack Manager"));
                ui.label("Attach the PCB to a writable project first.");
            });
        }
        if self.active.is_some_and(|id| self.design(id)) {
            ui.menu_button("Edit", |ui| {
                for (label, a) in [("Undo    Ctrl+Z", Undo), ("Redo    Ctrl+Y", Redo)] {
                    if ui.button(label).clicked() {
                        ui.close();
                        self.active_action(a);
                    }
                }
            });
        }
    }
    pub(in crate::desktop::ui) fn shortcuts(&mut self, ui: &egui::Ui) {
        if !ui.is_enabled()
            || ui.memory(|m| m.top_modal_layer().is_some())
            || ui.ctx().text_edit_focused()
            || !self.active.is_some_and(|id| self.design(id))
        {
            return;
        }
        for (key, a) in [(Key::S, Save), (Key::Z, Undo), (Key::Y, Redo)] {
            if ctrl(ui, key) {
                self.active_action(a);
                return;
            }
        }
    }
}
impl DesktopApp {
    pub(in crate::desktop::ui) fn free_action(&mut self, id: Id, a: Action) {
        // Both context menus can target an inactive tab. Save As must be
        // able to select its replacement before the picker can publish it.
        if matches!(a, As | Copy) && self.snapshot_busy() {
            self.open_feedback("Finish or cancel the current command before saving.".into());
            return;
        }
        if matches!(a, As | Copy) && !self.can_activate_free() {
            return;
        }
        if self.free.execute(id, a) && a == As {
            self.select_free(id);
        }
    }
}

impl Files {
    pub(in crate::desktop::ui) fn recovery_keys(&self) -> Vec<(Id, PathBuf, usize)> {
        self.tabs
            .iter()
            .filter(|tab| tab.dirty())
            .map(|tab| {
                (
                    tab.key,
                    tab.lease.path.clone(),
                    tab.draft
                        .as_ref()
                        .map_or(0, |d| Arc::as_ptr(&d.history[d.cursor]) as usize),
                )
            })
            .collect()
    }
    pub(in crate::desktop::ui) fn recovery_documents(
        &self,
    ) -> Vec<(PathBuf, Result<NativeDocument>)> {
        self.tabs
            .iter()
            .filter(|t| t.dirty())
            .filter_map(|tab| {
                let d = tab.draft.as_ref()?;
                let doc = if *d.saved == *d.current() {
                    cfb::read_bytes(&d.bytes).map_err(Into::into)
                } else {
                    d.encoded()
                };
                Some((tab.lease.path.clone(), doc))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests;

impl Files {
    pub(in crate::desktop::ui) fn storage_paths(&self) -> Vec<(Id, PathBuf, bool, usize)> {
        self.tabs
            .iter()
            .filter(|s| s.lease.identity.is_some())
            .map(|s| {
                (
                    s.key,
                    s.lease.path.clone(),
                    s.dirty(),
                    s.draft
                        .as_ref()
                        .map_or(0, |d| Arc::as_ptr(&d.history[d.cursor]) as usize),
                )
            })
            .collect()
    }
    pub(in crate::desktop::ui) fn storage_bytes(&self, key: Id) -> Result<Vec<u8>> {
        let s = self
            .tabs
            .iter()
            .find(|s| s.key == key)
            .context("Closed file")?;
        if let Some(d) = &s.draft {
            d.check_source(&s.lease)?;
            if d.dirty() {
                return Ok(eda_format::project_io::cfb_bytes(
                    &d.encoded()?,
                    tempfile::tempdir()?.path(),
                )?);
            }
        }
        Ok(fs::read(&s.lease.path)?)
    }
    pub(in crate::desktop::ui) fn storage_revert(
        &mut self,
        key: Id,
        r: &eda_format::recovery::timeline::Review,
        i: usize,
    ) -> Result<()> {
        let tab = self
            .tabs
            .iter_mut()
            .find(|s| s.key == key)
            .context("Closed file")?;
        let path = tab.lease.path.clone();
        ensure!(
            !tab.dirty() && r.source.path == path,
            "Save or discard changes first"
        );
        independent(&path, true)?;
        eda_engine::commands::attachments::check_claims(&path, None)?;
        let bytes = r.events[i].bytes()?;
        eda_session::local_history::validate_payload(&path, &bytes)?;
        let temp = tempfile::tempdir()?;
        let test = temp.path().join(path.file_name().unwrap());
        fs::write(&test, &bytes)?;
        let validated = Snapshot::read(&test)?;
        if let Some(reason) = validated.draft.as_ref().and_then(|d| d.reason.as_ref()) {
            anyhow::bail!("Cannot restore · {reason}");
        }
        ensure!(
            super::super::history::identity(&test)? == r.source.id,
            "Incompatible version"
        );
        if let Some(d) = &mut tab.draft {
            d.authorize(&mut tab.lease)?;
        } else {
            ensure!(
                Some(Sha256::digest(fs::read(&path)?).into()) == tab.settings_digest,
                "External change. Reopen first."
            );
            tab.lease.promote()?;
        }
        r.revert(i, || {
            independent(&path, true)?;
            ensure!(
                tab.lease.identity.as_deref() == Some(&Handle::from_path(&path)?),
                "Working file changed"
            );
            Ok(())
        })?;
        let lease = tab.lease.saved(&path)?;
        let mut next = Snapshot::read_reserved(&path, Some(lease))?;
        if let Some(d) = &mut next.draft {
            d.writer = true;
        }
        next.key = key;
        *tab = next;
        Ok(())
    }
}
