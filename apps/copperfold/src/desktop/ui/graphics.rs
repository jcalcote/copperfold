//! PCB image placement. Only positive, board-space geometry enters the project.
use super::*;
use crate::desktop::surface;
use anyhow::{Result, ensure};
use eda_model::pcb::{BoardGraphic, GraphicMaterial as Material};
use std::path::Path;

#[derive(Default)]
pub(super) struct Graphics {
    placing: bool,
    resize: Option<Resize>,
    first: Option<Point>,
    dialog: Option<Dialog>,
    selected: Option<Id>,
    drag: Option<(Point, BoardGraphic)>,
}
impl Graphics {
    pub(super) fn busy(&self) -> bool {
        self.placing || self.resize.is_some() || self.dialog.is_some() || self.drag.is_some()
    }
}
const LOCKED_GRAPHIC: &str =
    "Graphic locked • Press Enter, clear Locked and click OK before editing";
const OUTER_LAYER_REQUIRED: &str =
    "Graphics require an outer layer. Select Top Layer or Bottom Layer and try again.";
fn graphic_target(layer: Layer) -> Option<(bool, Material)> {
    match layer {
        Layer::TopCopper => Some((false, Material::Copper)),
        Layer::BottomCopper => Some((true, Material::Copper)),
        Layer::TopSilkscreen => Some((false, Material::Overlay)),
        Layer::BottomSilkscreen => Some((true, Material::Overlay)),
        Layer::Inner(_) | Layer::Outline => None,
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
// usvg is deliberately tolerant of unsupported elements and broken paths.
// Reject those before rendering so a partial logo cannot be approved by mistake.
fn svg_tree(bytes: &[u8]) -> Result<resvg::usvg::Tree> {
    use resvg::usvg;
    let doc = usvg::roxmltree::Document::parse(std::str::from_utf8(bytes)?)?;
    for node in doc.descendants() {
        if let Some(pi) = node.pi() {
            ensure!(pi.target != "xml-stylesheet", "Unsupported SVG stylesheet");
        }
        if !node.is_element() {
            continue;
        }
        let tag = node.tag_name();
        ensure!(
            tag.namespace() == Some("http://www.w3.org/2000/svg")
                && matches!(
                    tag.name(),
                    "svg"
                        | "g"
                        | "path"
                        | "rect"
                        | "line"
                        | "polyline"
                        | "polygon"
                        | "circle"
                        | "ellipse"
                        | "title"
                        | "desc"
                        | "defs"
                        | "clipPath"
                ),
            "Unsupported SVG element <{}>. Convert artwork to paths",
            tag.name()
        );
        // Only pass presentation properties whose values we understand. A
        // renderer may otherwise ignore a declaration and use solid black.
        let presentation = |key: &str, value: &str| -> Result<()> {
            let supported = match key {
                "fill" | "stroke" => value == "none" || value.parse::<svgtypes::Color>().is_ok(),
                "stroke-width" => value.parse::<svgtypes::Length>()?.number >= 0.,
                "stroke-miterlimit" => {
                    value.parse::<f32>()?.is_finite() && value.parse::<f32>()? >= 1.
                }
                "stroke-linecap" => matches!(value, "butt" | "round" | "square"),
                "stroke-linejoin" => matches!(value, "round" | "bevel" | "miter"),
                "fill-rule" | "clip-rule" => matches!(value, "nonzero" | "evenodd"),
                "opacity" | "fill-opacity" | "stroke-opacity" => {
                    (0.0..=1.).contains(&value.parse::<f32>()?)
                }
                "visibility" => matches!(value, "visible" | "hidden"),
                "display" => matches!(value, "inline" | "none"),
                "clip-path" => {
                    value == "none"
                        || value
                            .strip_prefix("url(#")
                            .and_then(|s| s.strip_suffix(')'))
                            .is_some_and(|id| {
                                !id.is_empty()
                                    && doc.descendants().any(|n| {
                                        n.has_tag_name("clipPath") && n.attribute("id") == Some(id)
                                    })
                            })
                }
                _ => false,
            };
            ensure!(
                supported,
                "Unsupported SVG property {key}={value}. Convert artwork to paths"
            );
            Ok(())
        };
        for attr in node.attributes() {
            let value = attr.value().trim();
            ensure!(
                attr.namespace().is_none(),
                "Unsupported namespaced SVG attribute"
            );
            match attr.name() {
                "id" | "version" | "d" | "points" => (),
                "style" => {
                    for declaration in value.split(';').map(str::trim).filter(|s| !s.is_empty()) {
                        let (name, v) = declaration
                            .split_once(':')
                            .ok_or_else(|| anyhow::anyhow!("Invalid SVG style"))?;
                        presentation(name.trim(), v.trim())?;
                    }
                }
                "transform" => {
                    for t in svgtypes::TransformListParser::from(value) {
                        t?;
                    }
                }
                "viewBox" => {
                    value.parse::<svgtypes::ViewBox>()?;
                }
                "preserveAspectRatio" => {
                    value.parse::<svgtypes::AspectRatio>()?;
                }
                "x" | "y" | "cx" | "cy" | "x1" | "x2" | "y1" | "y2" | "width" | "height" | "r"
                | "rx" | "ry" => {
                    let length = value.parse::<svgtypes::Length>()?.number;
                    ensure!(
                        (length as f32).is_finite()
                            && (length >= 0.
                                || !matches!(attr.name(), "width" | "height" | "r" | "rx" | "ry")),
                        "Invalid SVG dimension"
                    );
                }
                name => presentation(name, value)?,
            }
        }
        if matches!(tag.name(), "polygon" | "polyline") {
            let points = node.attribute("points").unwrap_or_default().trim();
            let mut count = 0;
            for coordinate in svgtypes::NumberListParser::from(points) {
                ensure!((coordinate? as f32).is_finite(), "Invalid SVG point");
                count += 1;
            }
            ensure!(
                count >= if tag.name() == "polygon" { 6 } else { 4 }
                    && count % 2 == 0
                    && !points.ends_with(','),
                "Incomplete SVG points"
            );
        }
        if tag.name() == "path" {
            let data = node.attribute("d").unwrap_or_default();
            ensure!(!data.trim().is_empty(), "Missing SVG path data");
            for segment in svgtypes::PathParser::from(data) {
                segment?;
            }
        }
    }
    let mut options = usvg::Options::default();
    options.image_href_resolver.resolve_string = Box::new(|_, _| None);
    options.image_href_resolver.resolve_data = Box::new(|_, _, _| None);
    Ok(usvg::Tree::from_xmltree(&doc, &options)?)
}
fn raster(path: &Path, [a, b]: [Point; 2], dpi: u32, invert: bool) -> Result<Vec<[Point; 3]>> {
    use resvg::tiny_skia;
    use std::io::Read;
    const LIMIT: u64 = 16 * 1024 * 1024;
    ensure!(a.x != b.x && a.y != b.y, "Empty image bounds");
    ensure!(path.is_file(), "Choose a local image file");
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(LIMIT + 1)
        .read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 <= LIMIT, "Image exceeds 16 MiB");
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
        let tree = svg_tree(&bytes)?;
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
        ensure!(a.x != c.x && a.y != c.y, "Artwork below board resolution");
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
    fn browse(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("PCB graphics", &["png", "jpg", "jpeg", "bmp", "svg"])
            .pick_file()
        {
            self.file = path.display().to_string();
            self.rebuild();
        }
    }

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
        ui.horizontal(|ui| {
            ui.heading(if new { "Import Image" } else { "PCB Graphic" });
            if !new {
                ui.checkbox(&mut self.draft.locked, "Locked");
            }
        });
        let locked = self.previous.as_ref().is_some_and(|g| g.locked);
        if locked {
            ui.label("Clear Locked and click OK before editing.");
        }
        if new {
            ui.horizontal(|ui| {
                let response = ui.add(
                    egui::TextEdit::singleline(&mut self.file)
                        .hint_text("PNG, JPG, BMP or SVG path")
                        .desired_width(300.),
                );
                if response.changed() {
                    self.draft.triangles.clear();
                    self.error.clear();
                }
                if ui.button("Load").clicked() || (response.lost_focus() && !self.file.is_empty()) {
                    self.rebuild();
                }
                if ui.button("Browse…").clicked() {
                    self.browse();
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
            ui.label("Compose as Union (fixed) • Convert SVG text to paths");
        }
        ui.add_enabled_ui(!locked, |ui| {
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
            })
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
            if !new && !locked {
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
    fn graphic_hit(&self, s: &ProjectState, v: &View, pos: Pos2) -> Option<BoardGraphic> {
        let point = v.native(pos, 0.).into();
        s.pcb
            .board
            .graphics
            .iter()
            .filter(|g| {
                let side = if g.bottom {
                    Layer::BottomCopper
                } else {
                    Layer::TopCopper
                };
                self.allows(g.id)
                    && (self.pcb_ui.mode == LayerMode::Normal || side == self.layer)
                    && (g.material != Material::Copper || self.layer_shown(side))
                    && g.triangles
                        .iter()
                        .any(|t| eda_engine::geometry::inside_polygon(point, &t.map(Into::into)))
            })
            .max_by_key(|g| {
                (
                    g.bottom == (self.layer == Layer::BottomCopper),
                    Some(g.id) == self.graphics.selected,
                )
            })
            .cloned()
    }

    fn start_graphic(&mut self) {
        self.bar_tool(Tool::Select);
        if graphic_target(self.layer).is_none() {
            self.status = OUTER_LAYER_REQUIRED.into();
            return;
        }
        self.selection.replace(None);
        self.graphics.placing = true;
        self.status = "Graphics · Click or Enter at first corner · Esc to cancel".into();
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
                if let Some(previous)=&d.previous && !previous.locked {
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
                self.status = if save && d.draft.locked {
                    LOCKED_GRAPHIC
                } else if save {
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
        if self.graphics.busy() || self.graphics.selected.is_some() {
            if key(egui::Key::Escape) {
                self.graphics = Default::default();
                self.status = "Select".into();
                return true;
            }
            if self.graphics.busy() {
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
                    if g.locked {
                        self.status = LOCKED_GRAPHIC.into();
                        return true;
                    }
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
        if self.graphics.resize.is_some() {
            self.resize_canvas(ui, r, p, v, s);
            return true;
        }
        if self.graphics.placing {
            // The layer can change between the two corners.
            let Some((bottom, material)) = graphic_target(self.layer) else {
                self.graphics = Default::default();
                self.status = OUTER_LAYER_REQUIRED.into();
                return true;
            };
            if r.secondary_clicked() {
                self.graphics = Default::default();
                self.status = "Placement canceled".into();
                return true;
            }
            if let Some(cursor) = pointer {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
                let accept = r.clicked()
                    || ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
                let b = v.native(cursor, self.grid);
                if let Some(a) = self.graphics.first {
                    p.rect_stroke(
                        Rect::from_two_pos(v.screen(a), v.screen(b)),
                        0.,
                        Stroke::new(1.5, Color32::YELLOW),
                        egui::StrokeKind::Outside,
                    );
                    if accept {
                        if a.x == b.x || a.y == b.y {
                            self.status = "Choose a nonzero width and height".into();
                            return true;
                        }
                        self.status = "Import Image · Choose a file and target layer".into();
                        self.graphics = Graphics {
                            dialog: Some(Dialog {
                                previous: None,
                                draft: BoardGraphic {
                                    locked: false,
                                    id: Id::new_v4(),
                                    bottom,
                                    material,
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
                        if let Some(d) = &mut self.graphics.dialog {
                            d.browse();
                        }
                    }
                } else if accept {
                    self.graphics.first = Some(b);
                    self.status = "Graphics · Click or Enter at opposite corner".into();
                }
            }
            return true;
        }
        let drag = r.drag_started_by(egui::PointerButton::Primary);
        if drag || r.clicked() {
            let pos = if drag {
                ui.input(|i| i.pointer.press_origin())
            } else {
                pointer
            };
            if let Some(pos) = pos
                && let Some(g) = self.graphic_hit(s, v, pos)
            {
                self.selection.replace(None);
                self.graphics.selected = Some(g.id);
                self.status =
                    "Graphic selected • Drag to move • Enter to edit • Delete to remove".into();
                if g.locked {
                    self.status = LOCKED_GRAPHIC.into();
                    if !drag && r.double_clicked() {
                        self.edit_graphic(g);
                    }
                } else if drag {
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

enum Resize {
    Target,
    Handles {
        original: BoardGraphic,
        drag: Option<(usize, Point)>,
    },
}

fn corners(g: &BoardGraphic) -> [Point; 4] {
    let [a, b] = bounds(g);
    [a, Point::new(b.x, a.y), b, Point::new(a.x, b.y)]
}

// Project the pointer displacement onto the original diagonal. Use the frozen
// geometry for every frame so rounding never accumulates or shifts the anchor.
fn resized(original: &BoardGraphic, handle: usize, delta: Point) -> Option<BoardGraphic> {
    let pts = corners(original);
    let anchor = pts[(handle + 2) % 4];
    let dx = (pts[handle].x - anchor.x) as f64;
    let dy = (pts[handle].y - anchor.y) as f64;
    let scale = 1. + (dx * delta.x as f64 + dy * delta.y as f64) / (dx * dx + dy * dy);
    if scale <= 0. || scale * dx.abs().min(dy.abs()) < 1. {
        return None;
    }
    let mut g = original.clone();
    for p in g.triangles.iter_mut().flatten() {
        p.x = anchor.x + ((p.x - anchor.x) as f64 * scale).round() as i64;
        p.y = anchor.y + ((p.y - anchor.y) as f64 * scale).round() as i64;
    }
    g.valid_geometry().then_some(g)
}

impl DesktopApp {
    pub(super) fn union_menu(&mut self, ui: &mut egui::Ui, s: &ProjectState, v: &View) {
        if self.selected_patterns(s).is_some() {
            ui.menu_button("Unions", |ui| self.explode_menu(ui));
            return;
        }
        if self
            .selection
            .wire_context
            .and_then(|pos| self.graphic_hit(s, v, pos))
            .is_none()
        {
            return;
        }
        ui.menu_button("Unions", |ui| {
            if ui.button("Resize Union").clicked() {
                let selected = self.graphics.selected;
                self.bar_tool(Tool::Select);
                self.graphics.selected = selected;
                self.graphics.resize = Some(Resize::Target);
                self.status = "Resize Union · Click or Enter on graphic ink · Esc to cancel".into();
                ui.close();
            }
        });
    }

    fn resize_canvas(
        &mut self,
        ui: &egui::Ui,
        r: &egui::Response,
        p: &egui::Painter,
        v: &View,
        s: &ProjectState,
    ) {
        if r.secondary_clicked() {
            self.graphics.resize = None;
            self.status = "Resize canceled".into();
            return;
        }
        if r.hovered() || r.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        }
        let Some(Resize::Handles { original, drag }) = &mut self.graphics.resize else {
            if let Some(pos) = r.interact_pointer_pos().or_else(|| r.hover_pos())
                && (r.clicked()
                    || ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)))
            {
                if let Some(original) = self.graphic_hit(s, v, pos) {
                    self.graphics.selected = Some(original.id);
                    if original.locked {
                        self.status = LOCKED_GRAPHIC.into();
                        self.graphics.resize = None;
                        return;
                    }
                    self.graphics.resize = Some(Resize::Handles {
                        original,
                        drag: None,
                    });
                    self.status = "Resize Union · Drag a corner · Esc to cancel".into();
                } else {
                    self.status = "Resize Union · Choose ink inside a graphic".into();
                }
            }
            return;
        };
        let handles = corners(original).map(|pt| v.screen(pt));
        if r.drag_started_by(egui::PointerButton::Primary)
            && let Some(from) = ui.input(|i| i.pointer.press_origin())
            && let Some((i, _)) = handles
                .iter()
                .enumerate()
                .filter(|(_, pt)| pt.distance(from) <= 10.)
                .min_by(|(_, a), (_, b)| a.distance(from).total_cmp(&b.distance(from)))
        {
            *drag = Some((i, v.native(from, self.grid)));
        }
        let mut preview = None;
        if let Some((i, from)) = *drag {
            if let Some(pos) = ui.input(|i| i.pointer.latest_pos()) {
                let to = v.native(pos, self.grid);
                preview = resized(original, i, Point::new(to.x - from.x, to.y - from.y));
            }
            if let Some(g) = &preview {
                paint(p, g, |q| v.screen(q), Color32::YELLOW);
                let [a, b] = bounds(g);
                self.status = format!(
                    "Resize Union · {:.3} × {:.3} mm · Release to finish",
                    (b.x - a.x) as f32 / NATIVE_PER_MM,
                    (b.y - a.y) as f32 / NATIVE_PER_MM
                );
            } else {
                self.status = "Resize Union · Invalid size · Drag away from opposite corner".into();
            }
            if r.drag_stopped() || !ui.input(|i| i.pointer.primary_down()) {
                *drag = None;
                if let Some(g) = preview
                    && g != *original
                    && r.drag_stopped()
                {
                    let previous = Some(original.clone());
                    self.graphics.resize = None;
                    if self.execute_result(Command::SetBoardGraphic {
                        previous,
                        graphic: Some(g),
                    }) {
                        self.status = "Union resized".into();
                    }
                } else {
                    self.status = "Size unchanged · Drag a corner or Esc to cancel".into();
                }
                return;
            }
        }
        let pts = corners(preview.as_ref().unwrap_or(original)).map(|q| v.screen(q));
        p.rect_stroke(
            Rect::from_two_pos(pts[0], pts[2]),
            0.,
            Stroke::new(1., Color32::YELLOW),
            egui::StrokeKind::Outside,
        );
        for pos in pts {
            p.rect_filled(
                Rect::from_center_size(pos, Vec2::splat(9.)),
                1.,
                Color32::YELLOW,
            );
        }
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
            locked: false,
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
    #[test]
    fn resize_keeps_the_opposite_anchor_and_rejects_collapse() {
        let g = BoardGraphic {
            locked: false,
            id: Id::new_v4(),
            bottom: true,
            material: Material::SolderMask,
            triangles: vec![[Point::new(1, 2), Point::new(11, 2), Point::new(1, 7)]],
        };
        let pts = corners(&g);
        for i in 0..4 {
            let opposite = (i + 2) % 4;
            let a = pts[opposite];
            let delta = Point::new(pts[i].x - a.x, pts[i].y - a.y);
            assert_eq!(resized(&g, i, Point::default()).as_ref(), Some(&g));
            let bigger = resized(&g, i, delta).unwrap();
            assert_eq!(corners(&bigger)[opposite], a);
            let [lo, hi] = bounds(&bigger);
            assert_eq!((hi.x - lo.x, hi.y - lo.y), (20, 10));
            assert_eq!(bigger.id, g.id);
            assert!(resized(&g, i, Point::new(-delta.x, -delta.y)).is_none());
        }
    }

    #[test]
    fn placement_requires_an_outer_face() {
        assert_eq!(graphic_target(Layer::Inner(1)), None);
        assert_eq!(graphic_target(Layer::Outline), None);
        assert_eq!(
            graphic_target(Layer::TopCopper),
            Some((false, Material::Copper))
        );
        assert_eq!(
            graphic_target(Layer::BottomCopper),
            Some((true, Material::Copper))
        );
        assert_eq!(
            graphic_target(Layer::BottomSilkscreen),
            Some((true, Material::Overlay))
        );
    }

    #[test]
    fn mixed_svg_content_fails_closed_and_allows_retry() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("logo.svg");
        let mut d = Dialog {
            draft: BoardGraphic {
                locked: false,
                id: Id::new_v4(),
                bottom: false,
                material: Material::Copper,
                triangles: vec![],
            },
            bounds: [Point::default(), Point::new(1_000_000, 1_000_000)],
            file: path.display().to_string(),
            dpi: 300,
            invert: false,
            previous: None,
            error: String::new(),
        };
        let write = |extra: &str| {
            std::fs::write(&path,format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><path d="M0 0H8V8H0Z"/>{extra}</svg>"#)).unwrap()
        };
        for extra in [
            "<text>missing</text>",
            "<image href='file:///logo.png'/>",
            "<image href='data:image/png;base64,AA=='/>",
            "<path d='M1 1L4 4L2 7Z bad'/>",
            "<use href='external.svg#logo'/>",
            "<rect fill='url(http://example.org/test)'/>",
            "<foreignObject/>",
            "<rect width='7' height='8' style='clip-path:inset(50%)'/>",
            "<rect width='7' height='8' fill='URL(http://example.org/test)'/>",
            "<rect width='7' height='8' style='transform:translate(9px,9px)'/>",
            "<rect width='7' height='8' clip-path='url(#bad)'/><g id='bad'/>",
            "<polygon points='9,1 14,1 14,7 8,7 broken'/>",
            "<polyline points='9,1 14,1 14,7 8'/>",
            "<circle r='broken'/>",
        ] {
            write("<polygon points='9,1 14,1 14,7 8,7' style='fill:black;stroke:none'/>");
            d.rebuild();
            assert!(d.draft.valid_geometry() && d.error.is_empty());
            write(extra);
            d.rebuild();
            assert!(
                !d.error.is_empty() && d.draft.triangles.is_empty(),
                "{extra}"
            );
        }
    }

    #[test]
    fn raster_limits_and_thresholds() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("logo.png");
        let rect = |n: u32| {
            [
                Point::default(),
                Point::new(i64::from(n) * 100_000 / 3, i64::from(n) * 100_000 / 3),
            ]
        };
        let checker = |n| {
            image::GrayImage::from_fn(n, n, |x, y| {
                image::Luma([if (x + y) % 2 == 0 { 127 } else { 128 }])
            })
        };
        checker(182).save(&path).unwrap();
        assert!(
            raster(&path, rect(182), 300, false)
                .unwrap_err()
                .to_string()
                .contains("detail")
        );
        checker(2).save(&path).unwrap();
        for dpi in [150, 300, 600, 1200] {
            for inv in [false, true] {
                let ink = raster(
                    &path,
                    [
                        Point::default(),
                        Point::new(20000000 / i64::from(dpi), 20000000 / i64::from(dpi)),
                    ],
                    dpi,
                    inv,
                )
                .unwrap();
                assert_eq!(ink.len(), 4);
                assert_eq!(ink[0][0].x == 0, !inv);
            }
        }
        assert!(raster(&path, rect(4097), 300, false).is_err());
        image::GrayImage::new(8193, 1).save(&path).unwrap();
        assert!(raster(&path, rect(8), 300, false).is_err());
        std::fs::File::create(&path)
            .unwrap()
            .set_len((16 << 20) + 1)
            .unwrap();
        assert!(
            raster(&path, rect(8), 300, false)
                .unwrap_err()
                .to_string()
                .contains("16 MiB")
        );
    }
}
