use super::*;
use charts::tick;
use egui::{Align2, FontId, Key, pos2, vec2};
const BASE: [f64; 4] = [0., 0., 1., 1.];
const INK: Color32 = Color32::from_gray(223);
const BG: Color32 = Color32::from_gray(59);
const ACCENT: Color32 = Color32::from_rgb(101, 204, 251);
#[derive(Clone, Copy)]
pub(super) enum Navigation {
    Zoom(f64),
    Pan(f64),
    Edge(bool),
    Scroll(f32),
    Reveal(u16),
}
pub(super) struct Drag(u16, Pos2);
struct TabDrag(usize);
struct PlotDrag(u16);
struct WaveDrag;
fn params(d: &Series) -> String {
    d.varied
        .iter()
        .map(|(k, v)| format!("{k} = {v:.5e}"))
        .collect::<Vec<_>>()
        .join(", ")
}
fn label(d: &Series) -> String {
    let name = &d.wave.name;
    if d.varied.is_empty() {
        name.clone()
    } else {
        format!("{name}.{}", d.pass)
    }
}
impl Editor {
    pub(super) fn keys(&mut self, ui: &egui::Ui) {
        let count = self.doc.charts.len();
        if count == 0 {
            return;
        }
        for (key, m) in ui.input(|i| {
            i.events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::Key {
                        pressed: true,
                        key,
                        modifiers,
                        ..
                    } => Some((*key, *modifiers)),
                    _ => None,
                })
                .collect::<Vec<_>>()
        }) {
            let c = &mut self.doc.charts[self.doc.active];
            match key {
                Key::Plus | Key::Minus if !m.ctrl && !m.alt => {
                    self.switch(
                        (self.doc.active + if key == Key::Plus { 1 } else { count - 1 }) % count,
                    );
                }
                Key::PageDown if m.ctrl => {
                    c.view.zoom.clear();
                    self.changed_during_run |= self.running;
                    self.dirty = true
                }
                Key::PageUp | Key::PageDown => {
                    self.navigation = Some(Navigation::Zoom(if key == Key::PageUp {
                        0.7
                    } else {
                        1. / 0.7
                    }))
                }
                Key::ArrowLeft | Key::ArrowRight => {
                    let right = key == Key::ArrowRight;
                    let direction = if right { 1. } else { -1. };
                    self.navigation = Some(if m.ctrl {
                        Navigation::Edge(right)
                    } else {
                        Navigation::Pan(direction * if m.shift { 1. } else { 0.1 })
                    });
                }
                Key::ArrowDown | Key::ArrowUp => {
                    let down = key == Key::ArrowDown;
                    if let Some(&i) = c.view.selected.first() {
                        let k = if m.ctrl {
                            if down { c.lines.len() - 1 } else { 0 }
                        } else {
                            let step = if m.shift { 5 } else { 1 };
                            if down {
                                (i + step).min(c.lines.len() - 1)
                            } else {
                                i.saturating_sub(step)
                            }
                        };
                        c.view.selected = [k].into();
                        c.view.active = c.lines[k].output.plot;
                        self.navigation = Some(Navigation::Reveal(c.view.active));
                        self.changed_during_run |= self.running;
                        self.dirty = true;
                    } else {
                        let step = if m.ctrl {
                            1e6
                        } else if m.shift {
                            ui.ctx().content_rect().height() * 0.8
                        } else {
                            65.
                        };
                        self.navigation = Some(Navigation::Scroll(if down { -step } else { step }));
                    }
                }
                Key::End => {
                    self.data = None;
                    ui.ctx().request_repaint()
                }
                _ => (),
            }
        }
    }
    pub(super) fn workspace(&mut self, ui: &mut egui::Ui, wheel: &preferences::WheelBindings) {
        self.dialogs(ui.ctx());
        if let Err(e) = self.data_ready() {
            ui.label(format!("{e:#}"));
            return;
        }
        let data = self.data.as_ref().unwrap();
        let active = self.doc.active;
        let c = &self.doc.charts[active];
        let info = format!(
            "{} · {} · {} · {}",
            c.run.project,
            c.run.analysis().title(),
            c.run.date,
            c.run.solver
        );
        ui.vertical_centered(|ui| {
            ui.strong(&c.title).on_hover_text(&c.description);
            ui.horizontal_wrapped(|ui| {
                if !self.linked {
                    ui.colored_label(Color32::ORANGE, "Historical · unlinked");
                }
                ui.weak(info);
                let status = c.run.status();
                if c.run.failure.is_some() {
                    ui.colored_label(Color32::ORANGE, status);
                } else {
                    ui.weak(status);
                }
            });
        });
        if !self.message.is_empty() {
            ui.colored_label(Color32::ORANGE, &self.message);
        }
        if let Some(error) = c.errors.first() {
            ui.colored_label(Color32::ORANGE, error);
        }
        let c = &mut self.doc.charts[active];
        let initial = c.view.clone();
        let mut action = None;
        let height = (ui.available_height() - 107.).max(92.);
        if self.text {
            egui::ScrollArea::both()
                .max_height(height)
                .show(ui, |ui| text_results(ui, c, data));
        } else if data.is_empty() {
            ui.label("No plotted waves · Wave → Add Wave to recover captured sources or Tools → Text Results");
            if ui.button("Add Wave…").clicked() {
                action = Some(Action::Add)
            }
        } else {
            let mut options = Options {
                data,
                linked: self.linked,
                similar: self.doc.similar,
                mask: self.doc.mask,
                points: self.doc.points,
                overview: self.doc.visible == 0,
                action: &mut action,
                drag: &mut self.drag,
                nav: self.navigation.take(),
                wheel,
            };
            let plots = c.view.plots.clone();
            let visible = if options.overview {
                plots.len()
            } else {
                usize::from(self.doc.visible).min(plots.len())
            };
            let h = (height / visible as f32 - ui.spacing().item_spacing.y).max(114.);
            egui::ScrollArea::vertical()
                .id_salt(("plots", active))
                .scroll_source(egui::scroll_area::ScrollSource {
                    mouse_wheel: false,
                    ..Default::default()
                })
                .max_height(height)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let mut reveal = None;
                    for plot in plots {
                        let row = ui.push_id(plot, |ui| options.plot(ui, c, plot, h));
                        if matches!(options.nav,Some(Navigation::Reveal(id)) if id==plot) {
                            reveal = Some(row.response.rect);
                        }
                    }
                    // Apply only after all nested legend scrollers have
                    // finished. Otherwise a legend consumes the plot delta.
                    if let Some(rect) = reveal {
                        ui.scroll_to_rect(rect, None)
                    }
                    if let Some(Navigation::Scroll(delta)) = options.nav {
                        ui.scroll_with_delta(vec2(0., delta))
                    }
                });
        }
        if c.view != initial {
            self.changed_during_run |= self.running;
            self.dirty = true;
            c.edited = true
        }
        egui::ScrollArea::vertical()
            .id_salt("sim readings")
            .max_height(48.)
            .show(ui, |ui| {
                cursor_info(ui, c, data);
                if let Some(&i) = c.view.selected.first() {
                    ui.small(format!("{}   {}", label(&data[i]), params(&data[i])));
                }
            });
        ui.separator();
        let mut change = None;
        ui.horizontal_wrapped(|ui| {
            let width = (ui.available_width() - 178.).max(85.);
            egui::ScrollArea::horizontal()
                .max_width(width)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        for (i, c) in self.doc.charts.iter().enumerate() {
                            let r = ui.add(
                                egui::Button::new(&c.title)
                                    .selected(i == active)
                                    .sense(Sense::click_and_drag()),
                            );
                            r.dnd_set_drag_payload(TabDrag(i));
                            if r.clicked() {
                                change = Some(i)
                            }
                            if r.dnd_hover_payload::<TabDrag>().is_some() {
                                ui.painter().vline(
                                    r.rect.left(),
                                    r.rect.y_range(),
                                    Stroke::new(2., ACCENT),
                                );
                            }
                            if let Some(src) = r.dnd_release_payload::<TabDrag>() {
                                action = Some(Action::Tabs(src.0, i))
                            }
                        }
                    });
                });
            ui.menu_button("Mask Level", |ui| {
                if ui
                    .add(egui::Slider::new(&mut self.doc.mask, 0..=100).suffix("%"))
                    .changed()
                {
                    self.changed_during_run |= self.running;
                    self.dirty = true
                }
            });
            if ui.button("Clear").clicked() {
                action = Some(Action::Clear)
            }
        });
        if let Some(i) = change {
            self.switch(i)
        }
        if let Some(a) = action {
            self.execute(ui.ctx(), a)
        }
    }
}
fn read(s: &Series, x: f64) -> Option<f64> {
    if s.wave.x.len() == 1 {
        Some(s.wave.y[0])
    } else {
        s.wave.sample(x).ok()
    }
}
fn cursor_info(ui: &mut egui::Ui, c: &Chart, data: &[Series]) {
    ui.horizontal_wrapped(|ui| {
        ui.strong("Sim Data");
        for (i, slot) in c.view.cursors.iter().enumerate() {
            if let Some(m) = slot {
                let s = &data[m.line];
                if let Some(y) = read(s, m.x) {
                    ui.label(format!(
                        "{} · {}   {:.6e} {}   {:.6e} {}",
                        ["A", "B"][i],
                        label(s),
                        m.x,
                        s.wave.x_unit,
                        y,
                        s.wave.unit
                    ));
                }
            }
        }
        if let [Some(a), Some(b)] = c.view.cursors {
            let (u, v) = (&data[a.line], &data[b.line]);
            if u.wave.x_unit == v.wave.x_unit {
                ui.label(format!("B − A   ΔX {:.6e} {}", b.x - a.x, u.wave.x_unit));
            }
            if u.wave.compatible_y(&v.wave)
                && let (Some(ya), Some(yb)) = (read(u, a.x), read(v, b.x))
            {
                ui.label(format!("ΔY {:.6e} {}", yb - ya, u.wave.unit));
            }
        }
    });
}
fn text_results(ui: &mut egui::Ui, c: &Chart, data: &[Series]) {
    ui.label(&c.description);
    ui.label(c.run.status());
    ui.collapsing("Captured settings and numeric decks", |ui| {
        ui.monospace(serde_json::to_string_pretty(&c.run.setup).unwrap_or_default());
        for d in &c.run.decks {
            ui.monospace(d);
        }
    });
    for (i, p) in c.run.passes.iter().enumerate() {
        ui.strong(format!("{}{} · {:?}", c.run.prefix(), i + 1, p.varied));
        for m in &p.readings {
            ui.label(format!(
                "{} · {}..{} · {}",
                m.trace,
                m.minimum,
                m.maximum,
                if m.passed { "PASS" } else { "FAIL" }
            ));
        }
        for m in &p.comparisons {
            ui.label(format!(
                "{} · {} · {}",
                m.check.trace,
                m.simulated,
                if m.passed { "PASS" } else { "FAIL" }
            ));
        }
        let rows = c
            .lines
            .iter()
            .zip(data)
            .filter(|(l, _)| matches!(l.source,Origin::Raw(k,_)|Origin::Expression(k) if k==i))
            .collect::<Vec<_>>();
        if rows.iter().any(|(l, _)| !l.output.measurements.is_empty()) {
            let waves = rows.iter().map(|(_, d)| d.wave.clone()).collect::<Vec<_>>();
            for (line, series) in rows {
                for rule in line.output.measurements.iter().filter(|m| m.enabled) {
                    let r = rule.evaluate(&series.wave.name, &waves);
                    match r.reading {
                        Ok(v) => {
                            ui.label(format!(
                                "{} · {}   {:.8e} {}   {:?}",
                                r.source, r.name, v.value, v.unit, v.at
                            ));
                        }
                        Err(e) => {
                            ui.colored_label(Color32::ORANGE, format!("{} · {e}", r.name));
                        }
                    }
                }
            }
        }
    }
    for (i, s) in data.iter().enumerate() {
        let w = &s.wave;
        if matches!(c.lines[i].source, Origin::Imported(_)) {
            for m in c.lines[i].output.measurements.iter().filter(|m| m.enabled) {
                let r = m.evaluate(&w.name, std::slice::from_ref(w));
                match r.reading {
                    Ok(v) => {
                        ui.label(format!(
                            "{} · {}   {:.8e} {}",
                            w.name, r.name, v.value, v.unit
                        ));
                    }
                    Err(e) => {
                        ui.colored_label(Color32::ORANGE, format!("{} · {e}", r.name));
                    }
                }
            }
        }
        ui.collapsing(
            format!(
                "{} · {} samples · X [{}]   Y [{}]",
                label(s),
                w.x.len(),
                w.x_unit,
                w.unit
            ),
            |ui| {
                egui::ScrollArea::vertical().max_height(205.).show_rows(
                    ui,
                    15.,
                    w.x.len(),
                    |ui, range| {
                        for k in range {
                            ui.monospace(format!(
                                "{}   {}   {}",
                                w.x[k],
                                w.y[k],
                                s.phase.get(k).map_or(String::new(), |v| format!("{v}°"))
                            ));
                        }
                    },
                );
            },
        );
    }
}
struct Options<'a> {
    data: &'a [Series],
    linked: bool,
    similar: bool,
    mask: u8,
    points: bool,
    overview: bool,
    action: &'a mut Option<Action>,
    drag: &'a mut Option<Drag>,
    nav: Option<Navigation>,
    wheel: &'a preferences::WheelBindings,
}
fn select(ui: &egui::Ui, c: &mut Chart, i: usize) {
    if !ui.input(|i| i.modifiers.shift) {
        c.view.selected.clear();
    }
    if !c.view.selected.insert(i) {
        c.view.selected.remove(&i);
    }
    c.view.active = c.lines[i].output.plot;
}
fn bounds(mut a: f64, mut b: f64) -> (f64, f64) {
    if a == b {
        let pad = (a.abs() * 0.05).max(1e-12);
        a -= pad;
        b += pad
    }
    (a, b)
}
fn normalize((a, b): (f64, f64), x: f64) -> f64 {
    (x - a) / (b - a)
}
fn interpolate((a, b): (f64, f64), x: f64) -> f64 {
    (b - a).mul_add(x, a)
}
fn change(view: &mut sdf::View, id: u16, nav: Navigation, t: f64) {
    let [a, b, r, d] = view.zoom.get(&id).copied().unwrap_or(BASE);
    let w = r - a;
    let (x, width) = match nav {
        Navigation::Zoom(f) => (a + w * t * (1. - f), w * f),
        Navigation::Edge(end) => (if end { 1. - w } else { 0. }, w),
        Navigation::Pan(delta) => (a + w * delta, w),
        _ => return,
    };
    let width = width.clamp(1e-8, 1.);
    let x = x.clamp(0., 1. - width);
    view.zoom.insert(id, [x, b, x + width, d]);
}
impl Options<'_> {
    fn highlight(&self, c: &Chart, i: usize) -> bool {
        c.view.selected.contains(&i)
            || self.similar
                && !self.data[i].varied.is_empty()
                && c.view
                    .selected
                    .iter()
                    .any(|k| self.data[*k].varied == self.data[i].varied)
    }
    fn color(&self, c: &Chart, i: usize) -> Color32 {
        let [r, g, b] = c.lines[i].output.color;
        let color = Color32::from_rgb(r, g, b);
        if c.view.selected.is_empty() || self.highlight(c, i) {
            color
        } else {
            color.gamma_multiply(1. - f32::from(self.mask) * 0.009)
        }
    }
    fn plot(&mut self, ui: &mut egui::Ui, c: &mut Chart, id: u16, height: f32) {
        let indices = c
            .lines
            .iter()
            .enumerate()
            .filter_map(|(i, l)| (l.output.plot == id).then_some(i))
            .collect::<Vec<_>>();
        let (rect, all) =
            ui.allocate_exact_size(vec2(ui.available_width().max(174.), height), Sense::hover());
        let paint = ui.painter_at(rect);
        paint.rect_filled(rect, 0., BG);
        let label_width = (rect.width() * 0.22).clamp(73., 186.);
        let legend =
            Rect::from_min_max(pos2(rect.right() - label_width, rect.top() + 2.), rect.max);
        let area = Rect::from_min_max(
            rect.min + vec2((rect.width() * 0.15).clamp(42., 80.), 23.),
            rect.max - vec2(label_width + 10., 32.),
        );
        if area.width() <= 1. {
            return;
        }
        let r = ui.interact(area, all.id.with("graph"), Sense::click_and_drag());
        if r.clicked() || r.secondary_clicked() || r.drag_started() {
            c.view.active = id
        }
        if c.view.active == id {
            paint.text(
                pos2(rect.left() + 1., area.center().y),
                Align2::LEFT_CENTER,
                "▶",
                FontId::proportional(13.),
                INK,
            );
        }
        let pointer = ui.input(|i| i.pointer.hover_pos());
        let inside = ui.is_enabled()
            && ui.memory(|m| m.top_modal_layer().is_none())
            && pointer.is_some_and(|p| rect.contains(p) && ui.clip_rect().contains(p));
        if inside {
            let events = ui.input(|i| i.events.clone());
            for e in events {
                if let egui::Event::MouseWheel {
                    delta, modifiers, ..
                } = e
                {
                    let sign = if delta.y != 0. { delta.y } else { delta.x }.signum();
                    match self.wheel.chart_action(modifiers) {
                        Some(0) if !legend.contains(pointer.unwrap()) => {
                            self.nav = Some(Navigation::Scroll(sign * 58.))
                        }
                        Some(1) => self.nav = Some(Navigation::Pan(-0.1 * f64::from(sign))),
                        Some(2) => {
                            self.nav =
                                Some(Navigation::Zoom(if sign > 0. { 0.75 } else { 1. / 0.75 }))
                        }
                        _ => (),
                    }
                }
            }
        }
        if (inside || (c.view.active == id && pointer.is_none_or(|p| !ui.clip_rect().contains(p))))
            && !self.overview
            && let Some(nav @ (Navigation::Zoom(_) | Navigation::Pan(_) | Navigation::Edge(_))) =
                self.nav
        {
            self.nav = None;
            change(
                &mut c.view,
                id,
                nav,
                pointer.map_or(0.5, |p| {
                    f64::from(((p.x - area.left()) / area.width()).clamp(0., 1.))
                }),
            );
        }
        let [left, top, right, bottom] = if self.overview {
            BASE
        } else {
            c.view.zoom.get(&id).copied().unwrap_or(BASE)
        };
        let log = c.run.setup.spacing != sim::studies::Spacing::Linear
            && indices.iter().all(|&i| {
                let w = &self.data[i].wave;
                w.x_unit == "Hz" && w.x[0] > 0. && w.x[w.x.len() - 1] > 0.
            });
        let project = |x: f64| if log { x.log10() } else { x };
        let unproject = |x: f64| if log { 10f64.powf(x) } else { x };
        let mut axes = BTreeMap::new();
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for &i in &indices {
            let w = &self.data[i].wave;
            let axis = axes
                .entry(c.lines[i].output.axis)
                .or_insert((f64::INFINITY, f64::NEG_INFINITY));
            for &y in &w.y {
                axis.0 = axis.0.min(y);
                axis.1 = axis.1.max(y);
            }
            for &x in [w.x.first().unwrap(), w.x.last().unwrap()] {
                lo = lo.min(project(x));
                hi = hi.max(project(x));
            }
        }
        let active = indices
            .iter()
            .find(|i| c.view.selected.contains(i))
            .copied()
            .unwrap_or(indices[0]);
        let wave = &self.data[active].wave;
        if wave.x[0] > wave.x[wave.x.len() - 1] {
            std::mem::swap(&mut lo, &mut hi)
        }
        let xx = bounds(lo, hi);
        let x = (interpolate(xx, left), interpolate(xx, right));
        for range in axes.values_mut() {
            let yy = bounds(range.0, range.1);
            *range = (interpolate(yy, 1. - bottom), interpolate(yy, 1. - top))
        }
        let axis = c.lines[active].output.axis;
        let y = axes[&axis];
        let font = FontId::proportional(11.);
        let grid = Stroke::new(1., Color32::from_gray(86));
        let n = (area.width() / 90.).clamp(2., 10.) as usize;
        for k in 0..=n {
            let t = k as f64 / n as f64;
            let px = area.left() + area.width() * t as f32;
            paint.vline(px, area.y_range(), grid);
            paint.text(
                pos2(px, area.bottom() + 2.),
                Align2::CENTER_TOP,
                tick(unproject(interpolate(x, t))),
                font.clone(),
                INK,
            );
        }
        let n = (area.height() / 42.).clamp(2., 8.) as usize;
        for k in 0..=n {
            let t = k as f64 / n as f64;
            let py = area.bottom() - area.height() * t as f32;
            paint.hline(area.x_range(), py, grid);
            paint.text(
                pos2(area.left() - 5., py),
                Align2::RIGHT_CENTER,
                tick(interpolate(y, t)),
                font.clone(),
                INK,
            );
        }
        paint.text(
            pos2(area.left(), rect.top() + 3.),
            Align2::LEFT_TOP,
            format!("Plot {id} · Y{axis} [{}]", wave.unit),
            font.clone(),
            INK,
        );
        paint.text(
            pos2(area.center().x, rect.bottom()),
            Align2::CENTER_BOTTOM,
            format!("{} {}", wave.x_unit, if log { "(log)" } else { "" }),
            font.clone(),
            INK,
        );
        let pos = |i: usize, tx: f64, ty: f64| {
            pos2(
                area.left() + area.width() * normalize(x, project(tx)) as f32,
                area.bottom() - area.height() * normalize(axes[&c.lines[i].output.axis], ty) as f32,
            )
        };
        let clip = ui.painter_at(area);
        let mut nearest = None;
        let mut dist = 6.;
        for &i in &indices {
            let w = &self.data[i].wave;
            let color = self.color(c, i);
            let points =
                w.x.iter()
                    .zip(&w.y)
                    .map(|(&x, &y)| pos(i, x, y))
                    .collect::<Vec<_>>();
            if let Some(mouse) = pointer.filter(|p| area.contains(*p)) {
                for k in 0..points.len() {
                    let p = points[k];
                    let delta = points[(k + 1).min(points.len() - 1)] - p;
                    let t = ((mouse - p).dot(delta) / delta.length_sq().max(1e-10)).clamp(0., 1.);
                    let d = (p + delta * t).distance(mouse);
                    if d < dist {
                        dist = d;
                        nearest = Some(i)
                    }
                }
            }
            if self.points || points.len() == 1 {
                for p in &points {
                    clip.circle_filled(*p, 2.5, color);
                }
            }
            clip.add(egui::Shape::line(
                points,
                Stroke::new(if self.highlight(c, i) { 2.5 } else { 1.2 }, color),
            ));
        }
        for k in 0..2 {
            let Some(mut mark) = c.view.cursors[k] else {
                continue;
            };
            if !indices.contains(&mark.line) {
                continue;
            }
            let s = &self.data[mark.line];
            let Some(v) = read(s, mark.x) else { continue };
            let p = pos(mark.line, mark.x, v);
            let color = [ACCENT, Color32::LIGHT_RED][k];
            clip.vline(p.x, area.y_range(), Stroke::new(1., color));
            clip.hline(area.x_range(), p.y, Stroke::new(1., color));
            let tab = Rect::from_center_size(
                pos2(
                    p.x.clamp(area.left(), area.right()),
                    area.top() - 10. + k as f32 * 19.,
                ),
                vec2(18., 17.),
            );
            let hit = ui.interact(tab, r.id.with(k), Sense::click_and_drag());
            paint.rect_filled(tab, 2., color);
            paint.text(
                tab.center(),
                Align2::CENTER_CENTER,
                ["A", "B"][k],
                font.clone(),
                Color32::BLACK,
            );
            if hit.dragged()
                && let Some(mouse) = hit.interact_pointer_pos()
            {
                let t = f64::from(((mouse.x - area.left()) / area.width()).clamp(0., 1.));
                let a = s.wave.x[0];
                let b = *s.wave.x.last().unwrap();
                mark.x = unproject(interpolate(x, t)).clamp(a.min(b), a.max(b));
                c.view.cursors[k] = Some(mark);
            }
            hit.context_menu(|ui| {
                if ui.button("Cursor Off").clicked() {
                    *self.action = Some(Action::Off(k));
                    ui.close()
                }
            });
        }
        if let Some(i) = nearest
            && (r.clicked() || r.secondary_clicked())
        {
            select(ui, c, i)
        }
        let clicked = nearest.or_else(|| {
            c.view
                .selected
                .iter()
                .find(|i| indices.contains(i))
                .copied()
        });
        r.context_menu(|ui| commands::menu(ui, c, clicked, self.linked, self.action));
        if !self.overview {
            if r.drag_started()
                && let Some(start) = ui.input(|i| i.pointer.press_origin())
            {
                *self.drag = Some(Drag(id, start));
            }
            if let Some(Drag(origin, start)) = *self.drag
                && id == origin
                && let Some(end) = pointer
            {
                let zoom = Rect::from_two_pos(start, end).intersect(area);
                paint.rect_stroke(zoom, 0., Stroke::new(1., ACCENT), egui::StrokeKind::Inside);
                if r.drag_stopped() {
                    if zoom.width() > 5. && zoom.height() > 5. {
                        let x = |v: f32| {
                            left + (right - left) * f64::from((v - area.left()) / area.width())
                        };
                        let y = |v: f32| {
                            top + (bottom - top) * f64::from((v - area.top()) / area.height())
                        };
                        let z = [
                            x(zoom.left()),
                            y(zoom.top()),
                            x(zoom.right()),
                            y(zoom.bottom()),
                        ];
                        if z[2] - z[0] > 1e-8 && z[3] - z[1] > 1e-8 {
                            c.view.zoom.insert(id, z);
                        }
                    }
                    *self.drag = None;
                }
            }
        }
        let free = ui.interact(legend, all.id.with("plot drag"), Sense::click_and_drag());
        free.dnd_set_drag_payload(PlotDrag(id));
        if free.clicked() {
            c.view.active = id
        }
        let names = legend.shrink2(vec2(2., 0.));
        {
            let ui = &mut ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(names)
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            ui.set_clip_rect(names.intersect(ui.clip_rect()));
            egui::ScrollArea::vertical()
                .id_salt("names")
                .max_height(height - 32.)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for &i in &indices {
                        let s = &self.data[i];
                        let marked = self.highlight(c, i);
                        let text = egui::RichText::new(format!(
                            "{}{}",
                            if marked { "   " } else { "" },
                            label(s)
                        ))
                        .color(self.color(c, i))
                        .size(12.);
                        let name = ui
                            .add(
                                egui::Label::new(if marked { text.strong() } else { text })
                                    .truncate()
                                    .sense(Sense::click_and_drag()),
                            )
                            .on_hover_text(format!("{} · {} · {}", label(s), s.pass, params(s)));
                        if marked {
                            ui.painter().circle_filled(
                                pos2(name.rect.left() + 4., name.rect.center().y),
                                2.6,
                                self.color(c, i),
                            );
                        }
                        if name.clicked()
                            || ((name.secondary_clicked() || name.drag_started())
                                && !c.view.selected.contains(&i))
                        {
                            select(ui, c, i)
                        }
                        if name.double_clicked() {
                            *self.action = Some(Action::Edit(i))
                        }
                        name.dnd_set_drag_payload(WaveDrag);
                        name.context_menu(|ui| {
                            commands::menu(ui, c, Some(i), self.linked, self.action)
                        });
                    }
                });
        }
        if let Some(&i) = indices.iter().find(|&&i| self.highlight(c, i)) {
            let p = params(&self.data[i]);
            ui.painter_at(legend).text(
                legend.left_bottom(),
                Align2::LEFT_BOTTOM,
                p,
                font.clone(),
                self.color(c, i),
            );
        }
        if all.dnd_hover_payload::<WaveDrag>().is_some() {
            paint.rect_stroke(rect, 0., Stroke::new(2., ACCENT), egui::StrokeKind::Inside);
            paint.text(
                area.center(),
                Align2::CENTER_CENTER,
                "▶ Move waves here",
                font,
                ACCENT,
            );
            if all.dnd_release_payload::<WaveDrag>().is_some() {
                *self.action = Some(Action::Move(id))
            }
        }
        if let Some(payload) = all.dnd_hover_payload::<PlotDrag>() {
            let before = pointer.is_some_and(|p| p.y < rect.center().y);
            let target = if before {
                id
            } else {
                c.view
                    .plots
                    .iter()
                    .skip_while(|v| **v != id)
                    .nth(1)
                    .copied()
                    .unwrap_or(0)
            };
            paint.hline(
                rect.x_range(),
                if before {
                    rect.top() + 1.
                } else {
                    rect.bottom() - 1.
                },
                Stroke::new(3., ACCENT),
            );
            if all.dnd_release_payload::<PlotDrag>().is_some() && payload.0 != target {
                *self.action = Some(Action::Reorder(payload.0, target))
            }
        }
    }
}
