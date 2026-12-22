//! Address design records by persistent identity, never by their position in a vector.
use super::*;
use eda_model::Point;
use serde_json::Value;
#[derive(Default, Serialize, Deserialize)]
pub struct Diff {
    pub rows: Vec<String>,
    pub shapes: Vec<Shape>,
}
#[derive(Serialize, Deserialize)]
pub struct Shape {
    pub page: String,
    pub points: Vec<Point>,
    pub kind: i8,
    pub label: String,
}
fn key(v: &Value) -> Option<&str> {
    v.get("id")?.as_str()
}
fn name(v: &Value) -> String {
    for k in ["designator", "name", "text", "path"] {
        if let Some(n) = v[k].as_str() {
            return n.to_owned();
        }
    }
    key(v).unwrap_or("").chars().take(10).collect()
}
fn shape(d: &mut Diff, doc: &str, v: &Value, kind: i8) {
    if !matches!(doc, "schematic" | "pcb") {
        return;
    }
    let points = if let Some(p) = v.get("vertices") {
        serde_json::from_value(p.clone()).unwrap_or_default()
    } else {
        ["position", "at"]
            .iter()
            .filter_map(|k| serde_json::from_value(v[*k].clone()).ok())
            .collect::<Vec<_>>()
    };
    if !points.is_empty() {
        let page = if doc == "pcb" {
            "PCB".into()
        } else {
            format!("Sheet {}", v["sheet_id"].as_str().unwrap_or("root"))
        };
        d.shapes.push(Shape {
            page,
            points,
            kind,
            label: v["designator"].as_str().unwrap_or("").into(),
        });
    }
}
fn fields(a: &Value, b: &Value) -> String {
    let keys = |v: &Value| {
        v.as_object()
            .map(|m| m.keys().cloned().collect::<Vec<_>>())
            .unwrap_or_default()
    };
    let mut changes = vec![];
    for k in keys(a).into_iter().chain(keys(b)).collect::<BTreeSet<_>>() {
        if a[&k] == b[&k] || k == "revision" {
            continue;
        }
        let show = |v: &Value| {
            if matches!(k.as_str(), "vertices" | "position" | "at") {
                v.to_string()
            } else {
                v.to_string().chars().take(120).collect()
            }
        };
        let (old, new) = (show(&a[&k]), show(&b[&k]));
        changes.push(if old.is_empty() || new.is_empty() {
            k
        } else {
            format!("{k} {old} → {new}")
        });
    }
    changes.join(", ")
}
pub fn diff(old: &ProjectState, new: &ProjectState) -> Result<Diff> {
    let (a, b) = (serde_json::to_value(old)?, serde_json::to_value(new)?);
    let mut d = Diff::default();
    for doc in a
        .as_object()
        .unwrap()
        .keys()
        .chain(b.as_object().unwrap().keys())
        .collect::<BTreeSet<_>>()
    {
        let (x, y) = (&a[doc], &b[doc]);
        if x.is_null() || y.is_null() {
            d.rows.push(if x.is_null() {
                format!("+ {doc} · added")
            } else {
                format!("− {doc} · removed")
            });
            continue;
        }
        let keys = x
            .as_object()
            .unwrap()
            .keys()
            .chain(y.as_object().unwrap().keys())
            .collect::<BTreeSet<_>>();
        for k in keys {
            if k == "revision" {
                continue;
            }
            let (l, r) = (&x[k], &y[k]);
            if let (Some(ls), Some(rs)) = (l.as_array(), r.as_array())
                && ls.iter().chain(rs).all(|v| key(v).is_some())
            {
                let before = ls
                    .iter()
                    .map(|v| (key(v).unwrap(), v))
                    .collect::<BTreeMap<_, _>>();
                let after = rs
                    .iter()
                    .map(|v| (key(v).unwrap(), v))
                    .collect::<BTreeMap<_, _>>();
                for id in before.keys().chain(after.keys()).collect::<BTreeSet<_>>() {
                    let (first, last) = (before.get(id), after.get(id));
                    if first == last {
                        shape(&mut d, doc, first.unwrap(), 0);
                        continue;
                    }
                    let (verb, detail) = match (first, last) {
                        (None, _) => ("+", "added".into()),
                        (_, None) => ("−", "removed".into()),
                        (Some(f), Some(t)) => ("Δ", fields(f, t)),
                    };
                    d.rows.push(format!(
                        "{verb} {doc} / {k} · {} ({id}) · {detail}",
                        name(last.or(first).unwrap())
                    ));
                    if let Some(v) = first {
                        shape(&mut d, doc, v, -1)
                    }
                    if let Some(v) = last {
                        shape(&mut d, doc, v, 1)
                    }
                }
            } else if l != r {
                let detail = fields(l, r);
                let detail = if detail.is_empty() {
                    format!("{l} → {r}")
                } else {
                    detail
                };
                d.rows.push(format!("Δ {doc} / {k} · {detail}"))
            }
        }
    }
    let names = new
        .schematic
        .sheets
        .iter()
        .chain(&old.schematic.sheets)
        .map(|s| {
            (
                format!("Sheet {}", s.id),
                format!("Sheet · {} ({})", s.name, &s.id.to_string()[..8]),
            )
        })
        .collect::<BTreeMap<_, _>>();
    for shape in &mut d.shapes {
        if let Some(name) = names.get(&shape.page) {
            shape.page.clone_from(name);
        }
    }
    Ok(d)
}
// Three way, whole objects. Never choose between competing edits to a single record.
pub fn merge(
    base: &ProjectState,
    ours: &ProjectState,
    theirs: &ProjectState,
) -> Result<ProjectState> {
    ensure!(
        ours.manifest.documents == theirs.manifest.documents
            && base.manifest.documents == ours.manifest.documents
            && base.manifest.attachments == ours.manifest.attachments
            && ours.manifest.attachments == theirs.manifest.attachments,
        "Project document lists differ"
    );
    let (a, mut b, c) = (
        serde_json::to_value(base)?,
        serde_json::to_value(ours)?,
        serde_json::to_value(theirs)?,
    );
    for (doc, v) in b.as_object_mut().unwrap() {
        let obj = v.as_object_mut().unwrap();
        let keys = obj
            .keys()
            .chain(a[doc].as_object().unwrap().keys())
            .chain(c[doc].as_object().unwrap().keys())
            .cloned()
            .collect::<BTreeSet<_>>();
        for k in keys {
            if k == "revision" {
                continue;
            }
            let (x, y, z) = (a[doc].get(&k), obj.get(&k), c[doc].get(&k));
            if x == z || y == z {
                continue;
            }
            if x == y {
                if let Some(z) = z {
                    obj.insert(k, z.clone());
                } else {
                    obj.remove(&k);
                }
                continue;
            }
            let (Some(Value::Array(xs)), Some(Value::Array(ys)), Some(Value::Array(zs))) =
                (x, y, z)
            else {
                bail!("Conflict in {doc} / {k}")
            };
            let index = |items: &Vec<Value>| -> Result<BTreeMap<String, Value>> {
                let mut map = BTreeMap::new();
                for item in items {
                    let id = key(item).with_context(|| format!("Conflict in {doc} / {k}"))?;
                    ensure!(
                        map.insert(id.into(), item.clone()).is_none(),
                        "Duplicate ID"
                    );
                }
                Ok(map)
            };
            let (left, here, right) = (index(xs)?, index(ys)?, index(zs)?);
            let mut out = vec![];
            let mut seen = BTreeSet::new();
            for item in ys.iter().chain(zs).chain(xs) {
                let id = key(item).unwrap();
                if !seen.insert(id) {
                    continue;
                }
                let (x, y, z) = (left.get(id), here.get(id), right.get(id));
                let chosen = if x == z || y == z {
                    y
                } else if x == y {
                    z
                } else {
                    bail!("Conflict in {doc} / {k} · {} ({id})", name(item))
                };
                if let Some(v) = chosen {
                    out.push(v.clone())
                }
            }
            obj.insert(k, Value::Array(out));
        }
    }
    let state = serde_json::from_value(b)?;
    eda_format::project_io::validate_project(&state)?;
    Ok(state)
}
