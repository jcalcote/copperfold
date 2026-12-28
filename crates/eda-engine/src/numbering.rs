//! Project presentation order never moves an electrical document. Compiled
//! keys include the entire chain of instance IDs, independent of display text.
use crate::{EngineError, channels::scoped, commands::ApplyEffects};
use eda_model::{Id, Manifest, ProjectState, Schematic, Sheet, schematic::PageStyle};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

pub use eda_model::numbering::{Numbering, SECTION, valid};
#[derive(Default, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Edit {
    pub settings: Numbering,
    /// Only changed document fields. An empty string means explicitly blank.
    pub documents: BTreeMap<Id, String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub id: Id,
    pub sheet: Id,
    pub tab: Option<Id>,
    pub document: String,
    pub path: String,
    /// First visit ranks in the full occurrence tree, before logical deduplication.
    pub depth: usize,
    pub breadth: usize,
    pub level: usize,
}

fn invalid(reason: impl Into<String>) -> EngineError {
    EngineError::InvalidParameters(reason.into())
}

fn read(m: &Manifest) -> Result<Numbering, EngineError> {
    Numbering::read(m).map_err(invalid)
}

pub fn automatic(m: &Manifest) -> bool {
    read(m).is_ok_and(|n| n.automatic)
}

fn ordered(ids: &[Id], available: &[Id]) -> Vec<Id> {
    let mut left: HashSet<_> = available.iter().copied().collect();
    ids.iter()
        .chain(available)
        .copied()
        .filter(|id| left.remove(id))
        .collect()
}

/// Return a complete draft, omitting deleted sources and occurrences.
pub fn load(m: &Manifest, s: &Schematic) -> Result<Numbering, EngineError> {
    let mut n = read(m)?;
    let ids = project_order(m, s);
    n.order = ordered(&n.order, &ids);
    n.numbers.retain(|id, _| n.order.contains(id));
    let keys: Vec<_> = hierarchy(m, s, true)?.iter().map(|r| r.id).collect();
    n.compiled_order = ordered(&n.compiled_order, &keys);
    n.compiled.retain(|id, _| n.compiled_order.contains(id));
    n.refresh();
    Ok(n)
}

fn store(n: &Numbering, state: &mut ProjectState) -> Result<(), EngineError> {
    let previous = load(&state.manifest, &state.schematic)?;
    for (ids, expected) in [
        (&n.order, &previous.order),
        (&n.compiled_order, &previous.compiled_order),
    ] {
        if ids.len() != expected.len() || ordered(ids, expected) != *ids {
            return Err(invalid("Missing or repeated numbering row"));
        }
    }
    if n.numbers.keys().any(|k| !n.order.contains(k))
        || n.compiled.keys().any(|k| !n.compiled_order.contains(k))
    {
        return Err(EngineError::UnknownId);
    }
    if n.numbers
        .values()
        .chain(n.compiled.values())
        .chain(&n.total)
        .any(|v| !valid(v))
        || n.total != previous.total && n.total.as_ref() != Some(&n.order.len().to_string())
    {
        return Err(invalid("Invalid number or sheet count"));
    }
    let mut next = n.clone();
    next.refresh();
    if next != *n {
        return Err(invalid("Automatic sheet numbers are read only"));
    }
    if previous == next {
        return Ok(());
    }
    if next.automatic {
        next.total = None;
        next.numbers.clear();
    }
    // Do not freeze a default order merely because a cell was edited.
    let old = read(&state.manifest)?;
    if old.order.is_empty() && previous.order == next.order {
        next.order.clear()
    }
    if old.compiled_order.is_empty() && previous.compiled_order == next.compiled_order {
        next.compiled_order.clear()
    }
    let json = serde_json::to_string(&next).map_err(|e| invalid(e.to_string()))?;
    state
        .manifest
        .extensions
        .entry(SECTION.into())
        .or_default()
        .insert(
            "data".into(),
            serde_json::to_string(&json).map_err(|e| invalid(e.to_string()))?,
        );
    Ok(())
}

pub fn rows(
    n: &Numbering,
    m: &Manifest,
    s: &Schematic,
    compiled: bool,
) -> Result<Vec<Row>, EngineError> {
    let mut rows = hierarchy(m, s, compiled)?;
    let order = if compiled {
        &n.compiled_order
    } else {
        &n.order
    };
    rows.sort_by_key(|r| order.iter().position(|id| *id == r.id));
    Ok(rows)
}

fn project_order(m: &Manifest, s: &Schematic) -> Vec<Id> {
    let mut pages: Vec<_> = s.sheets.iter().collect();
    let order = m.project_order();
    pages.sort_by_key(|p| order.iter().position(|d| *d == s.file_id(p)));
    pages.into_iter().map(|p| p.id).collect()
}

fn hierarchy(m: &Manifest, s: &Schematic, compiled: bool) -> Result<Vec<Row>, EngineError> {
    let ids = project_order(m, s);
    let pages: HashMap<_, _> = s.sheets.iter().map(|p| (p.id, p)).collect();
    if ids.is_empty()
        || pages.len() != ids.len()
        || ids.contains(&Id::nil())
        || m.documents
            .iter()
            .filter(|d| d.kind == eda_model::DocumentKind::Schematic)
            .any(|d| !s.sheets.iter().any(|p| s.file_id(p) == d.id))
    {
        return Err(invalid("Missing or repeated logical sheet"));
    }
    let mut children = HashSet::new();
    let mut symbols = HashSet::new();
    for symbol in s.sheets.iter().flat_map(|p| &p.symbols) {
        if symbol.id.is_nil() || !symbols.insert(symbol.id) {
            return Err(invalid("Missing or repeated instance identity"));
        }
        if !pages.contains_key(&symbol.child) {
            return Err(invalid("Missing child sheet"));
        }
        children.insert(symbol.child);
    }
    let mut queue = VecDeque::new();
    for &id in &ids {
        if !children.contains(&id) {
            queue.push_back((id, id, None, None, String::new(), 0usize));
        }
    }
    let mut rows = Vec::new();
    let mut seen = HashSet::new();
    let mut sources = HashSet::new();
    let mut paths = HashSet::new();
    while let Some((sheet, key, tab, scope, parent, level)) = queue.pop_front() {
        let page = pages[&sheet];
        sources.insert(sheet);
        let id = key;
        if !seen.insert(id) || level >= ids.len() || rows.len() >= ids.len() + 4096 {
            return Err(invalid("Cyclic or ambiguous sheet hierarchy"));
        }
        let doc = m
            .documents
            .iter()
            .find(|d| d.id == s.file_id(page) && d.kind == eda_model::DocumentKind::Schematic)
            .ok_or_else(|| invalid("Missing schematic document"))?;
        let document = doc.path.rsplit('/').next().unwrap_or(&doc.path).to_owned();
        let path = if parent.is_empty() {
            page.name.clone()
        } else {
            parent
        };
        if compiled && !paths.insert(path.to_lowercase()) {
            return Err(invalid(format!("Ambiguous compiled path {path}")));
        }
        rows.push(Row {
            id,
            sheet,
            tab,
            document,
            path: path.clone(),
            depth: rows.len(),
            breadth: 0,
            level,
        });
        let mut edges: Vec<_> = page.symbols.iter().collect();
        edges.sort_by_key(|e| ids.iter().position(|i| *i == e.child));
        for e in edges.into_iter().rev() {
            let tab = scope.map_or(e.id, |parent| scoped(parent, e.id));
            let scope = (scope.is_some() || e.channel.is_some()).then_some(tab);
            let name = e.channel.as_ref().unwrap_or(&pages[&e.child].name);
            queue.push_front((
                e.child,
                scoped(scoped(key, e.id), e.child),
                Some(tab),
                scope,
                format!("{path}\\{name}"),
                level + 1,
            ));
        }
    }
    if sources.len() != ids.len() {
        return Err(invalid("Missing root or cyclic sheet hierarchy"));
    }
    // Within a level the depth-first traversal already preserves sibling order.
    // A shared source may first occur deep in a branch, then directly below
    // another root. Keep each traversal's own first visit.
    let mut visits: Vec<_> = (0..rows.len()).collect();
    visits.sort_by_key(|&i| rows[i].level);
    let mut first = HashMap::new();
    for (rank, i) in visits.into_iter().enumerate() {
        let row = &mut rows[i];
        row.breadth = rank;
        first.entry(row.sheet).or_insert((rank, row.level));
    }
    if !compiled {
        sources.clear();
        rows.retain_mut(|row| {
            row.id = row.sheet;
            (row.breadth, row.level) = first[&row.sheet];
            sources.insert(row.sheet)
        });
    }
    Ok(rows)
}

pub(crate) fn set_automatic(state: &mut ProjectState, automatic: bool) -> Result<(), EngineError> {
    let mut n = load(&state.manifest, &state.schematic)?;
    n.automatic = automatic;
    n.refresh();
    store(&n, state)
}

pub(crate) fn apply(state: &mut ProjectState, edit: Edit) -> Result<ApplyEffects, EngineError> {
    let old = state.manifest.clone();
    store(&edit.settings, state)?;
    let mut documents = vec![];
    let mut objects = vec![];
    if old != state.manifest {
        documents.push(old.id);
        objects.push(old.id)
    }
    for (id, value) in edit.documents {
        if !valid(&value) {
            return Err(invalid("Invalid document number"));
        }
        let p = &mut state
            .schematic
            .sheets
            .iter_mut()
            .find(|p| p.id == id)
            .ok_or(EngineError::UnknownId)?
            .page;
        if p.document_number != value || value.is_empty() && !p.document_blank {
            p.document_blank = value.is_empty();
            p.document_number = value;
            objects.push(id);
            if !documents.contains(&state.schematic.id) {
                documents.push(state.schematic.id)
            }
        }
    }
    Ok((objects, documents, vec![]))
}

/// Shared logical/physical title resolver. Fallback pagination is supplied
/// by the caller so legacy print ranges retain their own ordinal and count.
pub struct Title {
    pub page: PageStyle,
    pub pagination: String,
    pub file_number: bool,
}

pub fn title(
    m: &Manifest,
    s: &Schematic,
    sheet: &Sheet,
    file: &str,
    ordinal: (usize, usize),
    tab: Option<Id>,
) -> Title {
    let Ok(mut n) = read(m) else {
        return Title {
            page: m.sheet_title_block(sheet, file),
            pagination: "Invalid numbering".into(),
            file_number: false,
        };
    };
    if n.automatic {
        n.order = ordered(&n.order, &project_order(m, s));
        n.refresh();
    }
    let key = tab.and_then(|t| {
        hierarchy(m, s, true)
            .ok()?
            .into_iter()
            .find(|r| r.sheet == sheet.id && r.tab == Some(t))
            .map(|r| r.id)
    });
    resolve(m, sheet, file, ordinal, &n, key)
}

pub fn resolve(
    m: &Manifest,
    sheet: &Sheet,
    file: &str,
    ordinal: (usize, usize),
    n: &Numbering,
    occurrence: Option<Id>,
) -> Title {
    let mut page = m.sheet_title_block(sheet, file);
    let src = &sheet.page;
    let number = occurrence
        .and_then(|id| n.compiled.get(&id))
        .or_else(|| n.numbers.get(&sheet.id));
    let file_number = src.document_number.is_empty() && !src.document_blank;
    let number_text = number.cloned().unwrap_or_else(|| ordinal.0.to_string());
    let total = n.total.clone().unwrap_or_else(|| ordinal.1.to_string());
    let parameters = m.parameters().unwrap_or_default();
    let legacy = |key: &str| parameters.iter().any(|p| p.name.eq_ignore_ascii_case(key));
    let replace = |value: &str, field: &mut String| {
        if value.eq_ignore_ascii_case("=SheetNumber")
            && (number.is_some() || !legacy("SheetNumber"))
        {
            field.clone_from(&number_text)
        }
        if value.eq_ignore_ascii_case("=SheetTotal") && (n.total.is_some() || !legacy("SheetTotal"))
        {
            field.clone_from(&total)
        }
    };
    replace(&src.document_number, &mut page.document_number);
    for (source, field) in [
        (&src.title, &mut page.title),
        (&src.revision, &mut page.revision),
        (&src.drawn_by, &mut page.drawn_by),
    ] {
        replace(source, field);
        if source.eq_ignore_ascii_case("=DocumentNumber")
            && (!file_number || !legacy("DocumentNumber"))
        {
            field.clone_from(&page.document_number)
        }
    }
    Title {
        page,
        pagination: format!("{number_text} / {total}"),
        file_number,
    }
}

pub(crate) fn linked(saved: &ProjectState, current: &ProjectState) -> Vec<Id> {
    let mut ids = vec![];
    for p in &current.schematic.sheets {
        if let Some(old) = saved.schematic.sheets.iter().find(|page| page.id == p.id)
            && (old.page.document_number != p.page.document_number
                || old.page.document_blank != p.page.document_blank)
        {
            ids.push(current.schematic.file_id(p));
        }
    }
    if saved.manifest.extensions.get(SECTION) != current.manifest.extensions.get(SECTION) {
        ids.push(current.manifest.id)
    }
    ids.sort();
    ids.dedup();
    ids
}

pub(crate) fn check_group(
    saved: &ProjectState,
    current: &ProjectState,
    ids: &[Id],
) -> Result<(), String> {
    let linked = linked(saved, current);
    if linked.iter().any(|id| ids.contains(id)) && linked.iter().any(|id| !ids.contains(id)) {
        return Err("Save or discard the related sheet numbers together.".into());
    }
    Ok(())
}

/// Numbering spans all sheets, including files outside the current editor.
pub fn writable(m: &Manifest, path: &std::path::Path) -> Result<(), String> {
    let dir = path.parent().ok_or("Project folder missing")?;
    for file in std::iter::once(path.to_path_buf()).chain(
        m.documents
            .iter()
            .filter(|d| d.kind == eda_model::DocumentKind::Schematic)
            .map(|d| dir.join(&d.path)),
    ) {
        match file.metadata() {
            Ok(info) if info.permissions().readonly() => {
                return Err(format!("Read only · {}", file.display()));
            }
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.to_string()),
            _ => {}
        }
    }
    Ok(())
}
