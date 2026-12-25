//! Resolve prior project names across a whole hierarchy. A board path is
//! corroboration for a choice, never an annotation source.
use super::*;
use sha2::{Digest, Sha256};

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error(
    "Unresolved prior project. Choose one complete project with --prior-project NAME and retry. Candidates: {candidates:?}. {details}"
)]
pub struct PriorProjects {
    pub candidates: Vec<String>,
    pub details: String,
    fingerprint: [u8; 32],
}

#[derive(Clone, Copy)]
pub enum Prior<'a> {
    Automatic,
    Named(&'a str),
    Reviewed(&'a PriorProjects, &'a str),
}

#[derive(Default)]
pub(super) struct Annotations {
    pending: BTreeMap<String, Record>,
}
struct Record {
    file: PathBuf,
    choices: BTreeMap<String, (String, u32)>,
    symbol: Option<String>,
}

impl Annotations {
    pub fn read(
        &mut self,
        links: &Node,
        project: &str,
        file: &Path,
        instance: &str,
        id: Id,
        symbol: Option<String>,
    ) -> Result<(String, u32)> {
        let full = format!("{instance}/{id}");
        let mut choices = BTreeMap::new();
        for entry in links.children("project") {
            let name = entry.atom(1)?;
            for path in entry
                .children("path")
                .filter(|p| p.atom(1).ok() == Some(instance))
            {
                let value = if symbol.is_some() {
                    (
                        path.scalar("reference")?.to_owned(),
                        path.scalar("unit")?.parse()?,
                    )
                } else {
                    (String::new(), 0)
                };
                ensure!(
                    choices.insert(name.to_owned(), value).is_none(),
                    "{} {full}: duplicate or ambiguous annotation in project {name:?}. Repair the duplicate in KiCad and retry.",
                    file.display()
                );
            }
        }
        if let Some(value) = choices.get(project).or_else(|| choices.get("")) {
            return Ok(value.clone());
        }
        // Placeholder only until all records and board evidence are available.
        let value = choices.values().next().with_context(|| {
            format!("{} {full}: missing annotation for {project}. Check the sheet path and annotate in KiCad, then retry.",file.display())
        })?.clone();
        ensure!(
            self.pending
                .insert(
                    full.clone(),
                    Record {
                        file: file.into(),
                        choices,
                        symbol
                    }
                )
                .is_none(),
            "Duplicate path {full}"
        );
        Ok(value)
    }

    pub fn resolve(
        mut self,
        report: &mut Inspection,
        prior: Prior<'_>,
        project: &Path,
        documents: &BTreeMap<PathBuf, Rc<Node>>,
        board: Option<&Board>,
    ) -> Result<()> {
        // KiCad leaves disjoint stale names after project renames. Only
        // genuinely competing paths constrain the user's global choice.
        self.pending.retain(|full, record| {
            let values = record.choices.values().collect::<BTreeSet<_>>();
            if values.len() > 1 {
                return true;
            }
            let projects = record.choices.keys().collect::<Vec<_>>();
            let value = if let Some(key) = &record.symbol {
                let part = &report.symbols[key];
                let pcb = board
                    .and_then(|b| {
                        b.footprints
                            .iter()
                            .find(|fp| fp.schematic_path.as_ref() == Some(key))
                    })
                    .map_or_else(String::new, |fp| format!(" · PCB {}", fp.reference));
                format!("{} unit {}{pcb}", part.reference, part.unit)
            } else {
                "sheet link".to_owned()
            };
            report
                .annotation_notices
                .entry(format!(
                    "Using unique annotation from prior projects {projects:?} at {full} - {value}"
                ))
                .or_default()
                .insert(record.file.clone());
            false
        });
        let Some(first) = self.pending.values().next() else {
            ensure!(
                !matches!(prior, Prior::Named(_)),
                "No competing prior project candidates for {}",
                project.display()
            );
            return Ok(());
        };
        let mut candidates: Vec<_> = first.choices.keys().cloned().collect();
        for record in self.pending.values().skip(1) {
            candidates.retain(|name| record.choices.contains_key(name));
        }
        let mut details = String::new();
        let mut evidence = BTreeMap::<&str, Vec<bool>>::new();
        for (full, record) in &self.pending {
            let pcb = record.symbol.as_ref().and_then(|key| {
                board?
                    .footprints
                    .iter()
                    .find(|fp| fp.schematic_path.as_ref() == Some(key))
            });
            details.push_str(&format!("\n{} {full}", record.file.display()));
            for (name, (reference, unit)) in &record.choices {
                if record.symbol.is_some() {
                    details.push_str(&format!("\n{name:?} - {reference} unit {unit}"));
                    if let Some(fp) = pcb {
                        evidence
                            .entry(name)
                            .or_default()
                            .push(fp.reference == *reference);
                        details.push_str(&format!(
                            " · PCB {} {}",
                            fp.reference,
                            if fp.reference == *reference {
                                "matches"
                            } else {
                                "differs (blocks conversion)"
                            }
                        ));
                    } else {
                        details.push_str(" · no PCB evidence")
                    }
                } else {
                    details.push_str(&format!("\n{name:?} - sheet link"))
                }
            }
        }
        ensure!(
            !candidates.is_empty(),
            "No coherent prior project covers all paths. Reconcile project annotations in KiCad and retry.{details}"
        );
        details.insert_str(0,"Competing annotations. KiCad's effective reference may depend on record order. The selected project determines physical references. Review connectivity before PCB update.");
        let matches: Vec<_> = candidates
            .iter()
            .filter(|n| {
                evidence
                    .get(n.as_str())
                    .is_some_and(|v| v.iter().all(|b| *b))
            })
            .collect();
        if let [name] = matches.as_slice() {
            details.push_str(&format!(
                "\nSuggested {name:?} from matching PCB paths. Confirm before proceeding."
            ));
        }
        let mut hash = Sha256::new();
        for path in documents.keys().map(PathBuf::as_path).chain([project]) {
            hash.update(path.as_os_str().as_encoded_bytes());
            hash.update(Sha256::digest(fs::read(path)?));
        }
        if board.is_some() {
            hash.update(Sha256::digest(fs::read(
                project.with_extension("kicad_pcb"),
            )?));
        }
        let review = PriorProjects {
            candidates,
            details,
            fingerprint: hash.finalize().into(),
        };
        let selected = match prior {
            Prior::Reviewed(old, name) if old == &review => name,
            Prior::Named(name) => name,
            _ => return Err(review.into()),
        };
        if !review.candidates.iter().any(|n| n == selected) {
            return Err(
                anyhow::Error::new(review).context(format!("Unknown prior project {selected:?}"))
            );
        }
        details = review.details;
        let note = format!("Using prior project {selected:?} on exact paths. {details}");
        let files = report.annotation_notices.entry(note).or_default();
        for record in self.pending.values() {
            files.insert(record.file.clone());
            if let Some(key) = &record.symbol {
                let part = report.symbols.get_mut(key).context("Missing occurrence")?;
                (part.reference, part.unit) = record.choices[selected].clone();
                ensure!(
                    !part.reference.trim().is_empty(),
                    "Empty reference at {key}"
                );
            }
        }
        Ok(())
    }
}
