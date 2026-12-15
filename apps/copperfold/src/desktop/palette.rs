//! Screen colors only. Native overrides store sRGB triples without egui types.
use eda_model::schematic::{LocalColors, Rgb, SymbolStroke};
use eframe::egui::{self, Color32};
use serde::{Deserialize, Serialize};

pub(super) fn rgb([r, g, b]: Rgb) -> Color32 {
    Color32::from_rgb(r, g, b)
}
pub(super) fn edit(ui: &mut egui::Ui, label: &str, c: &mut Rgb) -> bool {
    let old = *c;
    ui.push_id(label, |ui| {
        ui.horizontal(|ui| {
            ui.color_edit_button_srgb(c);
            let id = ui.scope_id().with("hex");
            let text = format!("{:02X}{:02X}{:02X}", c[0], c[1], c[2]);
            let mut hex = ui.data(|d| d.get_temp::<String>(id)).unwrap_or(text);
            let response = ui.add(
                egui::TextEdit::singleline(&mut hex)
                    .char_limit(7)
                    .desired_width(68.)
                    .font(egui::TextStyle::Monospace),
            );
            let raw = hex.trim_start_matches('#');
            let valid = raw.len() == 6 && raw.bytes().all(|b| b.is_ascii_hexdigit());
            if valid && response.changed() {
                let [_, r, g, b] = u32::from_str_radix(raw, 16).unwrap().to_be_bytes();
                *c = [r, g, b];
            }
            if response.has_focus() {
                ui.data_mut(|d| d.insert_temp(id, hex));
                if !valid {
                    response.on_hover_text("Use six hex digits, e.g. FFFFAF");
                }
            } else {
                ui.data_mut(|d| d.remove::<String>(id));
            }
            ui.label(label);
        })
    });
    old != *c
}

macro_rules! palette {
    ($($role:ident : $name:literal = $default:expr),+ $(,)?)=>{
        #[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
        #[serde(default)]
        pub(super) struct Palette {$(pub $role:Rgb),+}
        impl Default for Palette {fn default()->Self{Self{$($role:$default),+}}}
        impl Palette{
            pub fn controls(&mut self,ui:&mut egui::Ui){
                $(edit(ui,$name,&mut self.$role);)+
            }
        }
    };
}
palette! {
    paper:"Sheet"=[255,252,249],
    body:"Body fill"=[255,255,175],
    outline:"Body outline"=[128,0,0],
    art:"Symbol artwork"=[0,0,255],
    pin:"Pins"=[0,0,0],
    number:"Pin numbers"=[0,0,0],
    name:"Pin names"=[0,0,0],
    designator:"Designators"=[0,0,128],
    value:"Values"=[0,0,128],
    wire:"Wires"=[0,0,128],
    junction:"Junctions"=[0,0,128],
    label:"Net labels"=[128,0,0],
    power:"Power symbols"=[128,0,0],
}

impl Palette {
    pub fn install(self, ctx: &egui::Context) {
        ctx.data_mut(|d| d.insert_temp(egui::Id::unique("schematic palette"), self));
    }
    pub fn get(p: &egui::Painter) -> Self {
        p.ctx()
            .data(|d| d.get_temp(egui::Id::unique("schematic palette")))
            .unwrap_or_default()
    }
    pub fn local(self) -> LocalColors {
        LocalColors {
            fill: self.body,
            lines: self.outline,
            pins: self.pin,
        }
    }
}
pub(super) struct Ink {
    pub palette: Palette,
    pub local: Option<LocalColors>,
    pub highlight: Option<Color32>,
}
impl Ink {
    pub fn color(&self, c: Rgb) -> Color32 {
        self.highlight.unwrap_or_else(|| rgb(c))
    }
    pub fn pin(&self) -> Color32 {
        self.color(self.local.map_or(self.palette.pin, |c| c.pins))
    }
    pub fn lines(&self) -> Color32 {
        self.color(self.local.map_or(self.palette.outline, |c| c.lines))
    }
    pub fn body(&self) -> Color32 {
        rgb(self.local.map_or(self.palette.body, |c| c.fill))
    }
    pub fn graphic(&self, g: &SymbolStroke, pin: bool) -> (Color32, Color32) {
        let p = self.palette;
        let line = if pin {
            p.pin
        } else if g.ink.background {
            p.outline
        } else {
            p.art
        };
        let line = self.local.map_or_else(
            || g.ink.line.unwrap_or(line),
            |c| if pin { c.pins } else { c.lines },
        );
        let fill = if g.ink.background {
            self.body()
        } else {
            self.color(line)
        };
        let fill = g
            .ink
            .fill
            .map_or(fill, |f| rgb(self.local.map_or(f, |c| c.fill)));
        (self.color(line), fill)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pen_precedence_and_sheet_defaults_are_distinct() {
        let p = Palette::default();
        let mut ink = Ink {
            palette: p,
            highlight: None,
            local: None,
        };
        let mut stroke = eda_engine::library::authoring::blank()
            .symbol
            .artwork
            .remove(0);
        assert_eq!(
            ink.graphic(&stroke, false),
            (rgb(p.outline), rgb([255, 255, 175]))
        );
        stroke.ink.line = Some([1, 2, 3]);
        stroke.ink.fill = Some([4, 5, 6]);
        assert_eq!(
            ink.graphic(&stroke, false),
            (rgb([1, 2, 3]), rgb([4, 5, 6]))
        );
        ink.local = Some(p.local());
        assert_eq!(ink.graphic(&stroke, false), (ink.lines(), ink.body()));
        assert_eq!(ink.graphic(&stroke, true).0, rgb(p.pin));
        ink.highlight = Some(Color32::ORANGE);
        assert_eq!(ink.graphic(&stroke, false), (Color32::ORANGE, ink.body()));
        assert_eq!(ink.pin(), Color32::ORANGE);
    }
}
