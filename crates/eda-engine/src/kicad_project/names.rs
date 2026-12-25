//! KiCad escapes belong to electrical fields, after S-expression parsing.
use super::*;

pub(super) fn enable(state: &mut eda_model::ProjectState, notices: &mut BTreeSet<String>) {
    state
        .manifest
        .extensions
        .entry("extension.schematic_connectivity".into())
        .or_default()
        .insert("mode".into(), "2".into());
    notices.insert("KiCad exact names · Net names are case-sensitive, including new labels and ports. Keep spaces and ~{…} negation when editing.".into());
}

// One left-to-right pass. In particular, braces around arbitrary text are
// not escapes and a slash in the result is never split into path elements.
pub(crate) fn decode(raw: &str) -> String {
    resolve_slashes(unescape(raw))
}
fn resolve_slashes(decoded: String) -> String {
    // KiCad reserves slash for path boundaries. Resolve the remaining
    // slash spelling only, never recursively interpret other escapes.
    if !decoded.contains("{slash}") {
        return decoded;
    }
    let mut out = String::new();
    let mut rest = decoded.as_str();
    while let Some((prefix, tail)) = rest.split_once("{slash}") {
        out.push_str(prefix);
        out.push_str(if prefix.ends_with(['~', '_', '^', '$']) {
            "{slash}"
        } else {
            "/"
        });
        rest = tail;
    }
    out.push_str(rest);
    out
}
/// Interpret literal slashes only within the already isolated schematic
/// signal. A slash inside a structural marker belongs to its body.
pub(crate) fn schematic_name(raw: &str) -> String {
    // The decoded prefix can itself be an escape, as in
    // X{dollar}{slash}Q. Do not rewrite slashes in board paths.
    resolve_slashes(unescape(raw).replace('/', "{slash}"))
}
fn unescape(mut raw: &str) -> String {
    const ESCAPES: [(&str, char); 13] = [
        ("{quote}", '\''),
        ("{dollar}", '$'),
        ("{tab}", '\t'),
        ("{brace}", '{'),
        ("{slash}", '/'),
        ("{space}", ' '),
        ("{colon}", ':'),
        ("{backslash}", '\\'),
        ("{dblquote}", '"'),
        ("{lt}", '<'),
        ("{gt}", '>'),
        ("{bar}", '|'),
        ("{comma}", ','),
    ];
    let mut out = String::with_capacity(raw.len());
    while let Some(i) = raw.find('{') {
        out.push_str(&raw[..i]);
        let marker = raw[..i].ends_with(['~', '_', '^', '$']);
        raw = &raw[i..];
        if marker {
            out.push('{');
            raw = &raw[1..];
        } else if let Some(rest) = raw.strip_prefix("{return}") {
            raw = rest;
        } else if let Some((token, c)) = ESCAPES.iter().find(|(token, _)| raw.starts_with(token)) {
            out.push(*c);
            raw = &raw[token.len()..];
        } else {
            out.push('{');
            raw = &raw[1..];
        }
    }
    out.push_str(raw);
    out
}

pub(super) fn signal(raw: &str, notices: &mut BTreeSet<String>) -> Result<String> {
    // Check the original grammar. An escaped space is part of one name.
    for (i, _) in raw.match_indices('{') {
        if !raw[..i].ends_with(['~', '_', '^', '$'])
            && let Some((body, _)) = raw[i + 1..].split_once('}')
            && body.chars().any(char::is_whitespace)
        {
            bail!("Unsupported grouped KiCad bus {raw}");
        }
    }
    let name = schematic_name(raw);
    ensure!(
        eda_model::schematic::valid_signal(&name, true),
        "Empty or invalid signal name. Give the label, supply or terminal a name and rescan."
    );
    if name.contains('\t') || name.trim().is_empty() {
        notices.insert(format!("Signal {name:?} contains a tab or only spaces. Graphics show tabs as arrows and space-only names as dots. Paste the actual characters when editing."));
    }
    if raw.contains("{brace}") && name.contains('{') {
        notices.insert(format!("Check nested signal escape {raw}. Decoded once as {name}. Verify pad membership before PCB update."));
    }
    if name.contains("_{") || name.contains("^{") || name.contains("${") {
        notices.insert(format!("Signal {name} retains unsupported subscript, superscript or variable markup as literal text. Review its appearance and name."));
    }
    Ok(name)
}

// Normalize only net declarations and references. Quoted numeric names
// retain their token kind. Codes and paths are never translated.
pub(super) fn board(doc: &mut Node) -> Result<()> {
    fn field(item: &mut Node) {
        let index = match item.atom(0) {
            Ok("net_name") => 1,
            Ok("net") if item.items().len() == 3 => 2,
            Ok("net") if item.items().len() == 2 => 1,
            _ => return,
        };
        if let Node::List(v) = item
            && let Some(Node::Atom(name) | Node::QuotedNet(name)) = v.get_mut(index)
        {
            *name = decode(name);
        }
    }
    if let Node::List(items) = doc {
        for item in items {
            match item.atom(0) {
                Ok("net") => field(item),
                Ok("footprint" | "segment" | "via" | "arc" | "zone") => {
                    if let Node::List(children) = item {
                        for child in children {
                            if child.atom(0).ok() == Some("pad")
                                && let Node::List(pad) = child
                            {
                                pad.iter_mut().for_each(field);
                            } else {
                                field(child);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }
    let mut seen = BTreeSet::new();
    for n in doc.children("net") {
        let name = n.atom(2)?;
        ensure!(
            seen.insert(name),
            "Ambiguous PCB net names after decoding {name}. Review pad membership and class assignments, give each net a unique source name and rescan."
        );
    }
    Ok(())
}
