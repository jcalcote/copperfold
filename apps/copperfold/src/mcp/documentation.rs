use super::*;
use anyhow::{Context, ensure};
use eda_engine::publishing::Book;

pub(super) fn proposal(
    s: &eda_model::ProjectState,
    current: &Book,
    args: &mut Map<String, Value>,
) -> Result<Book> {
    let mut next: Book =
        serde_json::from_value(args.remove("book").context("Missing documentation")?)?;
    next.check()?;
    if let Some(value) = args.remove("refresh_document") {
        let id: Id = serde_json::from_value(value)?;
        ensure!(
            !id.is_nil() && !args.contains_key("refresh"),
            "Choose refresh or refresh_document"
        );
        ensure!(
            current == &next,
            "Changed book. Submit the unchanged documentation_get result for selective refresh"
        );
        let mut selected = next.documents.iter_mut().filter(|d| d.id == id);
        let d = selected.next().context("Unknown drawing")?;
        ensure!(selected.next().is_none(), "Ambiguous drawing ID");
        d.refresh(s);
        return Ok(next);
    }
    let all = args
        .remove("refresh")
        .map(serde_json::from_value::<bool>)
        .transpose()?
        .unwrap_or(false);
    if all {
        ensure!(
            current.documents.iter().all(|d| next
                .documents
                .iter()
                .filter(|v| v.id == d.id)
                .count()
                == 1),
            "Refresh must retain each existing drawing ID exactly once"
        );
    }
    for d in &mut next.documents {
        if let Some(old) = current.documents.iter().find(|v| v.id == d.id) {
            ensure!(d.source == old.source, "Stale or edited source stamp");
            if all {
                ensure!(
                    old.sheets == d.sheets && old.variant == d.variant,
                    "Changed drawing mapping. Submit edits separately before refreshing"
                );
            } else {
                if d == old {
                    continue;
                }
                // Witnesses belong to the stored object. Dropping or changing
                // one in a submitted book is not a new pick of the same key.
                let prior: std::collections::HashMap<_, _> = old
                    .sheets
                    .iter()
                    .flat_map(|sh| &sh.items)
                    .map(|o| (o.id, o))
                    .collect();
                for o in d.sheets.iter_mut().flat_map(|sh| &mut sh.items) {
                    if let Some(before) = prior.get(&o.id) {
                        o.references.clone_from(&before.references);
                        o.last_lines.clone_from(&before.last_lines);
                    }
                }
            }
        }
        if all {
            d.refresh(s);
        } else {
            // A pick records the current feature and foil even if the drawing
            // still awaits Import Changes. Never acknowledge the source here.
            d.remember_references(s);
        }
    }
    Ok(next)
}

#[test]
fn revision_selective_refresh_requires_current_mapping_and_preserves_sibling() {
    use eda_engine::publishing::Drawing;
    let mut state = eda_engine::fixture::power_io();
    let current = Book {
        documents: vec![Drawing::standard(&state), Drawing::standard(&state)],
        ..Default::default()
    };
    let first = current.documents[0].id;
    state.pcb.revision += 1;
    let submit = |mut args: Value| proposal(&state, &current, args.as_object_mut().unwrap());
    let request = json!({"book":current,"refresh_document":first});
    let next = submit(request.clone()).unwrap();
    assert!(!next.documents[0].stale(&state));
    assert!(next.documents[1].stale(&state));
    assert_eq!(next.documents[1], current.documents[1]);
    assert!(submit(json!({"book":current,"refresh_document":first,"refresh":false})).is_err());
    assert!(submit(json!({"book":current,"refresh_document":Id::new_v4()})).is_err());
    let mut changed = request;
    changed["book"]["documents"][0]["sheets"][0]["items"][1]["anchors"] = json!(["TL", "TR"]);
    assert!(submit(changed.clone()).is_err());
    assert!(submit(json!({"book":changed["book"],"refresh":true})).is_err());
    assert!(submit(json!({"book":next})).is_err());
    let both = submit(json!({"book":current,"refresh":true})).unwrap();
    assert!(both.documents.iter().all(|d| !d.stale(&state)));
}

#[test]
fn revision_whole_book_can_add_but_cannot_replace_or_remove_drawings() {
    use eda_engine::publishing::Drawing;
    let state = eda_engine::fixture::power_io();
    let current = Book {
        documents: vec![Drawing::standard(&state)],
        ..Default::default()
    };
    let submit = |book: &Book| {
        proposal(
            &state,
            &current,
            json!({"refresh":true,"book":book}).as_object_mut().unwrap(),
        )
    };
    let mut added = current.clone();
    added.documents.push(Drawing::new(&state, "Additional"));
    assert_eq!(submit(&added).unwrap().documents.len(), 2);
    added.documents.remove(0);
    assert!(submit(&added).is_err());
    let mut altered = current.clone();
    altered.documents[0].id = Id::new_v4();
    altered.documents[0].sheets[0].items[1].anchors = vec!["TL".into(), "TR".into()];
    assert!(submit(&altered).is_err());
    assert!(submit(&Book::default()).is_err());
}

#[test]
fn revision_stale_copper_pick_survives_forged_or_stripped_witness() {
    use eda_engine::publishing::{Drawing, Kind, Object, features, pdf};
    let mut state = eda_format::project_io::load_project(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_routed/power_io.edaproj"),
    )
    .unwrap();
    let mut view = Object::new(Kind::Fabrication, [10., 20.]);
    let mut bottom = view.clone();
    bottom.bottom = true;
    let rim = features(&state)
        .into_iter()
        .find(|f| {
            f.copper_rim()
                && f.target(&view, Kind::Diameter).is_some()
                && f.target(&bottom, Kind::Diameter).is_some()
        })
        .unwrap();
    let mut d = Drawing::new(&state, "Layer");
    state.pcb.revision += 1;
    let mut dim = Object::new(Kind::Diameter, [160., 120.]);
    dim.view = Some(view.id);
    dim.anchors = vec![rim.key.clone()];
    d.sheets[0].items = vec![view.clone(), dim];
    let mut current = Book {
        documents: vec![d],
        ..Default::default()
    };
    let submit = |book: &Book, mut request: Value| {
        proposal(&state, book, request.as_object_mut().unwrap()).unwrap()
    };
    let picked = submit(&Book::default(), json!({"book":current}));
    assert!(picked.documents[0].stale(&state));
    let original = &picked.documents[0].sheets[0].items[1].references;
    assert!(original.contains_key(&rim.key));
    view.bottom = true;
    current.documents[0].sheets[0].items[0] = view;
    current.documents[0].remember_references(&state);
    assert_ne!(
        &current.documents[0].sheets[0].items[1].references,
        original
    );
    for forged in [true, false] {
        if !forged {
            current.documents[0].sheets[0].items[1].references.clear();
        }
        let flipped = submit(&picked, json!({"book":current}));
        assert!(flipped.documents[0].stale(&state));
        let accepted = submit(
            &flipped,
            json!({"book":flipped,"refresh_document":flipped.documents[0].id}),
        );
        assert!(!accepted.documents[0].stale(&state));
        assert_eq!(
            &accepted.documents[0].sheets[0].items[1].references,
            original
        );
        assert!(pdf(&accepted.render(&state).unwrap()).is_err());
    }
}
