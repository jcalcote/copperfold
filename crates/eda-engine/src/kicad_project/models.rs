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

#[derive(Debug, PartialEq)]
pub(crate) enum ModelData {
    Denied,
    Missing,
    Present(String),
}

pub(crate) fn lookup(project: &Path, reference: &str) -> anyhow::Result<ModelData> {
    use ModelData::*;
    let normalized = reference.replace('\\', "/");
    let (variable, file) = match normalized.strip_prefix("${") {
        Some(s) => match s.split_once("}/") {
            Some(v) => v,
            None => return Ok(Denied),
        },
        None => ("KIPRJMOD", normalized.as_str()),
    };
    let path = Path::new(file);
    if file.contains(':') && !path.is_absolute()
        || file.starts_with("//")
        || path.components().any(|c| c == Component::ParentDir)
        || file.contains('\0')
    {
        return Ok(Denied);
    }
    let mut permitted = false;
    for base in roots(project, variable) {
        if path.is_absolute() && !path.starts_with(&base) {
            continue;
        }
        permitted = true;
        let Ok(root) = base.canonicalize() else {
            continue;
        };
        let Ok(candidate) = root.join(path).canonicalize() else {
            continue;
        };
        if !candidate.starts_with(&root) {
            return Ok(Denied);
        }
        if candidate.is_file() {
            return Ok(Present(
                crate::mechanical::read_source(&candidate, true)?.contents,
            ));
        }
    }
    Ok(if permitted { Missing } else { Denied })
}

/// Project-local documentation and simulation assets only. No model-root or arbitrary environment lookups.
pub(super) fn local(project: &Path, reference: &str, extensions: &[&str]) -> Option<PathBuf> {
    let file = reference.replace('\\', "/");
    let name = file.strip_prefix("${KIPRJMOD}/").unwrap_or(&file);
    let path = Path::new(name);
    if name.starts_with("//")
        || path.is_absolute() && !path.starts_with(project)
        || path.components().any(|p| p == Component::ParentDir)
        || !extensions.contains(&path.extension()?.to_str()?.to_ascii_lowercase().as_str())
    {
        return None;
    }
    let candidate = project.join(path).canonicalize().ok()?;
    (candidate.starts_with(project)
        && candidate.is_file()
        && extensions.contains(
            &candidate
                .extension()?
                .to_str()?
                .to_ascii_lowercase()
                .as_str(),
        ))
    .then_some(candidate)
}

pub(super) fn pdf(project: &Path, reference: &str) -> Option<Vec<u8>> {
    use std::io::Read;
    let path = local(project, reference, &["pdf"])?;
    let mut bytes = vec![];
    const MAX: usize = 16 * 1024 * 1024;
    std::fs::File::open(path)
        .ok()?
        .take((MAX + 1) as u64)
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() <= MAX && bytes.starts_with(b"%PDF-")).then_some(bytes)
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
        assert_eq!(
            lookup(&root, "body.stp").unwrap(),
            ModelData::Present("inside".into())
        );
        for s in [
            "../body.stp",
            "${HOME}/body.stp",
            "${KIPRJMOD}/../body.stp",
            "unknown/body.stp",
            "https://example.org/body.stp",
        ] {
            assert!(!matches!(lookup(&root, s).unwrap(), ModelData::Present(_)));
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(temp.path().join("body.stp"), root.join("escape.step"))
                .unwrap();
            assert_eq!(lookup(&root, "escape.step").unwrap(), ModelData::Denied);
        }
    }
}
