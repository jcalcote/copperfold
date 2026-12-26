//! Capture the target at drag entry, independently of changing OS focus.
//! URI decoding must not touch the filesystem: missing entries belong to the
//! regular open pipeline, which can report them without dropping their peers.
use super::*;
use egui_winit::linux_drop::{Event, Receiver};
use std::path::PathBuf;

#[derive(PartialEq, Eq, Clone, Copy)]
struct Target {
    session: Option<eda_model::Id>,
    view: Option<super::super::navigation::EditorView>,
    batch: bool,
}

#[derive(Default)]
pub(super) struct Drops {
    receiver: Option<Receiver>,
    unavailable: bool,
    target: Option<Target>,
}

fn local(uri: &str) -> Option<PathBuf> {
    let encoded = uri.strip_prefix("file:")?;
    let encoded = encoded.strip_prefix("//").unwrap_or(encoded);
    if !encoded.starts_with('/')
        || encoded.contains(['?', '#'])
        || encoded.as_bytes().iter().enumerate().any(|(i, &b)| {
            b == b'%'
                && !encoded
                    .as_bytes()
                    .get(i + 1..i + 3)
                    .is_some_and(|v| v.iter().all(u8::is_ascii_hexdigit))
        })
    {
        return None;
    }
    let path = percent_encoding::percent_decode_str(encoded)
        .decode_utf8()
        .ok()?;
    (path.starts_with('/') && !path.starts_with("//") && !path.contains(['\0', '\r', '\n', '\\']))
        .then(|| PathBuf::from(path.as_ref()))
}

fn paths(data: &[u8]) -> Result<(Vec<PathBuf>, Vec<String>)> {
    let mut paths = vec![];
    let mut errors = vec![];
    for line in std::str::from_utf8(data)?
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
    {
        ensure!(paths.len() + errors.len() < 1024, "Too many files in drop");
        if let Some(path) = local(line) {
            paths.push(path)
        } else {
            errors.push(format!(
                "Unsupported local file URI: {}",
                line.chars().take(128).collect::<String>()
            ));
        }
    }
    ensure!(!paths.is_empty() || !errors.is_empty(), "Empty file list");
    Ok((paths, errors))
}

impl Startup {
    pub(super) fn receive_drop(&mut self, ui: &mut egui::Ui, frame: &eframe::Frame) {
        let d = &mut self.drops;
        if d.unavailable {
            return;
        }
        if d.receiver.is_none()
            && let Some(window) = frame.winit_window()
        {
            d.receiver = Receiver::new(window.clone());
            if d.receiver.is_none() {
                d.unavailable = true;
                self.feedback("File drops unavailable. Use File → Open or Add Files.".into());
                return;
            }
        }
        let Some(receiver) = &mut d.receiver else {
            return;
        };
        let events = match receiver.poll(ui.ctx()) {
            Ok(events) => events,
            Err(e) => {
                d.receiver = None;
                d.unavailable = true;
                self.feedback(format!(
                    "File drops unavailable ({e}). Use File → Open or Add Files."
                ));
                return;
            }
        };
        let app = self.editor.as_deref();
        let current = Target {
            session: app.map(DesktopApp::session),
            view: app.and_then(DesktopApp::active_view).or_else(|| {
                self.files
                    .active
                    .map(super::super::navigation::EditorView::Free)
            }),
            batch: app.is_some_and(|a| a.footprint_batch.is_some()),
        };
        if d.target != Some(current) {
            d.target = None;
        }
        let mut drop = None;
        for event in events {
            match event {
                Event::Enter => d.target = Some(current),
                Event::Leave => d.target = None,
                Event::Drop([x, y], data) => {
                    let decoded = if d.target.take() == Some(current) {
                        data.map_err(anyhow::Error::msg).and_then(|b| paths(&b))
                    } else {
                        Err(anyhow::anyhow!("Drop target changed. Retry the drop."))
                    };
                    drop = Some((egui::pos2(x as f32, y as f32), decoded));
                }
            }
        }
        let Some((point, result)) = drop else { return };
        let (paths, errors) = result.unwrap_or_else(|e| (vec![], vec![format!("{e:#}")]));
        if let Some(batch) = self
            .editor
            .as_mut()
            .and_then(|a| a.footprint_batch.as_mut())
        {
            batch.native_drop = Some((point, paths, errors));
        } else if paths.is_empty() {
            self.feedback(errors.join("\n"));
        } else {
            self.results.extend(errors);
            ui.input_mut(|i| {
                i.raw
                    .dropped_files
                    .extend(paths.into_iter().map(egui_winit::linux_drop::native_file))
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn uri_list_keeps_missing_local_peers_and_rejects_remote_paths() {
        let (p,e)=paths(b"#comment\r\nfile:///First%20%C2%B5.cfsch\r\nfile://server/x\nfile:///missing.cfsch\nfile:///Last.cfpcb\n").unwrap();
        assert_eq!(
            p,
            ["/First µ.cfsch", "/missing.cfsch", "/Last.cfpcb"].map(PathBuf::from)
        );
        assert_eq!(e.len(), 1);
        for path in [
            "file:///%2Fserver/x",
            "file://%2Fserver/x",
            "file:///bad%",
            "file:///a%00b",
            "file://host/path",
            "https://host/file",
            "file:relative",
            "file:///a?b",
            "file:///a%FF",
        ] {
            assert!(local(path).is_none(), "{path}");
        }
    }
}
