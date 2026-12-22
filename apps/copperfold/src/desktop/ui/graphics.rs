//! PCB image placement. Only positive, board-space geometry enters the project.
use super::*;
use crate::desktop::surface;
use anyhow::{Result, ensure};
use eda_model::pcb::{BoardGraphic, GraphicMaterial as Material};
use std::path::Path;

#[derive(Default)]
pub(super) struct Graphics {
    placing: bool,
    first: Option<Point>,
    dialog: Option<Dialog>,
    selected: Option<Id>,
    drag: Option<(Point, BoardGraphic)>,
}
impl Graphics {
    pub(super) fn busy(&self) -> bool {
        self.placing || self.dialog.is_some() || self.drag.is_some()
    }
}
struct Dialog {
    previous: Option<BoardGraphic>,
    draft: BoardGraphic,
    file: String,
    bounds: [Point; 2],
    dpi: u32,
    invert: bool,
    error: String,
}
fn bounds(g: &BoardGraphic) -> [Point; 2] {
    let mut lo = Point::new(i64::MAX, i64::MAX);
    let mut hi = Point::new(i64::MIN, i64::MIN);
    for p in g.triangles.iter().flatten() {
        lo.x = lo.x.min(p.x);
        lo.y = lo.y.min(p.y);
        hi.x = hi.x.max(p.x);
        hi.y = hi.y.max(p.y);
    }
    [lo, hi]
}
fn transform(g: &mut BoardGraphic, delta: Point, scale: f64, rotate: bool) {
    let [a, b] = bounds(g);
    let center = Point::new((a.x + b.x) / 2, (a.y + b.y) / 2);
    for p in g.triangles.iter_mut().flatten() {
        let x = ((p.x - center.x) as f64 * scale).round() as i64;
        let y = ((p.y - center.y) as f64 * scale).round() as i64;
        let (x, y) = if rotate { (-y, x) } else { (x, y) };
        *p = Point::new(center.x + delta.x + x, center.y + delta.y + y);
    }
}
fn raster(path: &Path, [a, b]: [Point; 2], dpi: u32, invert: bool) -> Result<Vec<[Point; 3]>> {
    use resvg::{tiny_skia, usvg};
    ensure!(
        path.metadata()?.len() <= 16 * 1024 * 1024,
        "Image exceeds 16 MiB"
    );
    let bytes = std::fs::read(path)?;
    let w = (a.x - b.x).abs() as f64;
    let h = (a.y - b.y).abs() as f64;
    let size = |x: f64, y: f64| {
        let scale = (w / x).min(h / y);
        let pixels = scale * dpi as f64 / (25.4 * NATIVE_PER_MM as f64);
        (
            scale,
            (x * pixels).round().max(1.) as u32,
            (y * pixels).round().max(1.) as u32,
        )
    };
    let (sx, sy, mask) = if path
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("svg"))
    {
        let mut options = usvg::Options::default();
        options.image_href_resolver.resolve_string = Box::new(|_, _| None);
        let tree = usvg::Tree::from_data(&bytes, &options)?;
        let (x, y) = (tree.size().width(), tree.size().height());
        let (scale, n, m) = size(x.into(), y.into());
        ensure!(n.max(m) <= 4096, "Reduce the DPI or placement size");
        let mut pix =
            tiny_skia::Pixmap::new(n, m).ok_or_else(|| anyhow::anyhow!("Invalid canvas"))?;
        resvg::render(
            &tree,
            tiny_skia::Transform::from_scale(n as f32 / x, m as f32 / y),
            &mut pix.as_mut(),
        );
        let pixels = pix
            .pixels()
            .iter()
            .map(|p| {
                let dark = (p.red() as u32 * 299 + p.green() as u32 * 587 + p.blue() as u32 * 114)
                    < 500 * p.alpha() as u32;
                p.alpha() >= 128 && dark != invert
            })
            .collect::<Vec<_>>();
        (scale * x as f64, scale * y as f64, (n, m, pixels))
    } else {
        let mut reader =
            image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format()?;
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(8192);
        limits.max_image_height = Some(8192);
        limits.max_alloc = Some(128 << 20);
        reader.limits(limits);
        let img = reader.decode()?;
        let (scale, n, m) = size(img.width().into(), img.height().into());
        ensure!(n.max(m) <= 4096, "Reduce the DPI or placement size");
        let gray = img
            .resize_exact(n, m, image::imageops::FilterType::Triangle)
            .to_luma_alpha8();
        let pixels = gray
            .pixels()
            .map(|p| p[1] >= 128 && (p[0] < 128) != invert)
            .collect();
        (
            scale * img.width() as f64,
            scale * img.height() as f64,
            (n, m, pixels),
        )
    };
    let (n, m, pixels) = mask;
    let point = |x: u32, y: u32| {
        Point::new(
            ((a.x + b.x) as f64 / 2. + (x as f64 / n as f64 - 0.5) * sx).round() as i64,
            ((a.y + b.y) as f64 / 2. + (0.5 - y as f64 / m as f64) * sy).round() as i64,
        )
    };
    // Merge equal runs on adjacent rows. Empty runs stay transparent.
    let mut runs = Vec::<(u32, u32, u32, u32)>::new();
    let mut above = HashMap::new();
    for y in 0..m {
        let mut row = HashMap::new();
        let mut x = 0;
        while x < n {
            let start = x;
            while x < n && pixels[(y * n + x) as usize] {
                x += 1;
            }
            if start < x {
                let i = *above.get(&(start, x)).unwrap_or(&runs.len());
                if i == runs.len() {
                    ensure!(
                        i < 16384,
                        "Too much detail. Reduce DPI or simplify the image"
                    );
                    runs.push((start, x, y, y + 1));
                } else {
                    runs[i].3 = y + 1;
                }
                row.insert((start, x), i);
            }
            x += 1;
        }
        above = row;
    }
    ensure!(
        !runs.is_empty(),
        "No visible pixels. Try Inverted Levels or a different file"
    );
    let mut triangles = vec![];
    for (l, r, t, b) in runs {
        let [a, b, c, d] = [point(l, t), point(l, b), point(r, b), point(r, t)];
        triangles.extend([[a, b, c], [a, c, d]]);
    }
    Ok(triangles)
}
fn paint(p: &egui::Painter, g: &BoardGraphic, screen: impl Fn(Point) -> Pos2, color: Color32) {
    let mut mesh = egui::Mesh::default();
    for t in &g.triangles {
        let i = mesh.vertices.len() as u32;
        for &v in t {
            mesh.colored_vertex(screen(v), color);
        }
        mesh.add_triangle(i, i + 1, i + 2);
    }
    p.add(mesh);
}
pub(super) fn draw(p: &egui::Painter, g: &BoardGraphic, v: &View, o: PcbViewOptions) {
    let side = if g.bottom {
        Layer::BottomCopper
    } else {
        Layer::TopCopper
    };
    if o.mode == LayerMode::Hide && o.active != side {
        return;
    }
    let base = match g.material {
        Material::Overlay => Color32::from_rgb(230, 170, 80),
        Material::Copper => {
            if !(if g.bottom { o.bottom } else { o.top }) {
                return;
            }
            o.net_color(side, None)
        }
        Material::SolderMask => Color32::from_rgba_unmultiplied(192, 88, 255, 160),
    };
    paint(p, g, |p| v.screen(p), o.color(side, base));
}
impl Dialog {
    fn rebuild(&mut self) {
        match raster(
            Path::new(self.file.trim()),
            self.bounds,
            self.dpi,
            self.invert,
        ) {
            Ok(v) => {
                self.draft.triangles = v;
                self.error.clear();
            }
            Err(e) => {
                self.draft.triangles.clear();
                self.error = e.to_string();
            }
        }
    }
    fn controls(&mut self, ui: &mut egui::Ui) {
        let new = self.previous.is_none();
        ui.heading(if new { "Import Image" } else { "PCB Graphic" });
        if new {
            ui.horizontal(|ui| {
                let response = ui.add(
                    egui::TextEdit::singleline(&mut self.file)
                        .hint_text("PNG, JPG, BMP or SVG path")
                        .desired_width(300.),
                );
                if response.changed() {
                    self.draft.triangles.clear();
                }
                if ui.button("Load").clicked() || (response.lost_focus() && !self.file.is_empty()) {
                    self.rebuild();
                }
                if ui.button("Browse…").clicked()
                    && let Some(path) = rfd::FileDialog::new()
                        .add_filter("PCB graphics", &["png", "jpg", "jpeg", "bmp", "svg"])
                        .pick_file()
                {
                    self.file = path.display().to_string();
                    self.rebuild();
                }
            });
            ui.horizontal(|ui| {
                let old = (self.dpi, self.invert);
                ui.label("Quality");
                for dpi in [150, 300, 600, 1200] {
                    ui.selectable_value(&mut self.dpi, dpi, format!("{dpi} dpi"));
                }
                ui.checkbox(&mut self.invert, "Inverted Levels");
                if old != (self.dpi, self.invert) && !self.file.is_empty() {
                    self.rebuild();
                }
            });
            ui.label("One union • SVG text should be converted to paths");
        }
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.draft.bottom, false, "Top");
            ui.selectable_value(&mut self.draft.bottom, true, "Bottom");
            ui.separator();
            for (m, label) in [
                (Material::Overlay, "Overlay"),
                (Material::Copper, "Copper"),
                (Material::SolderMask, "Solder mask opening"),
            ] {
                ui.selectable_value(&mut self.draft.material, m, label);
            }
        });
        if self.draft.material == Material::Copper {
            ui.label("No Net • Run DRC to check copper clearance.");
        }
        if !self.error.is_empty() {
            ui.colored_label(Color32::LIGHT_RED, &self.error);
        }
        if self.draft.triangles.is_empty() {
            return;
        }
        let [a, b] = bounds(&self.draft);
        let w = (b.x - a.x) as f32;
        let h = (b.y - a.y) as f32;
        let (r, _) = ui.allocate_exact_size(Vec2::new(410., 155.), egui::Sense::hover());
        ui.painter()
            .rect_filled(r, 2., Color32::from_rgb(13, 57, 47));
        let scale = (395. / w).min(140. / h);
        paint(
            ui.painter(),
            &self.draft,
            |p| {
                r.center()
                    + Vec2::new((p.x - a.x) as f32 - w / 2., h / 2. - (p.y - a.y) as f32) * scale
            },
            Color32::WHITE,
        );
        ui.horizontal(|ui| {
            ui.label(format!(
                "Ink bounds {:.3} × {:.3} mm",
                w / NATIVE_PER_MM,
                h / NATIVE_PER_MM
            ));
            if !new {
                let mut width = w / NATIVE_PER_MM;
                if ui
                    .add(
                        egui::DragValue::new(&mut width)
                            .range(0.01..=1000.)
                            .speed(0.1)
                            .prefix("Width ")
                            .suffix(" mm"),
                    )
                    .changed()
                {
                    transform(
                        &mut self.draft,
                        Point::default(),
                        (width * NATIVE_PER_MM / w) as f64,
                        false,
                    );
                }
                if ui.button("Rotate 90°").clicked() {
                    transform(&mut self.draft, Point::default(), 1., true);
                }
            }
        });
    }
}
impl DesktopApp {
    fn start_graphic(&mut self) {
        self.bar_tool(Tool::Select);
        self.selection.replace(None);
        self.graphics.placing = true;
        self.status = "Graphics · Click first corner · Esc to cancel".into();
    }
    pub(super) fn graphic_menu(&mut self, ui: &mut egui::Ui) {
        if ui.button("Graphics…    P, H").clicked() {
            self.start_graphic();
            ui.close();
        }
        if let Some(s) = &self.state
            && !s.pcb.board.graphics.is_empty()
        {
            let mut chosen = None;
            ui.menu_button("Edit Graphic", |ui| {
                for (i, g) in s.pcb.board.graphics.iter().enumerate() {
                    if ui
                        .button(format!(
                            "{} • {} {:?}",
                            i + 1,
                            if g.bottom { "Bottom" } else { "Top" },
                            g.material
                        ))
                        .clicked()
                    {
                        chosen = Some(g.clone());
                        ui.close();
                    }
                }
            });
            if let Some(g) = chosen {
                self.selection.replace(None);
                self.edit_graphic(g);
            }
        }
    }
    fn edit_graphic(&mut self, g: BoardGraphic) {
        self.graphics.selected = Some(g.id);
        self.graphics.dialog = Some(Dialog {
            previous: Some(g.clone()),
            bounds: bounds(&g),
            draft: g,
            file: String::new(),
            dpi: 300,
            invert: false,
            error: String::new(),
        });
    }
    pub(super) fn graphic_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.graphics.dialog.take() else {
            return;
        };
        let mut save = false;
        let mut delete = false;
        let mut copy = false;
        let modal = surface::dialog(ctx,"pcb_graphic").show(ctx, |ui| {
            d.controls(ui);
            ui.horizontal(|ui| {
                save = ui
                    .add_enabled(!d.draft.triangles.is_empty(), egui::Button::new("OK"))
                    .clicked();
                if let Some(previous)=&d.previous {
                    if previous.material!=d.draft.material || previous.bottom!=d.draft.bottom{
                        copy=ui.button("Copy to layer").on_hover_text("Keep the original and create an aligned, independent copy on the selected layer").clicked();
                    }
                    delete = ui.button("Delete").clicked();
                }
                if ui.button("Cancel").clicked() {
                    ui.close();
                }
            });
        });
        if copy {
            d.draft.id = Id::new_v4();
            save = true;
        }
        if save || delete {
            if self.execute_result(Command::SetBoardGraphic {
                previous: if copy { None } else { d.previous.clone() },
                graphic: save.then(|| d.draft.clone()),
            }) {
                self.graphics.selected = save.then_some(d.draft.id);
                self.status = if save {
                    "Graphic applied • Drag to move • Double-click to edit • Delete to remove"
                } else {
                    "Graphic removed"
                }
                .into();
                return;
            }
            d.error = self.status.clone();
        }
        if !modal.should_close() {
            self.graphics.dialog = Some(d);
        } else {
            self.status = "Graphic edit canceled".into();
        }
    }
    pub(super) fn graphic_keys(&mut self, ui: &mut egui::Ui) -> bool {
        if self.tab != Tab::Pcb
            || self.tool != Tool::Select
            || self.dragging
            || self.polygon_active()
        {
            return false;
        }
        if self.graphics.dialog.is_some() {
            return true;
        }
        if ui.ctx().egui_wants_keyboard_input() || egui::Popup::is_any_open(ui.ctx()) {
            return false;
        }
        let key = |k| ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, k));
        if self.graphics.placing || self.graphics.drag.is_some() || self.graphics.selected.is_some()
        {
            if key(egui::Key::Escape) {
                self.graphics = Default::default();
                self.status = "Select".into();
                return true;
            }
            if self.graphics.placing || self.graphics.drag.is_some() {
                return true;
            }
            if let Some(g) = self
                .state
                .as_ref()
                .and_then(|s| {
                    s.pcb
                        .board
                        .graphics
                        .iter()
                        .find(|g| Some(g.id) == self.graphics.selected)
                })
                .cloned()
            {
                if key(egui::Key::Delete) {
                    self.execute_result(Command::SetBoardGraphic {
                        previous: Some(g),
                        graphic: None,
                    });
                    self.graphics.selected = None;
                    return true;
                }
                if key(egui::Key::Enter) {
                    self.edit_graphic(g);
                    return true;
                }
            }
        }
        if self.place_accelerator {
            if key(egui::Key::P) {
                self.start_primitive(eda_model::primitive::Kind::Pad);
                return true;
            }
            if key(egui::Key::V) {
                self.start_primitive(eda_model::primitive::Kind::Via);
                return true;
            }
            if key(egui::Key::F) {
                self.start_fixed(eda_model::pcb::CopperKind::Fill);
                return true;
            }
            if key(egui::Key::R) {
                self.start_fixed(eda_model::pcb::CopperKind::Region);
                return true;
            }
            if key(egui::Key::H) {
                self.start_graphic();
                return true;
            }
            if ui.input(|i| {
                i.events.iter().any(|e| {
                    matches!(
                        e,
                        egui::Event::Key { pressed: true, .. }
                            | egui::Event::PointerButton { pressed: true, .. }
                    )
                })
            }) {
                self.place_accelerator = false;
            }
        }
        if key(egui::Key::P) {
            self.place_accelerator = true;
            self.status = "Place · P Pad · V Via · F Fill · R Solid Region · H Graphics".into();
            return true;
        }
        false
    }
    pub(super) fn graphic_canvas(
        &mut self,
        ui: &egui::Ui,
        r: &egui::Response,
        p: &egui::Painter,
        v: &View,
        s: &ProjectState,
    ) -> bool {
        if self.graphics.dialog.is_some() {
            return true;
        }
        if self.tool != Tool::Select || self.dragging || self.polygon_active() {
            return false;
        }
        let pointer = r.interact_pointer_pos().or_else(|| r.hover_pos());
        if self.graphics.placing {
            if r.secondary_clicked() {
                self.graphics = Default::default();
                self.status = "Placement canceled".into();
                return true;
            }
            if let Some(cursor) = pointer {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
                let b = v.native(cursor, self.grid);
                if let Some(a) = self.graphics.first {
                    p.rect_stroke(
                        Rect::from_two_pos(v.screen(a), v.screen(b)),
                        0.,
                        Stroke::new(1.5, Color32::YELLOW),
                        egui::StrokeKind::Outside,
                    );
                    if r.clicked() {
                        if a.x == b.x || a.y == b.y {
                            self.status = "Choose a nonzero width and height".into();
                            return true;
                        }
                        self.status = "Import Image · Choose a file and target layer".into();
                        self.graphics = Graphics {
                            dialog: Some(Dialog {
                                previous: None,
                                draft: BoardGraphic {
                                    id: Id::new_v4(),
                                    bottom: self.layer == Layer::BottomCopper,
                                    material: Material::Copper,
                                    triangles: vec![],
                                },
                                bounds: [a, b],
                                file: String::new(),
                                dpi: 300,
                                invert: false,
                                error: String::new(),
                            }),
                            ..Default::default()
                        };
                    }
                } else if r.clicked() {
                    self.graphics.first = Some(b);
                    self.status = "Graphics · Click opposite corner".into();
                }
            }
            return true;
        }
        let hit = |pos: Pos2| {
            let point = v.native(pos, 0.).into();
            s.pcb
                .board
                .graphics
                .iter()
                .rev()
                .find(|g| {
                    let side = if g.bottom {
                        Layer::BottomCopper
                    } else {
                        Layer::TopCopper
                    };
                    self.allows(g.id)
                        && (self.pcb_ui.mode != LayerMode::Hide || side == self.layer)
                        && (g.material != Material::Copper || self.layer_shown(side))
                        && g.triangles.iter().any(|t| {
                            eda_engine::geometry::inside_polygon(point, &t.map(Into::into))
                        })
                })
                .cloned()
        };
        let drag = r.drag_started_by(egui::PointerButton::Primary);
        if drag || r.clicked() {
            let pos = if drag {
                ui.input(|i| i.pointer.press_origin())
            } else {
                pointer
            };
            if let Some(pos) = pos
                && let Some(g) = hit(pos)
            {
                self.selection.replace(None);
                self.graphics.selected = Some(g.id);
                self.status =
                    "Graphic selected • Drag to move • Enter to edit • Delete to remove".into();
                if drag {
                    self.graphics.drag = Some((v.native(pos, self.grid), g));
                } else if r.double_clicked() {
                    self.edit_graphic(g);
                }
                return true;
            }
            self.graphics.selected = None;
        }
        if let Some((start, old)) = &self.graphics.drag {
            if let Some(cursor) = pointer.or_else(|| ui.input(|i| i.pointer.latest_pos())) {
                let at = v.native(cursor, self.grid);
                let mut g = old.clone();
                transform(
                    &mut g,
                    Point::new(at.x - start.x, at.y - start.y),
                    1.,
                    false,
                );
                paint(p, &g, |p| v.screen(p), Color32::YELLOW);
                if r.drag_stopped() {
                    if &g != old {
                        self.execute_result(Command::SetBoardGraphic {
                            previous: Some(old.clone()),
                            graphic: Some(g),
                        });
                    }
                    self.graphics.drag = None;
                }
            } else if r.drag_stopped() {
                self.graphics.drag = None;
            }
            return true;
        }
        if let Some(g) = s
            .pcb
            .board
            .graphics
            .iter()
            .find(|g| Some(g.id) == self.graphics.selected)
        {
            let [a, b] = bounds(g);
            p.rect_stroke(
                Rect::from_two_pos(v.screen(a), v.screen(b)).expand(3.),
                0.,
                Stroke::new(1., Color32::YELLOW),
                egui::StrokeKind::Outside,
            );
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn formats_fit_reverse_corners_and_preserve_transparency() {
        let d = tempfile::tempdir().unwrap();
        let rect = [Point::new(4_000_000, 4_000_000), Point::default()];
        let path = d.path().join("mark.svg");
        std::fs::write(&path,r#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="50"><rect width="100" height="50"/></svg>"#).unwrap();
        let mut mark = BoardGraphic {
            id: Id::new_v4(),
            bottom: false,
            material: Material::Overlay,
            triangles: raster(&path, rect, 300, false).unwrap(),
        };
        assert_eq!(mark.triangles.len(), 2);
        assert_eq!(
            bounds(&mark),
            [Point::new(0, 1_000_000), Point::new(4_000_000, 3_000_000)]
        );
        assert!(raster(&path, rect, 300, true).is_err());
        transform(&mut mark, Point::new(100, 0), 1., true);
        assert_eq!(bounds(&mark)[0], Point::new(1_000_100, 0));
        for ext in ["png", "bmp", "jpg"] {
            let path = d.path().join(format!("mark.{ext}"));
            let img = image::RgbImage::from_fn(100, 50, |x, _| {
                image::Rgb([if x < 50 { 0 } else { 255 }; 3])
            });
            img.save(&path).unwrap();
            for inverted in [true, false] {
                let t = raster(&path, rect, 300, inverted).unwrap();
                assert!(t.iter().flatten().all(|p| if inverted {
                    p.x >= 1_950_000
                } else {
                    p.x <= 2_050_000
                }));
            }
        }
        let path = d.path().join("transparent.png");
        image::RgbaImage::new(16, 16).save(&path).unwrap();
        for inverted in [true, false] {
            assert!(raster(&path, rect, 300, inverted).is_err());
        }
    }
}
