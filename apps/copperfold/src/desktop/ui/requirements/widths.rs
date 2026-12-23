//! Shared source view for a net in the main list and under any expanded class.
use super::*;

const LABELS: [&str; 3] = ["Min", "Preferred", "Max"];
const INVALID: Color32 = Color32::from_rgb(255, 100, 95);

pub(super) struct WidthRow {
    id: Id,
    name: String,
    storage: [Id; 3],
    own: [Option<i64>; 3],
    fallback: [Option<(i64, String)>; 3],
    board: Option<Id>,
    error: Option<String>,
}

impl WidthRow {
    pub(super) fn new(
        s: &ProjectState,
        rows: &[Constraint],
        id: Id,
        name: &str,
        class: Option<&Group>,
    ) -> Self {
        let project = id == s.manifest.id;
        let net = !project && class.is_none();
        let board = net
            .then(|| s.pcb.nets.iter().find(|n| n.name == name).map(|n| n.id))
            .flatten();
        let defaults = WIDTH.map(|key| {
            rows.iter()
                .find(|c| c.scope_kind == "project" && c.rule_id == key)
                .and_then(req::number)
        });
        let mut storage = [id; 3];
        let mut own = if project {
            defaults
        } else {
            class.map_or([None; 3], |g| g.width)
        };
        let mut fallback = std::array::from_fn(|i| {
            if i == 0 {
                let min = req::inherited_minimum(
                    s,
                    if net { name } else { "" },
                    if project { None } else { defaults[0] },
                );
                let source = if !project && defaults[0] == Some(min) {
                    "All Nets"
                } else {
                    "default"
                };
                Some((min, source.into()))
            } else if project {
                None
            } else {
                defaults[i].map(|v| (v, "All Nets".into()))
            }
        });
        let mut error = None;
        if net {
            if let Some(g) = rows
                .iter()
                .find(|c| c.scope_kind == "source_net" && c.scope_id == id)
                .and_then(req::group)
            {
                own = g.width;
            }
            for (i, key) in WIDTH.into_iter().enumerate() {
                if let Some(c) = rows.iter().find(|c| {
                    c.scope_kind == "net" && Some(c.scope_id) == board && c.rule_id == key
                }) {
                    own[i] = req::number(c);
                    storage[i] = c.scope_id;
                }
            }
            match req::scoped(rows, id) {
                Ok(cells) => {
                    for (i, cell) in cells.into_iter().enumerate() {
                        if own[i].is_none() && cell.is_some() {
                            fallback[i] = cell
                        }
                    }
                }
                Err(e) => error = Some(e),
            }
        }
        let mut row = Self {
            id,
            name: name.into(),
            storage,
            own,
            fallback,
            board,
            error,
        };
        let values = row.values();
        if values.into_iter().flatten().any(|v| v <= 0) || !values.into_iter().flatten().is_sorted()
        {
            row.error = Some("Use positive widths with Min ≤ Preferred ≤ Max".into());
        }
        row
    }
    pub(super) fn name(&self) -> &str {
        &self.name
    }
    fn values(&self) -> [Option<i64>; 3] {
        std::array::from_fn(|i| self.own[i].or_else(|| self.fallback[i].as_ref().map(|v| v.0)))
    }
    pub(super) fn cells(&self, ui: &mut egui::Ui, source: &mut Source) {
        for (i, key) in WIDTH.into_iter().enumerate() {
            source.cell(
                ui,
                self.storage[i],
                key,
                self.own[i],
                self.fallback[i].clone(),
                Some((self.id, self.error.is_some())),
            );
        }
    }
    pub(super) fn detail(&self, ui: &mut egui::Ui, s: &ProjectState, source: &mut Source) {
        let mm = source.mm;
        let show = |v: Option<i64>| v.map_or("—".into(), |n| length(n, mm));
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            ui.strong(format!(
                "{} · Width ({})",
                self.name,
                if mm { "mm" } else { "mil" }
            ));
            if let Some(error) = &self.error {
                ui.colored_label(INVALID, error);
            }
        });
        egui::ScrollArea::both()
            .id_salt("source width details")
            .show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(280.);
                        egui::Grid::new("width detail")
                            .min_col_width(86.)
                            .show(ui, |ui| {
                                for label in LABELS {
                                    ui.strong(label);
                                }
                                ui.end_row();
                                self.cells(ui, source);
                                ui.end_row();
                            });
                        let (rect, _) =
                            ui.allocate_exact_size(egui::vec2(278., 42.), egui::Sense::hover());
                        for (i, h) in [9., 21., 37.].into_iter().enumerate() {
                            let center = rect.left_center() + egui::vec2(46. + 92. * i as f32, 0.);
                            ui.painter().rect_filled(
                                egui::Rect::from_center_size(center, egui::vec2(92., h)),
                                0.,
                                Color32::from_rgb(230, 184, 60),
                            );
                        }
                    });
                    egui::Grid::new("source width layers")
                        .striped(true)
                        .min_col_width(58.)
                        .show(ui, |ui| {
                            ui.strong("Source layer");
                            for label in LABELS {
                                ui.strong(label);
                            }
                            ui.end_row();
                            for layer in s.pcb.board.layers() {
                                ui.horizontal(|ui| {
                                    let (rect, _) = ui.allocate_exact_size(
                                        egui::vec2(9., 9.),
                                        egui::Sense::hover(),
                                    );
                                    ui.painter().rect_filled(rect, 1., pcb_copper_color(layer));
                                    ui.label(s.pcb.board.title(layer));
                                });
                                for value in self.values() {
                                    if self.error.is_some() {
                                        ui.colored_label(INVALID, show(value));
                                    } else {
                                        ui.label(show(value));
                                    }
                                }
                                ui.end_row();
                            }
                            if let Some(id) = self.board {
                                let base = eda_engine::checks::constraints(s);
                                ui.strong("Applied PCB")
                                    .on_hover_text("Transferred widths before local PCB overrides");
                                for value in eda_engine::checks::applied_widths(s, id, &base) {
                                    ui.label(show(value));
                                }
                                ui.end_row();
                            }
                        });
                });
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn member_override_equal_to_class_survives_changes_until_cleared() {
        let mut s = eda_engine::fixture::power_io();
        s.manifest.set_workflow(true);
        let nets = req::nets(&s);
        let member = |name: &str| *nets.iter().find(|(_, n)| *n == name).unwrap().0;
        let vin = member("VIN12");
        let gnd = member("GND");
        let class = Id::new_v4();
        let mm = |v: &str| parse_length(v, Unit::Millimeter).unwrap();
        let group = Group {
            name: "Power".into(),
            nets: vec![vin, gnd],
            width: ["0.25", "0.50", "0.50"].map(|v| Some(mm(v))),
        };
        let mut d = Draft::default();
        d.load(vec![group.row(class, false)], 1, nets);
        let mut source = Source {
            page: 1,
            mm: true,
            defaults: true,
            ..Default::default()
        };
        let set = |source: &mut Source,
                   d: &mut Draft<Vec<Constraint>>,
                   id,
                   key: usize,
                   initial: &str,
                   text: &str| {
            let before = d.value.clone();
            source.active = Some((id, WIDTH[key].into()));
            source.edit = Some(Cell {
                scope: id,
                rule: WIDTH[key].into(),
                initial: initial.into(),
                text: text.into(),
                mm: true,
                focus: false,
                error: String::new(),
                history: None,
            });
            assert!(source.commit(&mut d.value, s.manifest.id, &d.nets));
            d.edit(before);
        };
        set(&mut source, &mut d, vin, 1, "", "0.5");
        set(&mut source, &mut d, class, 1, "0.5", "0.45");
        set(&mut source, &mut d, vin, 0, "", "0.30");
        let row =
            |d: &Draft<Vec<Constraint>>, id| WidthRow::new(&s, &d.value, id, &d.nets[&id], None);
        assert_eq!(
            row(&d, vin).values(),
            ["0.30", "0.50", "0.50"].map(|v| Some(mm(v)))
        );
        assert_eq!(row(&d, gnd).values()[1], Some(mm("0.45")));
        set(&mut source, &mut d, vin, 1, "0.5", "0.51");
        assert!(row(&d, vin).error.is_some());
        assert!(req::replace(&mut s.clone(), d.value.clone()).is_err());
        d.history(false);
        assert!(row(&d, vin).error.is_none());
        d.history(true);
        assert!(row(&d, vin).error.is_some());
        set(&mut source, &mut d, vin, 1, "0.51", "");
        assert_eq!(row(&d, vin).own, [Some(mm("0.30")), None, None]);
        assert_eq!(row(&d, vin).values()[1], Some(mm("0.45")));
        req::replace(&mut s.clone(), d.value).unwrap();
    }
}
