//! Validate omitted terminals against the assigned local footprint, never
//! an installed library, search result or similarly named variant.
use super::*;

impl Source {
    pub(super) fn confirm_package(
        &self,
        symbol: &PlacedSymbol,
        placed: &Node,
        board: &eda_model::Footprint,
    ) -> Result<()> {
        ensure!(
            symbol.footprint == placed.atom(1)?,
            "Footprint assignment disagrees with PCB"
        );
        let (lib, name) = symbol
            .footprint
            .split_once(':')
            .context("Require qualified local footprint")?;
        let safe =
            |s: &str| !matches!(s, "" | "." | "..") && !s.contains(['\\', '/', ':', '$', '\0']);
        ensure!(safe(name) && safe(lib), "Unsafe library or package name");
        let mut snapshot = self.packages.borrow_mut();
        let table = Node::parse(
            &snapshot
                .capture(&self.root.join("fp-lib-table"))
                .context("Restore local fp-lib-table")?,
        )?;
        let matches = table
            .children("lib")
            .filter(|n| n.scalar("name").ok() == Some(lib))
            .collect::<Vec<_>>();
        ensure!(
            table.atom(0)? == "fp_lib_table" && matches.len() == 1,
            "Check local library entry for {lib}"
        );
        let entry = matches[0];
        ensure!(
            entry.scalar("type")? == "KiCad",
            "Require KiCad package library"
        );
        let uri = entry
            .scalar("uri")?
            .strip_prefix("${KIPRJMOD}/")
            .context("Require project-relative library")?;
        ensure!(
            uri.ends_with(".pretty") && uri.split('/').all(safe),
            "Unsafe package library"
        );
        let mut dir = self.root.clone();
        for folder in uri.split('/') {
            dir.push(folder);
            ensure!(
                dir.symlink_metadata()?.is_dir(),
                "Require local package directory"
            );
        }
        let path = dir.join(format!("{name}.kicad_mod"));
        let doc = Node::parse(
            &snapshot
                .capture(&path)
                .context("Restore assigned package definition")?,
        )?;
        ensure!(
            doc.atom(0)? == "footprint" && doc.atom(1)? == name,
            "Check package definition name"
        );
        let local = kicad::local_package(&doc)?;
        let slot = |slots: &[eda_model::schematic::PlatedSlot], id| {
            slots
                .iter()
                .find(|v| v.pad == id)
                .map(|v| (v.width, v.height))
        };
        let mut pads = local.pads;
        for land in &board.pads {
            let i = pads
                .iter()
                .position(|p| {
                    p.number == land.number
                        && p.position == land.position
                        && p.width == land.width
                        && p.height == land.height
                        && p.frame == land.frame
                        && p.layer_mask == land.layer_mask
                        && p.drill == land.drill
                        && slot(&local.details.slots, p.id) == slot(&board.details.slots, land.id)
                        && p.shape == land.shape
                        && p.corner_radius == land.corner_radius
                        && p.custom == land.custom
                })
                .with_context(|| format!("Local package disagrees at pad {}", land.number))?;
            pads.remove(i);
        }
        ensure!(
            pads.is_empty()
                && board.holes == local.holes
                && board.details.slots.len() == local.details.slots.len(),
            "Local pad or drill inventory differs from the board"
        );
        Ok(())
    }
}

#[derive(Clone, Serialize, Default)]
pub struct Membership {
    pub terminals: Vec<String>,
    #[serde(skip)]
    pub outstanding: Vec<String>,
    pub sites: Vec<String>,
    pub schematic_only: Vec<Vec<(String, String)>>,
    pub pcb_only: Vec<Vec<(String, String)>>,
}

impl Membership {
    pub(super) fn board(&mut self, source: &Board) {
        for fp in &source.footprints {
            let link = if fp.board_only {
                "board_only"
            } else if fp.schematic_path.is_some() {
                "linked path"
            } else {
                "unlinked"
            };
            for (i, pad) in fp.pads.iter().enumerate() {
                let number = if pad.number.is_empty() {
                    "(unnumbered)"
                } else {
                    pad.number.as_str()
                };
                self.sites.push(format!(
                    "{}.{number} · {} site {} · {link} · {}{}",
                    fp.reference,
                    pad.kind,
                    i + 1,
                    pad.net.as_deref().unwrap_or("no net"),
                    if pad.no_connect {
                        " · explicit no-connect"
                    } else {
                        ""
                    }
                ));
            }
        }
        self.sites.sort();
    }
    pub(super) fn terminals(&mut self, s: &eda_model::ProjectState) {
        self.outstanding.clear();
        for c in &s.schematic.components {
            let Some(symbol) = s.symbols.symbols.iter().find(|p| p.id == c.symbol_id) else {
                continue;
            };
            for pin in &symbol.pins {
                let unmatched = c.part_options.on_board()
                    && c.footprint_id.is_some()
                    && crate::eco::mapped_footprint_pads(s, c.id, pin.id, &pin.number).is_empty();
                let state = if !c.part_options.on_board() {
                    "off board"
                } else if c.footprint_id.is_none() {
                    "no board model"
                } else if unmatched {
                    "unmapped terminal"
                } else {
                    "mapped"
                };
                let nc = if c.part_options.no_connect.contains(&pin.number)
                    || symbol.effective_type(pin, &c.part_options)
                        == eda_model::ElectricalType::NoConnect
                {
                    " · explicit no-connect"
                } else {
                    ""
                };
                let evidence = format!(
                    "{}.{} · {} · {:?} · {state}{nc}",
                    c.designator,
                    pin.number,
                    pin.name,
                    symbol.effective_type(pin, &c.part_options)
                );
                if unmatched {
                    self.outstanding.push(evidence.clone());
                }
                self.terminals.push(evidence);
            }
        }
        self.terminals.sort();
        self.outstanding.sort();
    }
}

pub(super) fn exclusions(
    settings: &serde_json::Value,
    board: Option<&Node>,
) -> Result<Vec<String>> {
    let Some(items) = settings.pointer("/board/design_settings/drc_exclusions") else {
        return Ok(vec![]);
    };
    let mut ids = BTreeSet::new();
    fn collect<'a>(n: &'a Node, ids: &mut BTreeSet<&'a str>) {
        if n.atom(0).ok() == Some("uuid")
            && let Ok(id) = n.atom(1)
        {
            ids.insert(id);
        }
        for child in n.items() {
            collect(child, ids);
        }
    }
    if let Some(doc) = board {
        collect(doc, &mut ids);
    }
    let mut notes = vec![];
    for (i, entry) in items
        .as_array()
        .context("Check drc_exclusions array")?
        .iter()
        .enumerate()
    {
        let key = entry
            .as_str()
            .or_else(|| entry.get(0)?.as_str())
            .context("Check source DRC exclusion")?;
        let parts = key.split('|').collect::<Vec<_>>();
        let status = if parts.len() < 4 || parts[0] != "clearance" {
            "unsupported type or format"
        } else if parts[3..].iter().any(|id| !ids.contains(id)) {
            "unresolved source identities"
        } else {
            "source identities present, native match unverified"
        };
        // A free-text comment can contain spaces, quotes and nested path
        // separators. Omit that entire field before JSON escaping. This
        // policy does not apply to electrical names or identity fields.
        let mut evidence = entry.clone();
        if let Some(fields) = evidence.as_array_mut() {
            for comment in fields.iter_mut().skip(1) {
                if comment.as_str().is_none_or(|s| s.contains(['/', '\\'])) {
                    *comment = serde_json::Value::from("[external path]");
                }
            }
        }
        let entry = portable_notice(&evidence.to_string());
        notes.push(format!("Source DRC exclusion {} · {status} · {entry} · No native waiver. Run DRC and inspect the location.",i+1));
    }
    Ok(notes)
}

// Never persist local roots, URI credentials, or control characters from
// dependency diagnostics. Electrical names such as /VPP/MCLR remain intact.
pub fn portable_notice(text: &str) -> String {
    // A diagnostic can contain a quoted JSON comment, escaped Windows
    // separators or punctuation immediately before a path. Keep the rest
    // of each record, including comments without external references.
    let clean = text.replace(['\r', '\n', '\t'], " ");
    let mut result = String::new();
    let delimiters = ['"', '\'', '·', ';', ')', ']', '}'];
    for piece in clean.split_inclusive(delimiters) {
        let field = piece.trim_end_matches(delimiters);
        let tokens = field.match_indices(['/', '\\']);
        let mut path = None;
        for (i, _) in tokens {
            let before = &field[..i];
            let after = &field[i..];
            if before.ends_with(':') {
                // URI (including embedded credentials) or drive prefix.
                if after.starts_with("//") {
                    path = Some(before.rfind([' ', '(', '[', '=', ',']).map_or(0, |v| v + 1));
                    break;
                }
                if i >= 2
                    && before.as_bytes()[i - 2].is_ascii_alphabetic()
                    && (i == 2 || !before.as_bytes()[i - 3].is_ascii_alphanumeric())
                {
                    path = Some(i - 2);
                    break;
                }
            }
            if before.ends_with(|c: char| c.is_alphanumeric() || matches!(c, '_' | '-' | '.')) {
                continue;
            }
            let first = after.split_whitespace().next().unwrap_or_default();
            if after.starts_with('\\')
                || after.starts_with("//")
                || first.contains('.')
                || first.matches('/').count() > 2
                || [
                    "/home/", "/tmp/", "/var/", "/Users/", "/mnt/", "/opt/", "/media/", "/run/",
                ]
                .iter()
                .any(|p| first.starts_with(p))
                || after
                    .split_whitespace()
                    .skip(1)
                    .any(|w| w.contains(['/', '\\']) && w.contains('.'))
            {
                path = Some(i);
                break;
            }
        }
        if let Some(i) = path {
            result.push_str(&field[..i]);
            result.push_str("[external path]");
            result.push_str(&piece[field.len()..]);
        } else {
            result.push_str(piece);
        }
    }
    result
}
