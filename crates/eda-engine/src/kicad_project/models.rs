//! Resolve only model roots authorized by the selected local project or KiCad installation.
//! Never apply this lookup to downloaded library archives.
use std::path::{Component, Path, PathBuf};

fn roots(project: &Path, variable: &str) -> Vec<PathBuf> {
    if variable == "KIPRJMOD" {
        return vec![project.to_owned()];
    }
    let version = variable
        .strip_prefix("KICAD")
        .and_then(|s| s.strip_suffix("_3DMODEL_DIR"));
    if variable != "KISYS3DMOD"
        && !version.is_some_and(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
    {
        return vec![];
    }
    if let Some(root) = std::env::var_os(variable).filter(|p| Path::new(p).is_absolute()) {
        return vec![root.into()];
    }
    #[cfg(target_os = "windows")]
    return std::env::var_os("ProgramFiles")
        .zip(version)
        .map(|(p, v)| PathBuf::from(p).join(format!("KiCad/{v}.0/share/kicad/3dmodels")))
        .into_iter()
        .collect();
    #[cfg(target_os = "macos")]
    return vec!["/Applications/KiCad/KiCad.app/Contents/SharedSupport/3dmodels".into()];
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    vec![
        "/usr/share/kicad/3dmodels".into(),
        "/usr/local/share/kicad/3dmodels".into(),
    ]
}

pub(super) fn step(project: &Path, reference: &str) -> Option<eda_model::schematic::StepModel> {
    let normalized = reference.replace('\\', "/");
    let (variable, file) = match normalized.strip_prefix("${") {
        Some(s) => s.split_once("}/")?,
        None => ("KIPRJMOD", normalized.as_str()),
    };
    let path = Path::new(file);
    if path.components().any(|c| c == Component::ParentDir) || file.starts_with("//") {
        return None;
    }
    let name = path.file_name()?.to_str()?;
    if !matches!(
        path.extension()?.to_str()?.to_ascii_lowercase().as_str(),
        "step" | "stp"
    ) {
        return None;
    }
    for root in roots(project, variable) {
        if path.is_absolute() && !path.starts_with(&root) {
            continue;
        }
        let Ok(root) = root.canonicalize() else {
            continue;
        };
        let Ok(candidate) = root.join(path).canonicalize() else {
            continue;
        };
        if candidate.starts_with(&root) && candidate.is_file() {
            let mut model = crate::mechanical::read(&candidate).ok()?;
            model.name = name.to_owned();
            return Some(model);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resolve_only_local_models_inside_allowed_roots() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("design");
        std::fs::create_dir(&root).unwrap();
        std::fs::write(temp.path().join("body.stp"), "outside").unwrap();
        std::fs::write(root.join("body.stp"), "inside").unwrap();
        assert_eq!(step(&root, "body.stp").unwrap().contents, "inside");
        for s in [
            "../body.stp",
            "${HOME}/body.stp",
            "${KIPRJMOD}/../body.stp",
            "unknown/body.stp",
            "https://example.org/body.stp",
        ] {
            assert!(step(&root, s).is_none());
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(temp.path().join("body.stp"), root.join("escape.step"))
                .unwrap();
            assert!(step(&root, "escape.step").is_none());
        }
    }
}
