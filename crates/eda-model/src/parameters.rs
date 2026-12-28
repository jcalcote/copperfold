//! Ordered local design parameters. Store one quoted JSON array so names
//! containing '=', quotes and spaces never become manifest keys.
use crate::{Manifest, schematic::PageStyle};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

const SECTION: &str = "extension.copperfold.parameters";

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Parameter {
    pub name: String,
    pub value: String,
}

impl Parameter {
    pub fn validate(rows: &[Self]) -> Result<(), String> {
        let mut names = HashSet::new();
        for (i, row) in rows.iter().enumerate() {
            let n = i + 1;
            for (field, text) in [("Name", &row.name), ("Value", &row.value)] {
                if text.contains(char::is_control) || text.chars().count() > 255 {
                    return Err(format!(
                        "Row {n} · {field} must contain at most 255 characters and no tabs or control characters"
                    ));
                }
            }
            if row.name.is_empty() || row.name.trim() != row.name {
                return Err(format!(
                    "Row {n} · Enter a name without leading or trailing whitespace"
                ));
            }
            if !names.insert(row.name.to_lowercase()) {
                return Err(format!("Row {n} · Duplicate parameter name {}", row.name));
            }
        }
        Ok(())
    }
}

impl Manifest {
    pub fn parameters(&self) -> Result<Vec<Parameter>, String> {
        let Some(section) = self.extensions.get(SECTION) else {
            return Ok(vec![]);
        };
        let encoded = section
            .get("rows")
            .filter(|_| section.len() == 1)
            .ok_or("Expected only rows in local project parameters")?;
        let json: String = serde_json::from_str(encoded).map_err(|e| e.to_string())?;
        let rows: Vec<Parameter> = serde_json::from_str(&json).map_err(|e| e.to_string())?;
        Parameter::validate(&rows)?;
        Ok(rows)
    }

    pub fn set_parameters(&mut self, rows: &[Parameter]) -> Result<(), String> {
        Parameter::validate(rows)?;
        if self.parameters()? == rows {
            return Ok(());
        }
        if rows.is_empty() {
            self.extensions.remove(SECTION);
        } else {
            let json = serde_json::to_string(rows).map_err(|e| e.to_string())?;
            let encoded = serde_json::to_string(&json).map_err(|e| e.to_string())?;
            self.extensions
                .insert(SECTION.into(), BTreeMap::from([("rows".into(), encoded)]));
        }
        Ok(())
    }

    /// Empty source fields fall back to literal sheet and file names.
    /// Expressions resolving to an empty string remain intentionally empty.
    pub fn sheet_title_block(&self, sheet: &crate::Sheet, file: &str) -> PageStyle {
        let mut page = self.resolved_page(&sheet.page);
        if sheet.page.title.is_empty() {
            page.title.clone_from(&sheet.name);
        }
        if sheet.page.document_number.is_empty() && !sheet.page.document_blank {
            page.document_number = file.into();
        }
        page
    }

    /// One substitution per explicit title field. Sheet/file fallbacks stay literal.
    pub fn resolved_page(&self, source: &PageStyle) -> PageStyle {
        let mut page = source.clone();
        let fields = [
            &mut page.title,
            &mut page.document_number,
            &mut page.revision,
            &mut page.drawn_by,
        ];
        let mut rows = None;
        for field in fields {
            if let Some(name) = field.strip_prefix('=') {
                let key = name.to_lowercase();
                if let Some(row) = rows
                    .get_or_insert_with(|| self.parameters().unwrap_or_default())
                    .iter()
                    .find(|r| r.name.to_lowercase() == key)
                {
                    field.clone_from(&row.value);
                }
            }
        }
        page
    }
}
