//! A live owner's save history. Keep one original file per edited member,
//! since even valid CFB directory dates need not match today's writer.
//! Later saves are deterministic, so retain only their revision and digest.
use super::*;
use std::hash::{DefaultHasher, Hash, Hasher};

#[derive(Default)]
pub struct SessionSaves {
    pub(super) reviewed: Option<Reviewed>,
    members: HashMap<Id, Member>,
    restored: HashMap<Id, u64>,
}

struct Member {
    path: PathBuf,
    project: Id,
    original: Vec<u8>,
    versions: HashMap<u64, (u64, [u8; 32])>,
}

// A lookup hint only. A collision cannot authorize reuse.
fn content(doc: &cfb::NativeDocument) -> u64 {
    let mut h = DefaultHasher::new();
    doc.kind.hash(&mut h);
    doc.id.hash(&mut h);
    doc.streams.hash(&mut h);
    doc.extra_streams.hash(&mut h);
    h.finish()
}

pub type Reviewed = std::collections::BTreeMap<PathBuf, String>;

pub(super) fn conflict(path: &Path) -> FormatError {
    FormatError::Invalid(format!(
        "Changed during save: {}. Review disk files before retrying.",
        path.display()
    ))
}

pub(super) fn check(
    session: Option<&SessionSaves>,
    path: &Path,
    bytes: &[u8],
) -> Result<(), FormatError> {
    if let Some(map) = session.and_then(|s| s.reviewed.as_ref())
        && map.get(path) != Some(&digest(bytes))
    {
        return Err(conflict(path));
    }
    Ok(())
}

pub(super) fn target(session: Option<&mut SessionSaves>, path: &Path, bytes: &[u8]) {
    if let Some(map) = session.and_then(|s| s.reviewed.as_mut()) {
        map.insert(path.to_owned(), digest(bytes));
    }
}

pub(super) fn verify(session: Option<&SessionSaves>, _stage: &str) -> Result<(), FormatError> {
    if let Some(map) = session.and_then(|s| s.reviewed.as_ref()) {
        for path in map.keys() {
            #[cfg(test)]
            crate::save_crash_tests::intervene(_stage, path);
            crate::recovery::safe(path).map_err(|_| conflict(path))?;
            check(session, path, &fs::read(path)?)?;
        }
    }
    Ok(())
}

impl SessionSaves {
    pub fn swap_review(&mut self, review: Option<Reviewed>) -> Option<Reviewed> {
        std::mem::replace(&mut self.reviewed, review)
    }

    pub fn forget(&mut self, id: Id) {
        self.members.remove(&id);
    }

    pub fn publish(
        &mut self,
        manifest: &Path,
        state: &ProjectState,
        ids: &[Id],
        single: bool,
        resume: bool,
    ) -> Result<HashMap<Id, u64>, FormatError> {
        self.restored.clear();
        if single
            && let [id] = ids
            && !resume
        {
            replace_one(manifest, state, *id, Some(self))?;
        } else {
            save_group(manifest, state, Some(ids), &[], resume, Some(self))?;
        }
        self.finish(manifest, state, ids)
    }

    /// A first publication can also replace existing, edited members.
    pub fn publish_additions(
        &mut self,
        manifest: &Path,
        state: &ProjectState,
        ids: &[Id],
        new: &[Id],
    ) -> Result<HashMap<Id, u64>, FormatError> {
        self.restored.clear();
        replace_additions(manifest, state, ids, new, Some(self))?;
        self.finish(manifest, state, ids)
    }

    fn finish(
        &mut self,
        manifest: &Path,
        state: &ProjectState,
        ids: &[Id],
    ) -> Result<HashMap<Id, u64>, FormatError> {
        // Verify departing members too. Only a successful manifest publication
        // retires them from the next session baseline.
        verify(Some(self), "published")?;
        if ids.contains(&state.manifest.id)
            && let Some(map) = &mut self.reviewed
        {
            let members = state
                .manifest
                .documents
                .iter()
                .map(|d| manifest.with_file_name(&d.path))
                .collect::<HashSet<_>>();
            map.retain(|path, _| path == manifest || members.contains(path));
        }
        Ok(std::mem::take(&mut self.restored))
    }

    // Called only after transferring extensions and refreshing dependencies.
    // Index predecessors, never attempted writes. This also makes a partial
    // group's already-installed targets reproducible on retry.
    pub(super) fn render(
        &mut self,
        project: Id,
        path: &Path,
        root: &Path,
        old: cfb::NativeDocument,
        bytes: Vec<u8>,
        mut target: cfb::NativeDocument,
    ) -> Result<(u64, Vec<u8>), FormatError> {
        let id = target.id;
        let prior = content(&old);
        let fingerprint = Sha256::digest(&bytes).into();
        let member = self.members.entry(id);
        let member = match member {
            std::collections::hash_map::Entry::Occupied(entry)
                if entry.get().path == path && entry.get().project == project =>
            {
                entry.into_mut()
            }
            other => other
                .insert_entry(Member {
                    project,
                    path: path.to_owned(),
                    original: bytes,
                    versions: HashMap::new(),
                })
                .into_mut(),
        };
        member.versions.insert(prior, (old.revision, fingerprint));

        let live = target.revision;
        if let Some(&(revision, expected)) = member.versions.get(&content(&target)) {
            target.revision = revision;
            let candidate = if Sha256::digest(&member.original)[..] == expected {
                member.original.clone()
            } else {
                cfb_bytes(&target, root)?
            };
            if Sha256::digest(&candidate)[..] == expected && cfb::read_bytes(&candidate)? == target
            {
                self.restored.insert(id, revision);
                return Ok((revision, candidate));
            }
            target.revision = live;
        }
        Ok((live, cfb_bytes(&target, root)?))
    }
}
