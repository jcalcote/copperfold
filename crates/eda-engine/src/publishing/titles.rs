use super::*;

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TitleLocation {
    #[default]
    LeftAbove,
    CenterAbove,
    RightAbove,
    LeftBelow,
    CenterBelow,
    RightBelow,
    Manual,
}
impl TitleLocation {
    /// Leave room for both arrowheads and the 2.6 mm cut identifier, even
    /// when the cut is close to the top or bottom edge of the assembly.
    pub fn section_offset(self) -> f64 {
        use TitleLocation::*;
        let gap = Projection::CUT_REACH + 2.6;
        match self {
            LeftAbove | CenterAbove | RightAbove => -gap,
            LeftBelow | CenterBelow | RightBelow => gap,
            Manual => 0.,
        }
    }

    pub const OPTIONS: [(Self, &'static str); 7] = [
        (Self::LeftAbove, "Left-Above"),
        (Self::CenterAbove, "Center-Above"),
        (Self::RightAbove, "Right-Above"),
        (Self::LeftBelow, "Left-Below"),
        (Self::CenterBelow, "Center-Below"),
        (Self::RightBelow, "Right-Below"),
        (Self::Manual, "Manual"),
    ];
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct TitleFont {
    pub mm: f64,
    pub mono: bool,
    pub color: [u8; 3],
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
}
impl Default for TitleFont {
    fn default() -> Self {
        Self {
            mm: 2.7,
            mono: false,
            color: [25, 51, 79],
            bold: false,
            italic: false,
            underline: false,
            strike: false,
        }
    }
}
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct ViewTitle {
    pub hidden: bool,
    pub template: Option<String>,
    pub location: TitleLocation,
    pub offset: XY,
    pub font: Option<TitleFont>,
}
impl ViewTitle {
    pub(super) fn is_default(&self) -> bool {
        self == &Self::default()
    }
    pub fn pattern(&self, k: Kind) -> String {
        self.template.clone().unwrap_or_else(|| match k {
            Kind::Fabrication => "=ViewLayerName · =ViewSide view · =ViewScale".into(),
            Kind::Isometric => "Isometric · =ViewSide · =ViewScale".into(),
            Kind::Section => "Section =ViewLabel-=ViewLabel · =ViewScale".into(),
            Kind::Detail => "Detail =ViewLabel · =ViewScale".into(),
            Kind::Drill => "Drill · all spans · =ViewScale".into(),
            _ if k.planar() => format!("=ViewSide {k:?} · =ViewScale"),
            _ => format!("{k:?} · schematic view"),
        })
    }
}

#[derive(Debug, Clone, Copy)]
pub struct TitleGeometry {
    pub origin: XY,
    pub bounds: [XY; 2],
    pub(super) align: f64,
}

pub(super) fn draw(
    page: &mut Page,
    drawing: &Drawing,
    s: &ProjectState,
    index: usize,
    o: &Object,
) -> Result<()> {
    let title = &o.title;
    if title.hidden {
        return Ok(());
    }
    let font = title.font.unwrap_or(drawing.title_font);
    let side = if o.bottom {
        "Bottom"
    } else if o.kind == Kind::Isometric && !o.upright {
        "Front"
    } else {
        "Top"
    };
    let scale = if o.kind.planar() {
        let (_, z) = views::placement(board::Board::new(s, o.bottom)?, o);
        format!("{z:.3} : 1")
    } else if let Some(scale) = page.view_scales.get(&o.id) {
        format!("{:.3} : 1", scale.factor)
    } else {
        "NTS".into()
    };
    let template = if o.projection.label == 0
        && title.template.is_none()
        && matches!(o.kind, Kind::Section | Kind::Detail)
    {
        format!("{:?} · =ViewScale", o.kind)
    } else {
        title.pattern(o.kind)
    };
    drawing.check_fields(page, s, &template, index);
    let pattern = template
        .replace("=ViewLabel", &o.projection.identifier())
        .replace("=ViewSide", side)
        .replace("=ViewScale", &scale)
        .replace("=ViewType", &format!("{:?}", o.kind));
    // A foil name is literal PCB data, even if it contains a drawing token.
    let text = if o.kind == Kind::Fabrication && pattern.contains("=ViewLayerName") {
        pattern
            .split("=ViewLayerName")
            .map(|part| drawing.expand(s, part, index))
            .collect::<Vec<_>>()
            .join(&o.film_name(s))
    } else if matches!(o.kind, Kind::Assembly | Kind::Isometric) {
        let variant = o.variant(drawing.variant).map_or("Base design", |id| {
            s.manifest
                .variants
                .get(&id)
                .map_or("Missing variant", |v| v.name.as_str())
        });
        pattern
            .split("=ViewVariantName")
            .map(|part| drawing.expand(s, part, index))
            .collect::<Vec<_>>()
            .join(variant)
    } else {
        drawing.expand(s, &pattern, index)
    };
    if text.trim().is_empty() {
        page.warnings.push(format!(
            "{:?} view title is empty. Enter a title or hide it.",
            o.kind
        ));
        return Ok(());
    }
    let [[left, top], [right, bottom]] = page
        .board_extents
        .get(&o.id)
        .copied()
        .unwrap_or([[0., 0.], o.size]);
    use TitleLocation::*;
    let (dx, anchor) = match title.location {
        LeftAbove | LeftBelow => (left, "start"),
        CenterAbove | CenterBelow => ((left + right) / 2., "middle"),
        RightAbove | RightBelow => (right, "end"),
        Manual => (title.offset[0], "start"),
    };
    let dy = match title.location {
        LeftAbove | CenterAbove | RightAbove => top - 1.8,
        LeftBelow | CenterBelow | RightBelow => bottom + font.mm + 1.8,
        Manual => title.offset[1],
    };
    let clearance = if o.kind == Kind::Assembly && drawing.sheets[index].has_section(o.id) {
        title.location.section_offset()
    } else {
        0.
    };
    let [x, y] = [o.at[0] + dx, o.at[1] + dy + clearance];
    formatted(page, font, [x, y], anchor, &text);
    page.titles.insert(
        o.id,
        TitleGeometry {
            origin: [x, y],
            align: match anchor {
                "middle" => 0.5,
                "end" => 1.,
                _ => 0.,
            },
            bounds: [[0.; 2]; 2],
        },
    );
    Ok(())
}

pub(super) fn formatted(page: &mut Page, font: TitleFont, [x, y]: XY, anchor: &str, text: &str) {
    let family = if font.mono { "Hack" } else { "Ubuntu" };
    let [r, g, b] = font.color;
    let decoration = match (font.underline, font.strike) {
        (true, true) => "underline line-through",
        (true, false) => "underline",
        (false, true) => "line-through",
        _ => "none",
    };
    let skew = if font.italic {
        format!(
            r#" transform="translate(0 {y}) skewX(-12) translate(0 {})""#,
            -y
        )
    } else {
        String::new()
    };
    let weight = if font.bold { "bold" } else { "normal" };
    let stroke = if font.bold {
        format!(
            r##" stroke="#{r:02x}{g:02x}{b:02x}" stroke-width="{}""##,
            font.mm * 0.035
        )
    } else {
        String::new()
    };
    let _ = write!(
        page.svg,
        r##"<text x="{x}" y="{y}" text-anchor="{anchor}" fill="#{r:02x}{g:02x}{b:02x}" font-family="{family}" {skew} font-weight="{weight}" font-size="{}" text-decoration="{decoration}"{stroke}>{}</text>"##,
        font.mm,
        escape(text)
    );
}
