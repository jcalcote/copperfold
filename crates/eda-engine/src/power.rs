//! Layout shared by the sheet, Properties preview and publishing.
use crate::{
    geometry::rotate,
    parameters::{self, Label},
};
use eda_model::{
    Point,
    schematic::{PowerArt, PowerPort, PowerStyle},
};

pub struct Layout<'a> {
    pub art: &'a PowerArt,
    pub orientation: (u16, bool),
    pub labels: Vec<(Label, u8)>,
    pub caption: Option<(Label, u8)>,
}
impl<'a> Layout<'a> {
    pub fn new(p: &'a PowerPort, name: &str) -> Option<Self> {
        let art = p.custom.as_deref()?;
        let sym = &art.symbol;
        let pin = sym.pins.first()?;
        let orientation = ((360 - p.rotation % 360) % 360, p.mirrored);
        let (r, m) = orientation;
        let mut labels = vec![];
        if !pin.hidden && p.style == PowerStyle::Custom {
            let base = rotate(pin.position, r, m);
            for (name, mut l) in parameters::pin_labels(sym, pin, orientation).unwrap_or_default() {
                l.offset.x -= base.x;
                l.offset.y -= base.y;
                labels.push((l, art.pin_alpha.unwrap_or([255; 2])[usize::from(!name)]));
            }
        }
        let mut caption = None;
        let opts = Default::default();
        for f in &sym.display.fields {
            let alpha = art.field_alpha.get(&f.id).copied().unwrap_or(255);
            let value = if art.driver { &art.value } else { name };
            if f.key == "Value" {
                if !p.hide_name {
                    let mut f = f.clone();
                    f.offset = p.caption_offset.unwrap_or(f.offset);
                    f.rotation = p.caption_rotation.unwrap_or(f.rotation);
                    caption = Some((
                        parameters::field_label(sym, &f, &opts, orientation, &art.reference, value),
                        alpha,
                    ));
                }
            } else if !f.hidden && p.style == PowerStyle::Custom {
                labels.push((
                    parameters::field_label(sym, f, &opts, orientation, &art.reference, value),
                    alpha,
                ));
            }
        }
        // Power artwork already applies the original per-field opacity.
        for (label, _) in labels.iter_mut().chain(caption.iter_mut()) {
            label.font.alpha = None;
        }
        Some(Self {
            art,
            orientation,
            labels,
            caption,
        })
    }
    pub fn figures(
        &self,
        color: [u8; 3],
    ) -> impl Iterator<Item = eda_model::schematic::SheetGraphic> + '_ {
        self.art.figures.iter().map(move |f| {
            let mut g = f.shape.clone();
            if !f.line_override {
                g.color = color;
            }
            if let Some(fill) = &mut g.style.fill {
                use eda_model::schematic::FillStyle::*;
                if !f.fill_override {
                    fill.color = if f.background {
                        [255, 244, 181]
                    } else {
                        g.color
                    };
                }
                if self.orientation.0.is_multiple_of(180) ^ self.orientation.1 {
                    fill.style = match fill.style {
                        Hatch => ReverseHatch,
                        ReverseHatch => Hatch,
                        s => s,
                    };
                }
            }
            for q in std::iter::once(&mut g.start)
                .chain(&mut g.controls)
                .chain([&mut g.end])
            {
                *q = self.offset(Point::new(q.x, -q.y));
            }
            g
        })
    }
    pub fn offset(&self, q: Point) -> Point {
        let base = self.art.symbol.pins[0].position;
        rotate(
            Point::new(q.x - base.x, q.y - base.y),
            self.orientation.0,
            self.orientation.1,
        )
    }
}
