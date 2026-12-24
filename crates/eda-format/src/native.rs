//! Native filename policy. Only interpret the final extension. Stored paths
//! remain authoritative, including the spelling of an explicit legacy suffix.
use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Suffix(pub [&'static str; 2]);

macro_rules! suffixes {
    ($($id:ident: $role:literal),+ $(,)?) => {
        $(pub const $id: Suffix = Suffix([concat!("cf", $role), concat!("eda", $role)]);)+
        pub const ALL: &[Suffix] = &[$($id),+];
    }
}
suffixes! {
    PROJECT: "proj", GROUP: "group", SHEET: "sch", BOARD: "pcb",
    SYMBOLS: "schlib", FOOTPRINTS: "pcblib", JOB: "outjob", BOM: "bom",
    DRAWING: "dwf", SIMULATION: "sim", PAGE_TEMPLATE: "template",
    DRAWING_TEMPLATE: "dtemplate", SHEET_TEMPLATE: "stemplate",
    SNIPPET: "snip", PART: "part", REVISION: "rev", REPORT: "drc",
}

impl Suffix {
    pub fn primary(self) -> &'static str {
        self.0[0]
    }
    pub fn matches(self, ext: &OsStr) -> bool {
        self.0.iter().any(|s| ext.eq_ignore_ascii_case(s))
    }
    pub fn accepts(self, path: impl AsRef<Path>) -> bool {
        path.as_ref().extension().is_some_and(|e| self.matches(e))
    }
    /// Template commands historically replace an unrecognized extension.
    pub fn normalize(self, path: &Path) -> PathBuf {
        if self.accepts(path) {
            path.to_owned()
        } else {
            path.with_extension(self.primary())
        }
    }
    pub fn stem(self, name: &str) -> &str {
        name.rsplit_once('.')
            .filter(|(_, ext)| self.matches(ext.as_ref()))
            .map_or(name, |(stem, _)| stem)
    }
    pub fn filename(self, name: &str) -> String {
        if self.accepts(name) {
            name.to_owned()
        } else {
            format!("{name}.{}", self.primary())
        }
    }
}

pub fn suffix(path: impl AsRef<Path>) -> Option<Suffix> {
    let ext = path.as_ref().extension()?;
    ALL.iter().copied().find(|s| s.matches(ext))
}

pub fn same_type(a: &Path, b: &Path) -> bool {
    a.extension() == b.extension() || suffix(a).is_some_and(|s| s.accepts(b))
}

/// Simulation setups are the one implicit sibling relationship. A project
/// document referenced by a manifest must never use this lookup.
pub fn default_setup(project: &Path) -> std::io::Result<PathBuf> {
    let mut found = None;
    for entry in std::fs::read_dir(
        project
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new(".")),
    )? {
        let name = entry?.file_name();
        let path = Path::new(&name);
        if path.file_stem() == project.file_stem()
            && SIMULATION.accepts(path)
            && found.replace(project.with_file_name(&name)).is_some()
        {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "Multiple simulation setups match the project name. Choose one explicitly.",
            ));
        }
    }
    Ok(found.unwrap_or_else(|| project.with_extension(SIMULATION.primary())))
}

#[test]
fn native_names() {
    let roles = [
        "proj",
        "group",
        "sch",
        "pcb",
        "schlib",
        "pcblib",
        "outjob",
        "bom",
        "dwf",
        "sim",
        "template",
        "dtemplate",
        "stemplate",
        "snip",
        "part",
        "rev",
        "drc",
    ];
    assert_eq!(roles.len(), ALL.len());
    for role in roles {
        let name = format!("Rev.B.cf{role}");
        let s = suffix(&name).unwrap();
        assert_eq!(s.filename("Rev.B"), name);
        for prefix in ["CF", "eDa"] {
            let alias = format!("Rev.B.{prefix}{role}");
            assert_eq!(suffix(&alias), Some(s));
            assert_eq!(s.filename(&alias), alias);
            assert_eq!(s.stem(&alias), "Rev.B");
        }
        assert_eq!(suffix(format!("{name}.bak")), None);
    }
}
