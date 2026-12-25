//! KiCad class strings are expressions in their own occurrence. Keep only
//! source names and lookup data, never a dependency on the project directory.
use super::*;
use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize)]
pub(crate) struct Context {
    pub project: String,
    pub variables: BTreeMap<String, String>,
    pub sheets: BTreeMap<Id, SourceSheet>,
}
#[derive(Default, Serialize, Deserialize)]
pub(crate) struct SourceSheet {
    pub path: String,
    pub file: String,
    pub parts: BTreeMap<Id, Id>,
}
const SECTION: &str = "extension.class_context";
impl Context {
    pub fn store(&self, state: &mut ProjectState) -> serde_json::Result<()> {
        let json = serde_json::to_string(self)?;
        state
            .manifest
            .extensions
            .entry(SECTION.into())
            .or_default()
            .insert("source".into(), serde_json::to_string(&json)?);
        Ok(())
    }
    pub(super) fn read(state: &ProjectState) -> Self {
        state
            .manifest
            .extensions
            .get(SECTION)
            .and_then(|s| s.get("source"))
            .and_then(|s| serde_json::from_str::<String>(s).ok())
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }
    fn part<'a>(&self, s: &'a ProjectState, sheet: Id, key: &str) -> Option<&'a Component> {
        let parts = &s.schematic.components;
        if let Ok(id) = key.parse::<Id>() {
            let found = self
                .sheets
                .get(&sheet)
                .and_then(|p| p.parts.get(&id))
                .or_else(|| {
                    let mut hits = self.sheets.values().filter_map(|p| p.parts.get(&id));
                    let first = hits.next()?;
                    hits.next().is_none().then_some(first)
                })?;
            parts.iter().find(|p| p.id == *found)
        } else {
            let first = parts.iter().find(|c| c.designator == key)?;
            (!parts
                .iter()
                .any(|p| p.designator == key && p.physical_id() != first.physical_id()))
            .then_some(first)
        }
    }
    fn net(&self, s: &ProjectState, sheet: Id, scope: &Scope, short: bool) -> Option<String> {
        let local = s
            .schematic
            .labels
            .iter()
            .filter(|l| scope.wires.contains(&l.id));
        let label = local
            .clone()
            .find(|l| l.global || l.power.is_some())
            .or_else(|| local.clone().find(|l| l.sheet_id == sheet))
            .or_else(|| local.into_iter().next());
        if scope.targets.iter().all(|id| {
            s.schematic
                .sheets
                .iter()
                .any(|p| p.directives.iter().any(|d| d.id == *id))
        }) {
            return Some("<NO NET>".into());
        }
        if scope.nets.len() != 1 {
            return None;
        }
        if let Some(l) = label {
            if l.global || l.power.is_some() || short {
                return Some(l.name.clone());
            }
            let path = &self.sheets.get(&l.sheet_id)?.path;
            return Some(format!("{}/{}", path.trim_end_matches('/'), l.name));
        }
        // Unlabeled, auto-named islands have no reliable source spelling.
        None
    }
    pub(super) fn resolve(
        &self,
        s: &ProjectState,
        sheet: Id,
        component: Option<&Component>,
        scope: Option<&Scope>,
        raw: &str,
    ) -> String {
        parameters::expand_text(raw, |key| {
            let field = |c: &Component, k: &str| {
                if k.eq_ignore_ascii_case("VALUE") {
                    return Some(c.value.clone());
                }
                if k.eq_ignore_ascii_case("REFERENCE") {
                    return Some(c.designator.clone());
                }
                if k.eq_ignore_ascii_case("FOOTPRINT") {
                    return c.part_options.source_footprint.clone();
                }
                let sym = s.symbols.symbols.iter().find(|x| x.id == c.symbol_id)?;
                let f = parameters::fields(sym, &c.part_options)
                    .find(|f| f.name.eq_ignore_ascii_case(k))?;
                Some(parameters::raw(f, &c.part_options, &c.designator, &c.value).to_owned())
            };
            if let Some((reference, k)) = key.split_once(':') {
                return match self.part(s, sheet, reference) {
                    Some(c) => field(c, k),
                    None => Some(format!("<Unresolved: {reference}>")),
                };
            }
            if let Some(c) = component
                && let Some(text) = field(c, key)
            {
                return Some(text);
            }
            let page = self.sheets.get(&sheet);
            match key {
                "PROJECTNAME" if page.is_some() => Some(self.project.clone()),
                "FILENAME" => Some(page?.file.clone()),
                "SHEETNAME" => Some(
                    if page?.path == "/" {
                        "Root"
                    } else {
                        page?.path.rsplit('/').next()?
                    }
                    .into(),
                ),
                "SHEETPATH" => Some(page?.path.clone()),
                "NET_NAME" | "SHORT_NET_NAME" => {
                    self.net(s, sheet, scope?, key == "SHORT_NET_NAME")
                }
                _ => self.variables.get(key).cloned(),
            }
        })
    }
}
pub(crate) fn unresolved(value: &str) -> bool {
    value.contains("${") || value.contains("<Unresolved: ")
}
