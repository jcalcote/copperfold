//! A placement owns a single projection job. The pointer only translates the
//! resulting texture. Cancellation drops both the job receiver and its image.
use super::*;

#[derive(Default)]
pub(super) struct Floating {
    job: Option<Job<egui::TextureHandle>>,
    image: Option<Result<egui::TextureHandle>>,
}

impl Floating {
    pub fn show(
        &mut self,
        ui: &Ui,
        source: &Arc<ProjectState>,
        o: &Object,
        sheet: &DrawingSheet,
        variant: Option<Id>,
        rect: Rect,
    ) -> bool {
        if self.image.is_none() && self.job.is_none() {
            let view = o.clone();
            let s = source.clone();
            let sh = sheet.clone();
            let ctx = ui.ctx().clone();
            self.job = Some(Job::start(move || {
                let page = view.floating_view(&s, variant, &sh)?;
                let (w, h, data) = pubdoc::preview(&page, 800)?;
                let img = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &data);
                Ok(ctx.load_texture("floating view", img, egui::TextureOptions::LINEAR))
            }));
        }
        if let Some(result) = self.job.as_ref().and_then(|job| job.poll(ui.ctx())) {
            self.image = Some(result);
            self.job = None;
        }
        let paint = ui.painter();
        let error = match &self.image {
            Some(Ok(tex)) => {
                paint.image(
                    tex.id(),
                    rect,
                    Rect::from_min_max(Pos2::ZERO, egui::pos2(1., 1.)),
                    Color32::from_white_alpha(200),
                );
                None
            }
            Some(Err(e)) => Some(e.to_string()),
            None => Some("Preparing view…".to_string()),
        };
        let outside = (0..2).any(|i| o.at[i] < 0. || o.at[i] + o.size[i] > sheet.size[i] + 0.001);
        let color = if outside { Color32::RED } else { Color32::BLUE };
        paint.rect_stroke(rect, 0., (1.2, color), egui::StrokeKind::Outside);
        if let Some(message) = error.as_deref().or(outside.then_some("Outside paper")) {
            paint.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                message,
                egui::FontId::proportional(14.),
                Color32::DARK_RED,
            );
        }
        !outside && error.is_none()
    }
}

pub(super) fn ordinary(k: Kind, s: &ProjectState, center: [f64; 2], paper: [f64; 2]) -> Object {
    let mut o = Object::new(k, center);
    if k == Kind::Fabrication {
        o.film = pubdoc::Film::Copper(eda_model::Layer::TopCopper);
    }
    if k.planar() {
        o.scale = Some(1.);
        if let Some([a, b]) = o.source_extent(s) {
            o.size = [0, 1].map(|i| (b[i] - a[i] + properties::padding(k)).max(1.));
            if (0..2).any(|i| o.size[i] > paper[i] - 28.) {
                o.size = paper.map(|v| v * 0.65);
                o.scale = None;
            }
        }
    } else if k == Kind::Isometric {
        o.size = [70., 60.];
    }
    if k.has_title() {
        o.at = [0, 1].map(|i| center[i] - o.size[i] / 2.);
    }
    o
}

#[test]
fn floating_preview_rejects_outside_drop_then_reuses_image_on_reentry() {
    let source = Arc::new(eda_engine::fixture::power_io());
    let sheet = DrawingSheet::blank("View");
    let ctx = egui::Context::default();
    let texture = ctx.load_texture(
        "test",
        egui::ColorImage::filled([4, 4], Color32::WHITE),
        Default::default(),
    );
    let mut preview = Floating {
        job: None,
        image: Some(Ok(texture)),
    };
    ctx.run_ui(Default::default(), |ui| {
        for (center, ok) in [
            ([2., 30.], false),
            ([65., 44.], true),
            ([272., 208.], false),
            ([140., 100.], true),
        ] {
            let view = ordinary(Kind::Assembly, &source, center, sheet.size);
            assert_eq!(view.center(), center);
            assert_eq!(view.scale, Some(1.));
            let rect = Rect::from_center_size(Pos2::ZERO, Vec2::splat(40.));
            assert_eq!(preview.show(ui, &source, &view, &sheet, None, rect), ok);
            assert!(preview.job.is_none());
        }
    })
    .textures_delta
    .clear();
}
