use super::*;
impl NetNavigator {
    pub(in crate::desktop::ui) fn consume_focus(&mut self, tab: Tab, p: Point) -> bool {
        self.panel.focus.take() == Some((tab, p))
    }
}
impl DesktopApp {
    pub(in crate::desktop::ui) fn navigation_highlighted(&self) -> bool {
        !self.sch_nets.panel.highlighted.is_empty()
    }
    pub(in crate::desktop::ui) fn paint_board_navigation(
        &self,
        p: &egui::Painter,
        v: &View,
        state: &ProjectState,
    ) {
        let Some((id, at)) = self
            .sch_nets
            .panel
            .board
            .filter(|_| self.revision == self.sch_nets.revision)
        else {
            return;
        };
        if let Some(net) = state
            .pcb
            .nets
            .iter()
            .find(|n| n.member_pad_ids.contains(&id))
        {
            for track in state.pcb.tracks.iter().filter(|t| t.net_id == net.id) {
                p.add(egui::Shape::line(
                    track.vertices.iter().map(|&q| v.screen(q)).collect(),
                    (3., Color32::LIGHT_RED),
                ));
            }
        }
        p.circle_stroke(v.screen(at), 13., (3., Color32::CYAN));
    }
    pub(in crate::desktop::ui) fn paint_navigation(
        &self,
        p: &egui::Painter,
        v: &View,
        s: &ProjectState,
    ) {
        let nav = &self.sch_nets;
        if nav.revision != self.revision || nav.panel.highlighted.is_empty() {
            return;
        }
        let Some(sheet) = s.schematic.sheets.first() else {
            return;
        };
        let m = &nav.model;
        let h = &self.preferences.highlight;
        let channel = if self.tab == sheet.file.map_or(Tab::Schematic, |f| Tab::Child(f.0)) {
            self.documents.hierarchy.compiled
        } else {
            None
        };
        let here = |k: Key| {
            m.sites.get(&k.base()).is_some_and(|site| {
                site.page == sheet.id
                    && (site.instance == channel
                        || channel.is_none()
                            && k.base()
                                == match k.base() {
                                    Key::Part(_) => Key::Part(site.source),
                                    Key::Pin(_, pin) => Key::Pin(site.source, pin),
                                    Key::Drawing(_) => Key::Drawing(site.source),
                                    _ => k.base(),
                                })
            })
        };
        let mut visible = HashSet::new();
        let mut edges = vec![];
        for &k in &nav.panel.highlighted {
            if matches!(k, Key::Document(..)) {
                continue;
            }
            let component = matches!(k, Key::Part(_));
            let related = if matches!(k, Key::Net(..) | Key::Bus(_) | Key::Pin(..)) {
                m.related(k)
            } else {
                vec![k.base()]
            };
            visible.extend(related.into_iter().filter(|&x| here(x)));
            if !h.graph {
                continue;
            }
            let color = if component {
                Color32::from_rgb(24, 165, 65)
            } else {
                Color32::from_rgb(227, 52, 42)
            };
            let starts = if let Key::Part(id) = k {
                m.pins.get(&id).cloned().unwrap_or_default()
            } else {
                vec![k.base()]
            };
            for a in starts {
                let Some(&i) = m.group.get(&a) else { continue };
                let points = &m.members[i];
                if component
                    && !h.power
                    && (points.iter().any(|key| m.sites[key].power)
                        || nav.nets[i].pins.iter().any(|p| {
                            matches!(
                                p.electrical_type,
                                eda_model::ElectricalType::PowerInput
                                    | eda_model::ElectricalType::PowerOutput
                            )
                        }))
                {
                    continue;
                }
                let mut origin = here(a).then_some(a);
                for &b in points {
                    if !here(b) || !(matches!(b, Key::Pin(..)) || h.power && m.sites[&b].power) {
                        continue;
                    }
                    visible.insert(b);
                    let start = *origin.get_or_insert(b);
                    if b == start {
                        continue;
                    }
                    let solid = m
                        .islands
                        .get(&start)
                        .is_some_and(|i| Some(i) == m.islands.get(&b));
                    let loc = |k| v.screen(m.sites[&k].at);
                    edges.push(([loc(start), loc(b)], color, solid));
                }
            }
        }
        if visible.is_empty() {
            return;
        }
        if h.dim {
            p.rect_filled(
                v.rect,
                0.,
                Color32::from_white_alpha((h.opacity as f32 * 2.55) as u8),
            );
        }
        for k in visible {
            if let Some(path) = m.paths.get(&k) {
                p.add(egui::Shape::line(
                    path.iter().map(|&at| v.screen(at)).collect(),
                    (3., Color32::from_rgb(20, 124, 204)),
                ));
            } else {
                p.circle_stroke(
                    v.screen(m.sites[&k].at),
                    if matches!(k, Key::Part(_)) { 14. } else { 5. },
                    (2., Color32::from_rgb(8, 180, 190)),
                );
            }
        }
        for (line, color, solid) in edges {
            if solid {
                p.line_segment(line, (1.8, color));
            } else if line[0].distance(line[1]) < 100_000. {
                p.extend(egui::Shape::dotted_line(&line, color, 4., 1.35))
            }
        }
    }
}
