use super::*;
use egui::{Pos2, Stroke};

pub(super) fn paint(
    p: &egui::Painter,
    tag: &pubdoc::Callout,
    center: Pos2,
    z: f32,
    screen: impl Fn([f64; 2]) -> Pos2,
) {
    let ink = Color32::from_rgb(170, 46, 30);
    let stroke = Stroke::new(1.5, ink);
    for line in &tag.segments {
        p.line_segment(line.map(&screen), stroke);
    }
    for triangle in &tag.arrows {
        p.add(egui::Shape::convex_polygon(
            triangle.map(&screen).to_vec(),
            ink,
            stroke,
        ));
    }
    p.circle(
        center,
        (tag.radius as f32 * z).max(11.),
        Color32::WHITE,
        stroke,
    );
    p.text(
        center,
        egui::Align2::CENTER_CENTER,
        tag.number.to_string(),
        egui::FontId::proportional((2.7 * z).max(14.)),
        ink,
    );
}

// Missing legacy branches have a slot but no segment. Hit testing and
// highlighting both use the source slot, never the compact stroke index.
pub(super) fn leader(o: &Object, a: &pubdoc::Annotation, n: usize) -> Option<[[f64; 2]; 2]> {
    if o.kind != Kind::Balloon || n >= o.anchors.len() {
        return None;
    }
    if a.unresolved {
        Some([a.handles.get(n).copied().flatten()?, o.at])
    } else {
        a.lines.get(n).copied()
    }
}

pub(super) fn branch(
    o: &Object,
    a: &pubdoc::Annotation,
    pos: Pos2,
    screen: impl Fn([f64; 2]) -> Pos2,
) -> Option<(Id, usize)> {
    let [lo, hi] = a.bounds.map(&screen);
    if o.kind != Kind::Balloon || Rect::from_two_pos(lo, hi).expand(2.).contains(pos) {
        return None;
    }
    let mut hits = (0..o.anchors.len())
        .filter_map(|n| {
            let line = leader(o, a, n)?;
            Some((n, pos.distance(annotation::closest(pos, line.map(&screen)))))
        })
        .filter(|(_, d)| *d <= 3.)
        .collect::<Vec<_>>();
    hits.sort_by(|a, b| a.1.total_cmp(&b.1));
    let (n, dist) = hits.first()?;
    if hits.get(1).is_some_and(|(_, d)| d - dist < 0.01) {
        return None;
    }
    Some((o.id, *n))
}

impl Editor {
    fn selected_callout(&self) -> Option<&Object> {
        let o = self.book.documents[self.doc].sheets[self.index]
            .items
            .get(self.selected?)?;
        (o.kind == Kind::Balloon && self.group.ids.len() <= 1 && !self.gesture()).then_some(o)
    }
    fn removable(&self) -> Option<usize> {
        let o = self.selected_callout()?;
        let (id, n) = self.branch?;
        (id == o.id && o.anchors.len() > 1 && n < o.anchors.len()).then_some(n)
    }
    pub(super) fn change_source(&mut self, delete: bool) {
        if let Some(o) = self.selected_callout() {
            if delete {
                if let Some(n) = self.removable() {
                    self.book.documents[self.doc].sheets[self.index].items[self.selected.unwrap()]
                        .remove_source(n);
                    self.branch = None;
                }
            } else {
                self.pick = Some((o.id, o.anchors.len()));
            }
        }
    }
    pub(super) fn source_commands(&mut self, ui: &mut Ui) {
        if self.selected_callout().is_none() {
            return;
        }
        for (delete, label, key) in [
            (false, "Add Source", "Space"),
            (true, "Delete Source", "Shift+Delete"),
        ] {
            if ui
                .add_enabled(
                    !delete || self.removable().is_some(),
                    egui::Button::new(label).shortcut_text(key),
                )
                .clicked()
            {
                self.change_source(delete);
                ui.close();
            }
        }
    }
}

#[test]
fn hit_selects_only_a_distinct_source_not_the_elbow_or_tag() {
    let mut o = Object::new(Kind::Balloon, [60., 20.]);
    o.anchors = vec!["one".into(), "two".into()];
    let a = pubdoc::Annotation {
        lines: vec![
            [[0., 0.], [40., 20.]],
            [[0., 40.], [40., 20.]],
            [[40., 20.], [50., 20.]],
        ],
        bounds: [[50., 10.], [70., 30.]],
        ..Default::default()
    };
    let screen = |[x, y]: [f64; 2]| egui::pos2(x as f32, y as f32);
    let hit = |p| branch(&o, &a, screen(p), screen);
    assert_eq!(hit([10., 5.]), Some((o.id, 0)));
    assert_eq!(hit([10., 35.]), Some((o.id, 1)));
    for p in [[60., 20.], [40., 20.], [45., 20.], [80., 80.]] {
        assert_eq!(hit(p), None);
    }
}

#[test]
fn revision_legacy_missing_branch_does_not_shift_hit_highlight_or_delete() {
    let screen = |[x, y]: [f64; 2]| egui::pos2(x as f32, y as f32);
    for count in [2, 3] {
        let mut o = Object::new(Kind::Balloon, [80., 40.]);
        o.anchors = vec!["missing".into(), "first".into(), "second".into()];
        o.anchors.truncate(count);
        let handles = [None, Some([10., 10.]), Some([10., 70.])][..count].to_vec();
        let a = pubdoc::Annotation {
            unresolved: true,
            lines: handles.iter().flatten().map(|p| [*p, o.at]).collect(),
            handles,
            ..Default::default()
        };
        assert_eq!(leader(&o, &a, 0), None);
        for n in 1..count {
            let expected = a.lines[n - 1];
            let (id, index) = branch(&o, &a, screen(expected[0]), screen).unwrap();
            assert_eq!((id, index), (o.id, n));
            assert_eq!(leader(&o, &a, index), Some(expected));
            let mut copy = o.clone();
            copy.remove_source(index);
            assert_eq!(copy.anchors[0], "missing");
            assert!(!copy.anchors.contains(&o.anchors[n]));
        }
        o.kind = Kind::Horizontal;
        assert_eq!(leader(&o, &a, 1), None);
    }
}
