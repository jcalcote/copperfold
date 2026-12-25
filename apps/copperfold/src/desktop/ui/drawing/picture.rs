use super::*;
use anyhow::{Context, Result, ensure};
use eda_model::schematic::{MAX_IMAGE_BYTES, SheetImage};
use egui::cache::{ComputerMut, FrameCache};
use std::{
    io::Read,
    sync::{Arc as Shared, OnceLock},
};

pub(super) fn normalize(g: &mut SheetGraphic) {
    let (a, b) = (g.start, g.end);
    g.start = Point::new(a.x.min(b.x), a.y.min(b.y));
    g.end = Point::new(a.x.max(b.x), a.y.max(b.y));
}

pub(super) fn browse(i: &mut SheetImage) -> Result<bool> {
    let Some(path) = rfd::FileDialog::new()
        .set_title("Embed schematic image")
        .add_filter(
            "Images",
            &[
                "png", "jpg", "jpeg", "bmp", "gif", "tiff", "tif", "ico", "ppm", "pcx", "tga",
            ],
        )
        .pick_file()
    else {
        return Ok(false);
    };
    let name = path
        .file_name()
        .context("Choose an image file")?
        .to_string_lossy()
        .to_string();
    let mut bytes = vec![];
    let f = std::fs::File::open(&path).with_context(|| format!("Cannot open {name}"))?;
    ensure!(f.metadata()?.is_file(), "Choose a regular file");
    f.take(MAX_IMAGE_BYTES as u64 + 1).read_to_end(&mut bytes)?;
    let (mut pic, _) =
        SheetImage::read(name.clone(), &bytes).with_context(|| format!("Cannot embed {name}"))?;
    if !i.id.is_nil() {
        pic.id = i.id;
    }
    pic.linked = i.linked;
    pic.turn = i.turn;
    pic.reflected = i.reflected;
    *i = pic;
    Ok(true)
}

pub(super) fn fields(
    ui: &mut egui::Ui,
    g: &mut SheetGraphic,
    placing: bool,
    query: &str,
    error: &mut String,
) {
    use properties::number;
    let Some(pic) = &mut g.image else { return };
    let mut w = g.end.x.saturating_sub(g.start.x);
    let mut h = g.end.y.saturating_sub(g.start.y);
    if !placing && "location x y".contains(query) {
        egui::CollapsingHeader::new("Location")
            .default_open(true)
            .show(ui, |ui| {
                egui::Grid::new("image_xy").show(ui, |ui| {
                    number(ui, "X", &mut g.start.x, 1.);
                    number(ui, "Y", &mut g.start.y, 1.);
                });
            });
    }
    egui::CollapsingHeader::new("Properties")
        .default_open(true)
        .show(ui, |ui| {
            if "file name embedded browse".contains(query) {
                if placing {
                    ui.weak("Choose file after the second corner.");
                } else {
                    ui.horizontal_wrapped(|ui| {
                        ui.label("File Name");
                        if ui.button("Browse…").clicked() {
                            *error = match browse(pic) {
                                Ok(_) => String::new(),
                                Err(e) => format!("{e:#}"),
                            };
                        }
                    });
                    ui.label(&pic.filename);
                    if !error.is_empty() {
                        ui.colored_label(Color32::LIGHT_RED, &*error);
                    }
                }
                ui.add_enabled(false, egui::Checkbox::new(&mut true, "Embedded"));
                ui.separator();
            }
            if "size width height aspect chain ratio".contains(query) {
                if !placing {
                    egui::Grid::new("image_size").show(ui, |ui| {
                        number(ui, "Width", &mut w, 1.);
                        number(ui, "Height", &mut h, 1.);
                    });
                }
                ui.horizontal_wrapped(|ui| {
                    let glyph = egui::Atom::paint(Vec2::new(13., 18.), |ui, args| {
                        let c = args.rect.center();
                        for y in [-3., 3.] {
                            ui.painter().rect_stroke(
                                Rect::from_center_size(c + Vec2::Y * y, Vec2::new(6., 8.)),
                                3.,
                                Stroke::new(1.5, Color32::WHITE),
                                egui::StrokeKind::Middle,
                            );
                        }
                    });
                    if ui
                        .selectable_label(pic.linked, (glyph, "Keep aspect ratio"))
                        .on_hover_text(
                            "Fit inside frame when linked. Stretch to fill when unlinked.",
                        )
                        .clicked()
                    {
                        pic.linked = !pic.linked;
                    }
                });
            }
        });
    if !placing {
        g.end = Point::new(g.start.x.saturating_add(w), g.start.y.saturating_add(h));
    }
    if "properties border width weight color".contains(query) {
        panel::appearance(ui, g);
    }
}

// Keep handles only for recently drawn content. Texture creation must occur
// outside the Context memory lock. A moved or zoomed picture reuses its bytes.
type Slot = Shared<OnceLock<Option<egui::TextureHandle>>>;
#[derive(Default)]
struct Slots;
impl ComputerMut<&str, Slot> for Slots {
    fn compute(&mut self, _: &str) -> Slot {
        Slot::default()
    }
}
pub(super) fn paint(p: &egui::Painter, v: &View, g: &SheetGraphic, i: &SheetImage) {
    let slot = p.ctx().memory_mut(|m| {
        m.caches
            .cache::<FrameCache<Slot, Slots>>()
            .get(i.sha256.as_str())
            .clone()
    });
    let Some(tex) = slot.get_or_init(|| {
        let mut rgba = i.rgba().ok()?;
        let max = p.ctx().input(|s| s.max_texture_side) as u32;
        if rgba.width().max(rgba.height()) > max {
            rgba = image::imageops::thumbnail(&rgba, max, max);
        }
        let pixels = egui::ColorImage::from_rgba_unmultiplied(
            [rgba.width() as usize, rgba.height() as usize],
            rgba.as_raw(),
        );
        Some(
            p.ctx()
                .load_texture(&i.sha256, pixels, egui::TextureOptions::LINEAR),
        )
    }) else {
        return;
    };
    let ([cx, cy], [w, h]) = i.placement(g);
    let mut mesh = egui::Mesh::with_texture(tex.id());
    for (u, t) in [(0., 0.), (1., 0.), (1., 1.), (0., 1.)] {
        let mut x = (u - 0.5) * w * if i.reflected { -1. } else { 1. };
        let mut y = (t - 0.5) * h;
        for _ in 0..i.turn / 90 {
            (x, y) = (-y, x);
        }
        mesh.vertices.push(egui::epaint::Vertex {
            pos: render::screen(v, [cx + x, cy + y]),
            uv: Pos2::new(u as f32, t as f32),
            color: Color32::WHITE,
        });
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    p.add(egui::Shape::mesh(mesh));
}
