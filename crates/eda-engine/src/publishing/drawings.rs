use super::*;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
const EXT: &str = "extension.documentation";
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Book {
    pub version: u16,
    pub schematic: Print,
    pub board: Print,
    pub schematic_pdf: bool,
    pub board_pdf: bool,
    pub drawing_pdf: bool,
    #[serde(skip_serializing_if = "DrawingOutput::is_default")]
    pub drawing_output: DrawingOutput,
    pub documents: Vec<Drawing>,
}
impl Default for Book {
    fn default() -> Self {
        Self {
            version: 1,
            schematic: Print::default(),
            board: Print {
                paper: Some([297., 210.]),
                margin: 8.,
                scale: Some(1.),
                ..Default::default()
            },
            schematic_pdf: false,
            board_pdf: false,
            drawing_pdf: false,
            drawing_output: Default::default(),
            documents: vec![],
        }
    }
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Drawing {
    #[serde(default)]
    pub id: Id,
    #[serde(default)]
    pub title_font: TitleFont,
    #[serde(default, skip_serializing_if = "DimensionStyle::is_default")]
    pub dimension_defaults: DimensionStyle,
    #[serde(default, skip_serializing_if = "DimensionStyle::is_default")]
    pub angle_defaults: DimensionStyle,
    #[serde(default)]
    pub grid: DrawingGrid,
    pub title: String,
    pub number: String,
    pub revision: String,
    pub author: String,
    pub source: String,
    pub variant: Option<Id>,
    pub fields: BTreeMap<String, String>,
    pub sheets: Vec<DrawingSheet>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct DrawingSheet {
    #[serde(default, skip_serializing_if = "Id::is_nil")]
    pub id: Id,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hide_border: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hide_title: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hide_heading: bool,
    pub name: String,
    pub size: XY,
    pub items: Vec<Object>,
}
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Assembly,
    Fabrication,
    Profile,
    Drill,
    Detail,
    Isometric,
    Section,
    Stack,
    Bom,
    DrillTable,
    Variants,
    Revisions,
    Custom,
    Note,
    Horizontal,
    Vertical,
    Aligned,
    Ordinate,
    Angular,
    Diameter,
    Radius,
    Center,
    Datum,
    FeatureControl,
    SurfaceFinish,
    Leader,
    Balloon,
    Line,
    Rectangle,
    Circle,
    Arc,
    Region,
    Picture,
}
impl Kind {
    pub const ALL: [Self; 33] = [
        Self::Assembly,
        Self::Fabrication,
        Self::Profile,
        Self::Drill,
        Self::Detail,
        Self::Isometric,
        Self::Section,
        Self::Stack,
        Self::Bom,
        Self::DrillTable,
        Self::Variants,
        Self::Revisions,
        Self::Custom,
        Self::Note,
        Self::Horizontal,
        Self::Vertical,
        Self::Aligned,
        Self::Ordinate,
        Self::Angular,
        Self::Diameter,
        Self::Radius,
        Self::Center,
        Self::Datum,
        Self::FeatureControl,
        Self::SurfaceFinish,
        Self::Leader,
        Self::Balloon,
        Self::Line,
        Self::Rectangle,
        Self::Circle,
        Self::Arc,
        Self::Region,
        Self::Picture,
    ];
    pub fn measurement(self) -> bool {
        matches!(
            self,
            Self::Horizontal
                | Self::Vertical
                | Self::Aligned
                | Self::Angular
                | Self::Diameter
                | Self::Radius
                | Self::Ordinate
        )
    }
    pub fn graphical(self) -> bool {
        matches!(
            self,
            Self::Line | Self::Rectangle | Self::Circle | Self::Arc | Self::Region | Self::Picture
        )
    }
    pub fn has_title(self) -> bool {
        self.planar() || matches!(self, Self::Section | Self::Isometric)
    }
    pub fn planar(self) -> bool {
        matches!(
            self,
            Self::Assembly | Self::Fabrication | Self::Drill | Self::Profile | Self::Detail
        )
    }
    pub fn table(self) -> bool {
        matches!(
            self,
            Self::Bom
                | Self::DrillTable
                | Self::Variants
                | Self::Revisions
                | Self::Custom
                | Self::Stack
        )
    }
    pub fn targets(self) -> usize {
        match self {
            Self::Horizontal | Self::Vertical | Self::Aligned | Self::Ordinate => 2,
            Self::Angular => 3,
            Self::Diameter
            | Self::Radius
            | Self::Center
            | Self::Leader
            | Self::Balloon
            | Self::Datum
            | Self::FeatureControl
            | Self::SurfaceFinish => 1,
            _ => 0,
        }
    }
}
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CenterPattern {
    #[default]
    Solid,
    Dashed,
    Center,
}
impl CenterPattern {
    /// Signed distances in mm from the attachment. The center of each
    /// pattern is inked and both ends remain symmetric for the drag node.
    pub fn intervals(self) -> &'static [[f64; 2]] {
        match self {
            Self::Solid => &[[-2., 2.]],
            Self::Dashed => &[
                [-2., -1.6],
                [-1.25, -0.65],
                [-0.3, 0.3],
                [0.65, 1.25],
                [1.6, 2.],
            ],
            Self::Center => &[[-2., -0.65], [-0.2, 0.2], [0.65, 2.]],
        }
    }
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct CenterStyle {
    pub pattern: CenterPattern,
    pub color: [u8; 3],
    /// Counterclockwise on paper. Page Y grows downward.
    pub rotation: f64,
}
impl Default for CenterStyle {
    fn default() -> Self {
        Self {
            pattern: CenterPattern::Solid,
            color: [28, 85, 113],
            rotation: 0.,
        }
    }
}
impl CenterStyle {
    fn is_default(&self) -> bool {
        *self == Self::default()
    }
    pub fn strokes(self, center: XY) -> impl Iterator<Item = [XY; 2]> {
        let (sin, cos) = self.rotation.to_radians().sin_cos();
        [[cos, -sin], [sin, cos]]
            .into_iter()
            .flat_map(move |[dx, dy]| {
                self.pattern.intervals().iter().map(move |interval| {
                    interval.map(|distance| [center[0] + dx * distance, center[1] + dy * distance])
                })
            })
    }
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Object {
    #[serde(default, skip_serializing_if = "CenterStyle::is_default")]
    pub center_style: CenterStyle,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub custom_scale: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub upright: bool,
    /// None follows the drawing. A nil ID explicitly selects the base assembly.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub iso_variant: Option<Id>,
    #[serde(default, skip_serializing_if = "Film::legacy")]
    pub film: Film,
    #[serde(default, skip_serializing_if = "Control::is_default")]
    pub control: Control,
    #[serde(default, skip_serializing_if = "Projection::is_default")]
    pub projection: Projection,
    #[serde(default, skip_serializing_if = "DimensionStyle::is_default")]
    pub dimension: DimensionStyle,
    #[serde(default, skip_serializing_if = "Graphic::is_default")]
    pub graphic: Graphic,
    #[serde(default, skip_serializing_if = "Captions::is_default")]
    pub captions: Captions,
    #[serde(default, skip_serializing_if = "ViewTitle::is_default")]
    pub title: ViewTitle,
    pub id: Id,
    pub kind: Kind,
    pub at: XY,
    pub size: XY,
    pub scale: Option<f64>,
    pub bottom: bool,
    pub text: String,
    pub view: Option<Id>,
    pub anchors: Vec<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub references: BTreeMap<String, Reference>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub last_lines: Vec<[XY; 2]>,
    pub focus: XY,
    pub start: usize,
    pub rows: usize,
    /// Positive IDs join continued tables of the same kind across sheets.
    #[serde(default)]
    pub table_id: u32,
    #[serde(default)]
    pub subset: bool,
}
impl Object {
    pub fn new(kind: Kind, at: XY) -> Self {
        let (size, text) = match kind {
            Kind::Note => ([90., 14.], "{Project}   ·   {Revision}"),
            Kind::Custom => ([98., 50.], "Item | Requirement\nFinish | Specify"),
            Kind::Revisions => ([100., 45.], "{Revision} | {Author} | Initial drawing"),
            Kind::Stack => ([110., 55.], ""),
            k if k.table() => ([142., 85.], ""),
            k if k.targets() > 0 => ([28., 7.], ""),
            _ => ([140., 100.], ""),
        };
        Self {
            center_style: Default::default(),
            custom_scale: false,
            upright: false,
            iso_variant: None,
            film: Film::Face,
            control: Default::default(),
            projection: Default::default(),
            dimension: Default::default(),
            graphic: Default::default(),
            captions: Default::default(),
            title: ViewTitle::default(),
            id: Id::new_v4(),
            kind,
            at,
            size,
            scale: None,
            bottom: false,
            text: text.into(),
            view: None,
            anchors: vec![],
            references: BTreeMap::new(),
            last_lines: vec![],
            focus: [0., 0.],
            start: 0,
            rows: 0,
            table_id: 0,
            subset: false,
        }
    }
}
impl DrawingSheet {
    /// Linked annotations store their placement in sheet coordinates. Translate
    /// them once with their view, preserving even off-grid text offsets.
    pub fn move_item(&mut self, index: usize, at: [f64; 2]) {
        let item = &mut self.items[index];
        let prior = std::mem::replace(&mut item.at, at);
        if !item.kind.planar() || prior == at {
            return;
        }
        let owner = item.id;
        for child in &mut self.items {
            if child.view == Some(owner) && child.kind.targets() > 0 {
                for axis in 0..2 {
                    child.at[axis] += at[axis] - prior[axis];
                }
            }
        }
    }

    pub fn blank(name: &str) -> Self {
        Self {
            id: Id::new_v4(),
            name: name.into(),
            hide_border: false,
            hide_title: false,
            hide_heading: false,
            size: [297., 210.],
            items: vec![],
        }
    }
}
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct DrawingGrid {
    pub mm: f64,
    pub visible: bool,
    pub snap: bool,
}
impl Default for DrawingGrid {
    fn default() -> Self {
        Self {
            mm: 1.,
            visible: true,
            snap: true,
        }
    }
}
impl DrawingGrid {
    pub fn spacing(self) -> f64 {
        if self.mm.is_finite() {
            self.mm.clamp(0.01, 1000.)
        } else {
            1.
        }
    }
    pub fn position(self, at: XY) -> XY {
        if self.visible && self.snap {
            let step = self.spacing();
            at.map(|v| (v / step).round() * step)
        } else {
            at
        }
    }
}

pub(super) fn text_width(font: TitleFont, text: &str) -> f64 {
    static UBUNTU: std::sync::LazyLock<ttf_parser::Face<'static>> =
        std::sync::LazyLock::new(|| {
            ttf_parser::Face::parse(epaint_default_fonts::UBUNTU_LIGHT, 0).unwrap()
        });
    static HACK: std::sync::LazyLock<ttf_parser::Face<'static>> = std::sync::LazyLock::new(|| {
        ttf_parser::Face::parse(epaint_default_fonts::HACK_REGULAR, 0).unwrap()
    });
    let face = if font.mono { &HACK } else { &UBUNTU };
    text.chars()
        .map(|c| {
            face.glyph_index(c)
                .and_then(|id| face.glyph_hor_advance(id))
                .unwrap_or(face.units_per_em()) as f64
        })
        .sum::<f64>()
        * font.mm
        / face.units_per_em() as f64
}

// Wrap at spaces only. Keep long identifiers intact so shaped frame
// validation still flags overflow, and retain explicit blank lines.
fn note_lines(text: &str, width: f64, font: TitleFont) -> Vec<&str> {
    let mut lines = vec![];
    for line in text.lines() {
        let mut start = 0;
        let mut used = 0.;
        let mut end = 0;
        for word in line.split_inclusive(' ') {
            let w = text_width(font, word);
            if end > start
                && used + text_width(font, word.trim_end()) > width
                && !word.trim().is_empty()
            {
                lines.push(line[start..end].trim_end());
                start = end;
                used = 0.;
            }
            used += w;
            end += word.len();
        }
        lines.push(&line[start..]);
    }
    lines
}
impl Drawing {
    pub fn new(s: &ProjectState, title: &str) -> Self {
        let mut doc = Self {
            id: Id::new_v4(),
            title_font: TitleFont::default(),
            dimension_defaults: Default::default(),
            angle_defaults: Default::default(),
            grid: DrawingGrid::default(),
            title: title.into(),
            number: String::new(),
            revision: "A".into(),
            author: String::new(),
            source: String::new(),
            variant: s.output_job.variant_id,
            fields: BTreeMap::new(),
            sheets: vec![DrawingSheet::blank("Sheet 1")],
        };
        doc.refresh(s);
        doc
    }
    pub fn standard(s: &ProjectState) -> Self {
        let mut d = Self::new(s, "Board documentation");
        let mut fab = DrawingSheet::blank("Fabrication");
        let mut view = Object::new(Kind::Profile, [22., 25.]);
        view.size = [134., 108.];
        for (k, pos, b) in [
            (Kind::Horizontal, [88., 145.], "BR"),
            (Kind::Vertical, [13., 80.], "TL"),
        ] {
            let mut dim = Object::new(k, pos);
            dim.view = Some(view.id);
            dim.anchors = vec!["BL".into(), b.into()];
            fab.items.push(dim);
        }
        fab.items.insert(0, view);
        let mut drill = Object::new(Kind::Drill, [165., 24.]);
        drill.size = [117., 85.];
        fab.items.push(drill);
        let mut stack = Object::new(Kind::Stack, [14., 152.]);
        stack.size = [138., 30.];
        fab.items.push(stack);
        let mut tools = Object::new(Kind::DrillTable, [164., 118.]);
        tools.size = [118., 52.];
        fab.items.push(tools);
        let mut assembly = DrawingSheet::blank("Assembly");
        for bottom in [false, true] {
            let mut a = Object::new(Kind::Assembly, [if bottom { 153. } else { 13. }, 25.]);
            a.size = [130., 108.];
            a.bottom = bottom;
            assembly.items.push(a);
        }
        assembly.items.push(Object::new(Kind::Note, [16., 151.]));
        let mut bom = DrawingSheet::blank("Bill of materials");
        let mut table = Object::new(Kind::Bom, [14., 25.]);
        table.size = [268., 150.];
        bom.items.push(table);
        let mut pages = vec![fab, assembly, bom];
        for (page, kind, title, limit) in [
            (0, Kind::DrillTable, "Drill schedule", 10),
            (0, Kind::Stack, "Layer stack", 5),
            (2, Kind::Bom, "Bill of materials", 32),
        ] {
            let ranges = tables::ranges(s, kind, limit);
            let table_id = u32::from(ranges.len() > 1);
            for (start, rows) in ranges {
                if start == 0 {
                    let first = pages[page]
                        .items
                        .iter_mut()
                        .find(|o| o.kind == kind)
                        .unwrap();
                    first.rows = rows;
                    first.table_id = table_id;
                } else {
                    let mut continuation = DrawingSheet::blank(&format!("{title} · continued"));
                    let mut table = Object::new(kind, [14., 25.]);
                    table.size = [268., 150.];
                    table.table_id = table_id;
                    table.start = start;
                    table.rows = rows;
                    continuation.items.push(table);
                    pages.push(continuation);
                }
            }
        }
        d.sheets = pages;
        d
    }
    fn assign_legacy_sheet_ids(&mut self) -> Result<()> {
        for (index, sheet) in self.sheets.iter_mut().enumerate() {
            if sheet.id.is_nil() {
                sheet.id =
                    Id::from_slice(&Sha256::digest(format!("{}:sheet:{index}", self.id))[..16])?;
            }
        }
        Ok(())
    }
    pub fn filename<'a>(&'a self, s: &'a ProjectState) -> &'a str {
        s.manifest
            .documents
            .iter()
            .find(|r| r.id == self.id)
            .map_or(self.title.as_str(), |r| r.path.as_str())
    }
    fn stamp(&self, s: &ProjectState) -> String {
        let data = (
            &s.pcb,
            &s.footprints,
            &s.schematic,
            &s.symbols,
            &s.manifest.variants,
            self.variant,
        );
        format!(
            "{:x}",
            Sha256::digest(serde_json::to_vec(&data).expect("serializable source"))
        )
    }
    pub fn refresh(&mut self, s: &ProjectState) {
        self.source = self.stamp(s);
        self.remember_references(s);
    }
    pub fn stale(&self, s: &ProjectState) -> bool {
        self.source != self.stamp(s)
            || self
                .sheets
                .iter()
                .flat_map(|sh| &sh.items)
                .any(|o| matches!(o.film,Film::Copper(l) if l.bit() & s.pcb.board.mask()==0))
    }
    pub(super) fn check_fields(&self, page: &mut Page, s: &ProjectState, raw: &str, index: usize) {
        if let Err(err) = self.expand_fields(s, raw, index, false) {
            page.warnings.push(err.to_string());
        }
    }
    pub fn expand(&self, s: &ProjectState, text: &str, page: usize) -> String {
        self.expand_fields(s, text, page, false)
            .unwrap_or_else(|_| text.into())
    }
    // Only scan the authored template. Project and document values are
    // literal data, even when they contain another parameter's spelling.
    pub(super) fn expand_fields(
        &self,
        s: &ProjectState,
        text: &str,
        page: usize,
        table: bool,
    ) -> Result<String> {
        use std::borrow::Cow;
        let mut expanded = String::new();
        let mut rest = text;
        while let Some((prefix, after)) = rest.split_once('{') {
            let Some((key, tail)) = after.split_once('}') else {
                break;
            };
            let value: Cow<'_, str> = match key {
                "Project" => (&s.manifest.name).into(),
                "Sheet" => self
                    .sheets
                    .get(page)
                    .map_or("", |sh| sh.name.as_str())
                    .into(),
                "Layer_Count" => s.pcb.board.stackup().len().to_string().into(),
                "Title" => (&self.title).into(),
                "Author" => (&self.author).into(),
                "Revision" => (&self.revision).into(),
                "Number" => (&self.number).into(),
                "Page" => (page + 1).to_string().into(),
                "Pages" => self.sheets.len().to_string().into(),
                _ => self.fields.get(key).map_or("", String::as_str).into(),
            };
            ensure!(!value.trim().is_empty(), "Missing document field {key}");
            const SEPARATORS: [char; 3] = ['|', '\r', '\n'];
            ensure!(
                !table || !(key.contains(SEPARATORS) || value.contains(SEPARATORS)),
                "Remove pipes and line breaks from table field {key} and its value"
            );
            expanded.push_str(prefix);
            ensure!(
                expanded.len() + value.len() <= 16384,
                "Expanded text exceeds 16384 bytes"
            );
            expanded.push_str(&value);
            rest = tail;
        }
        expanded.push_str(rest);
        ensure!(expanded.len() <= 16384, "Expanded text exceeds 16384 bytes");
        Ok(expanded)
    }
    pub fn render(&self, s: &ProjectState, index: usize) -> Result<Page> {
        self.render_sheet(s, index, None)
    }
    /// Only the editable canvas composites movable dimensions separately.
    /// Print and export always receive a complete vector page.
    pub fn editor_layers(
        &self,
        s: &ProjectState,
        index: usize,
    ) -> Result<(Page, BTreeMap<Id, resvg::tiny_skia::Pixmap>)> {
        let mut labels = BTreeMap::new();
        let background = self.render_sheet(s, index, Some(&mut labels))?;
        Ok((background, labels))
    }
    fn render_sheet(
        &self,
        s: &ProjectState,
        index: usize,
        labels: Option<&mut BTreeMap<Id, resvg::tiny_skia::Pixmap>>,
    ) -> Result<Page> {
        self.check()?;
        let sh = self.sheets.get(index).context("No drawing sheet")?;
        let mut resolved;
        let sh = if sh
            .items
            .iter()
            .any(|o| matches!(o.kind, Kind::Section | Kind::Detail) && o.view.is_some())
        {
            resolved = sh.clone();
            resolved.sync_projections();
            &resolved
        } else {
            sh
        };
        let [w, h] = sh.size;
        let mut page = Page::new(
            format!("{} · {}", self.title, sh.name),
            sh.size,
            Color::Color,
        );
        if self.source != self.stamp(s) {
            page.warnings
                .push("Source changed — Import Changes before publishing".into());
        }
        if self
            .variant
            .is_some_and(|id| !s.manifest.variants.contains_key(&id))
        {
            page.warnings.push("Assembly variant missing".into());
        }
        let mut active;
        let s = if self.variant == s.output_job.variant_id
            && !s
                .output_job
                .layout
                .as_ref()
                .is_some_and(|l| l.active.publication.separate)
        {
            s
        } else {
            active = s.clone();
            active.output_job.variant_id = self.variant;
            active.output_job.layout = None;
            &active
        };
        if !sh.hide_border {
            page.rect([6., 6.], [w - 12., h - 12.], INK, "none");
        }
        if !sh.hide_heading {
            page.text([11., 15.], &sh.name, 4.6, INK);
            if sh.items.iter().any(|o| {
                o.kind.measurement()
                    && o.kind != Kind::Angular
                    && !o.dimension.inches
                    && !o.dimension.show_units
                    && !o.dimension.dual
            }) {
                page.text([11., 19.], "Dimensions in mm unless noted", 2.4, INK);
            }
        }
        let variant = crate::assembly::job_variant(s).map_or("Base design", |v| &v.name);
        if !sh.hide_heading {
            page.text(
                [w - 98., 15.],
                &format!("{}    /    {variant}", s.manifest.name),
                3.,
                INK,
            );
        }
        if !sh.hide_title {
            page.rect([w - 108., h - 27.], [102., 21.], INK, "#edf3f7");
            page.text([w - 105., h - 20.], &self.title, 4., INK);
            page.text(
                [w - 105., h - 14.],
                &format!(
                    "{}    Rev {}    ·    {}",
                    self.number, self.revision, self.author
                ),
                2.8,
                INK,
            );
            page.text(
                [w - 105., h - 9.],
                &format!(
                    "{} / {}      ·      mm      ·      {}",
                    index + 1,
                    self.sheets.len(),
                    variant
                ),
                2.6,
                INK,
            );
        }
        let mut frames = pdf::Frames::default();
        for o in sh.items.iter().filter(|o| o.kind.targets() == 0) {
            let [x, y] = o.at;
            if o.kind != Kind::Isometric
                && (x < 0. || y < 0. || x + o.size[0] > w + 0.001 || y + o.size[1] > h + 0.001)
            {
                page.warnings.push(format!("{:?} outside paper", o.kind));
            }
            let start = page.svg.len();
            if o.kind == Kind::Note {
                let expanded = self
                    .expand_fields(s, &o.text, index, false)
                    .unwrap_or_else(|err| {
                        page.warnings.push(err.to_string());
                        o.text.clone()
                    });
                let font = o.title.font.unwrap_or(TitleFont {
                    mm: 3.,
                    ..Default::default()
                });
                for (j, t) in note_lines(&expanded, o.size[0], font)
                    .into_iter()
                    .enumerate()
                {
                    titles::formatted(
                        &mut page,
                        font,
                        [x, y + font.mm + j as f64 * (font.mm + 1.)],
                        "start",
                        t,
                    );
                }
                frames.add(
                    &page.svg[start..],
                    o.at,
                    o.size,
                    format!("Note at ({x:.1}, {y:.1})"),
                );
            } else if o.kind.graphical() {
                graphics::draw(&mut page, o)?;
            } else if o.kind.table() {
                let text = self.table_text(s, o, index).unwrap_or_else(|err| {
                    page.warnings.push(err.to_string());
                    o.text.clone()
                });
                tables::draw(&mut page, s, o, &text, self, &mut frames)?;
            } else if o.kind == Kind::Isometric {
                if let Err(err) = isometric::draw(&mut page, s, o, &mut frames) {
                    page.text(o.at, "?  Check isometric view", 3., RED);
                    page.warnings.push(err.to_string());
                }
            } else if matches!(o.kind, Kind::Detail | Kind::Section) && o.view.is_some() {
                if let Err(e) = derived::draw(&mut page, s, o, sh, false) {
                    page.text(o.at, "?  Check source view", 3., RED);
                    page.warnings.push(e.to_string());
                }
            } else {
                views::draw(&mut page, s, o, &mut frames, labels.is_some())?;
            }
            if o.kind == Kind::Section {
                frames.add(
                    &page.svg[start..],
                    [0.; 2],
                    sh.size,
                    "Section and cut labels".into(),
                );
            }
        }
        for o in sh.items.iter().filter(|o| o.kind.has_title()) {
            let start = page.svg.len();
            titles::draw(&mut page, self, s, index, o)?;
            if page.svg.len() > start {
                frames.annotation(o, &page.svg[start..], sh.size);
                if labels.is_some() {
                    page.svg.truncate(start);
                }
            }
        }
        let targets = features(s);
        for o in sh.items.iter().filter(|o| o.kind.targets() > 0) {
            let start = page.svg.len();
            if let Err(e) = dimensions::draw(&mut page, s, sh, o, &targets) {
                dimensions::unresolved(&mut page, s, sh, o, &targets, e);
            }
            frames.annotation(o, &page.svg[start..], sh.size);
            if labels.is_some() && page.annotations.get(&o.id).is_some_and(|a| a.measurement) {
                page.svg.truncate(start);
            }
        }
        frames.check(&mut page, labels)?;
        for warning in &mut page.warnings {
            *warning = format!(
                "{} · Sheet {} ({}) — {warning}",
                self.filename(s),
                index + 1,
                sh.name
            );
        }
        Ok(page.finish())
    }
    pub fn check(&self) -> Result<()> {
        ensure!(
            (0.5..=30.).contains(&self.title_font.mm)
                && self.angle_defaults.valid()
                && self.dimension_defaults.valid()
                && !self.title.trim().is_empty()
                && (1..=256).contains(&self.sheets.len()),
            "Give the document a title and 1–256 sheets"
        );
        let mut seen = std::collections::HashSet::new();
        for sh in &self.sheets {
            ensure!(
                sh.id.is_nil() || seen.insert(sh.id),
                "Duplicate sheet identity"
            );
            ensure!(
                paper(sh.size) && sh.size.iter().all(|v| *v >= 110.) && sh.items.len() <= 2048,
                "Invalid drawing page"
            );
            for o in &sh.items {
                ensure!(
                    (o.film == Film::Face
                        || o.kind == Kind::Fabrication
                        || (o.kind == Kind::Detail && o.view.is_some()))
                        && (o.kind == Kind::Isometric || (!o.upright && o.iso_variant.is_none()))
                        && !matches!(o.film,Film::Copper(l) if l.bit()==0)
                        && (!o.projection.circle
                            || (o.kind == Kind::Detail && o.size[0] == o.size[1]))
                        && (matches!(o.kind, Kind::Section | Kind::Detail)
                            || o.projection.is_default())
                        && o.projection
                            .reference
                            .is_none_or(|xy| xy.into_iter().all(|v| v.abs() < 100000.))
                        && o.control
                            .edge_fraction
                            .is_none_or(|v| (0.0..=1.).contains(&v))
                        && o.control.datums.len() <= 128
                        && o.control.references.len() <= 128
                        && o.control.tolerance.len() <= 128
                        && (o.kind == Kind::Center || o.center_style.is_default())
                        && o.center_style.rotation.abs() <= 360.
                        && o.dimension.valid()
                        && o.last_lines.len() <= 128
                        && o.last_lines
                            .iter()
                            .flatten()
                            .flatten()
                            .all(|v| v.abs() < 1e9)
                        && o.references.values().all(Reference::valid)
                        && o.graphic.valid()
                        && match o.kind {
                            Kind::Line => o.graphic.points.len() == 2,
                            Kind::Region => o.graphic.points.len() >= 3,
                            Kind::Arc | Kind::Circle =>
                                o.size[0] == o.size[1] && o.graphic.sweep != 0.,
                            Kind::Picture => !o.graphic.png.is_empty(),
                            _ => true,
                        }
                        && o.captions.valid()
                        && seen.insert(o.id)
                        && o.at.iter().chain(&o.focus).all(|v| v.abs() <= 10000.)
                        && o.size.iter().all(|v| (1.0..=3000.).contains(v))
                        && o.scale.is_none_or(|v| (0.001..=100.).contains(&v))
                        && o.title.template.as_ref().is_none_or(|t| t.len() <= 4096)
                        && o.title.offset.iter().all(|v| v.abs() <= 10000.)
                        && o.title.font.is_none_or(|f| (0.5..=30.).contains(&f.mm))
                        && o.text.len() <= 16384
                        && o.rows <= 10000
                        && o.start <= 1000000,
                    "Invalid or duplicate drawing object"
                );
            }
        }
        Ok(())
    }
}
impl Book {
    pub fn has_outputs(&self) -> bool {
        self.schematic_pdf || self.board_pdf || self.drawing_pdf
    }
    pub fn read(s: &ProjectState) -> Result<Self> {
        let mut b: Self = match s.output_job.extensions.get(EXT).and_then(|e| e.get("book")) {
            Some(raw) => serde_json::from_str(&serde_json::from_str::<String>(raw)?)?,
            None => Self::default(),
        };
        for (i, d) in b.documents.iter_mut().enumerate() {
            if d.id.is_nil() {
                let digest = Sha256::digest(format!("{}:drawing:{i}", s.manifest.id));
                d.id = Id::from_slice(&digest[..16])?;
            }
        }
        ensure!(
            b.documents.is_empty() || s.drawings.is_empty(),
            "Mixed drawing storage"
        );
        for r in &s.manifest.documents {
            if let Some(file) = s.drawings.get(&r.id) {
                b.documents
                    .push(serde_json::from_value(file.content.clone())?);
            }
        }
        for d in &mut b.documents {
            d.assign_legacy_sheet_ids()?;
        }
        b.check_settings()?;
        Ok(b)
    }
    pub fn check(&self) -> Result<()> {
        ensure!(
            !self.drawing_pdf || !self.documents.is_empty(),
            "Add a drawing before enabling drawing output"
        );
        self.check_settings()
    }
    // Standalone jobs can bind to all drawings before the first exists.
    pub(crate) fn check_settings(&self) -> Result<()> {
        ensure!(
            self.version == 1 && self.documents.len() <= 64,
            "Unsupported documentation format or too many drawings"
        );
        self.drawing_output.check(&self.documents)?;
        self.schematic.check()?;
        self.board.check()?;
        for d in &self.documents {
            d.check()?;
        }
        Ok(())
    }
    pub fn render(&self, s: &ProjectState) -> Result<Vec<Page>> {
        s.manifest
            .require(&[eda_model::DocumentKind::Pcb])
            .map_err(anyhow::Error::msg)?;
        ensure!(!self.documents.is_empty(), "Create a drawing first");
        self.documents
            .iter()
            .flat_map(|d| (0..d.sheets.len()).map(move |i| d.render(s, i)))
            .collect()
    }
}
pub(crate) fn set_book(s: &mut ProjectState, value: serde_json::Value) -> Result<Vec<Id>> {
    use eda_model::{DocumentKind, DocumentRef};
    let mut b: Book = serde_json::from_value(value)?;
    b.check()?;
    let mut changed = Vec::new();
    let prior = s.manifest.documents.clone();
    let order = s.manifest.project_order();
    s.manifest
        .documents
        .retain(|r| r.kind != DocumentKind::Drawing);
    let mut old = std::mem::take(&mut s.drawings);
    for mut d in std::mem::take(&mut b.documents) {
        if d.id.is_nil() {
            d.id = Id::new_v4();
        }
        // Legacy payloads cannot identify surviving sheets after a deletion
        // or reorder. Never reuse an old positional identity for a new write.
        for sheet in &mut d.sheets {
            if sheet.id.is_nil() {
                sheet.id = Id::new_v4();
            }
        }
        let id = d.id;
        ensure!(!s.drawings.contains_key(&id), "Duplicate drawing identity");
        let existing = old.remove(&id);
        let reference = prior
            .iter()
            .find(|r| r.id == id && r.kind == DocumentKind::Drawing)
            .cloned()
            .unwrap_or_else(|| DocumentRef {
                id,
                kind: DocumentKind::Drawing,
                format_version: 1,
                path: format!("Drawing-{}.cfdwf", &id.to_string()[..8]),
            });
        s.manifest.documents.push(reference);
        // Reading a legacy sibling can supply omitted defaults or synthetic
        // sheet IDs. Its original bytes belong to its own edit history.
        let revision = existing.as_ref().map_or(0, |v| v.revision);
        if let Some(previous) = existing {
            let mut normalized: Drawing = serde_json::from_value(previous.content.clone())?;
            normalized.assign_legacy_sheet_ids()?;
            if normalized == d {
                s.drawings.insert(id, previous);
                continue;
            }
        }
        let content = serde_json::to_value(d)?;
        changed.push(id);
        s.drawings.insert(
            id,
            eda_model::project::DrawingFile {
                id,
                revision,
                content,
            },
        );
    }
    changed.extend(old.keys().copied());
    if prior != s.manifest.documents {
        s.manifest.addition_order = order;
        s.manifest.sync_display_order();
        changed.push(s.manifest.id);
    }
    let raw = serde_json::to_string(&serde_json::to_string(&b)?)?;
    if b != Book::default() || s.output_job.extensions.contains_key(EXT) {
        let entry = s.output_job.extensions.entry(EXT.into()).or_default();
        if entry.get("book") != Some(&raw) {
            entry.insert("book".into(), raw);
            changed.push(s.output_job.id);
        }
    }
    if !old.is_empty() {
        check_drawing_removal(s, |id| old.contains_key(id))?;
    }
    Ok(changed)
}

/// Both the document PDF and the container print row can select a drawing.
/// A deselected job still owns its references when another job is active.
pub(crate) fn check_drawing_removal(s: &ProjectState, removed: impl Fn(&Id) -> bool) -> Result<()> {
    use eda_model::outputs::Generator::Draftsman;
    let check = |job: &eda_model::OutputJob| -> Result<()> {
        if let Some(raw) = job.extensions.get(EXT).and_then(|e| e.get("book")) {
            let book: Book = serde_json::from_str(&serde_json::from_str::<String>(raw)?)?;
            ensure!(
                !(book.drawing_pdf && s.drawings.is_empty())
                    && !book.drawing_output.selected.iter().any(&removed),
                "Change the drawing selection or disable the last drawing PDF in Output Job {} and save before removing this drawing",
                job.name
            );
        }
        Ok(())
    };
    check(&s.output_job)?;
    if let Some(layout) = &s.output_job.layout {
        for (_, job) in &layout.inactive {
            check(job)?;
        }
        for (profile, name) in crate::release::jobs(s) {
            if let PrintSettings::Drawing {
                document: Some(id), ..
            } = print_settings(&profile, Draftsman)?
            {
                ensure!(
                    !removed(&id),
                    "Change the Draftsman print source in Output Job {name} and save before removing this drawing"
                );
            }
        }
    }
    Ok(())
}
pub(crate) fn job_files(s: &ProjectState) -> Result<Vec<(String, Vec<u8>)>> {
    let b = Book::read(s)?;
    let mut out = vec![];
    if b.schematic_pdf {
        out.push(("Schematics.pdf".into(), pdf(&schematics(s, &b.schematic)?)?));
    }
    if b.board_pdf {
        out.push(("PCB.pdf".into(), pdf(&[board::print(s, &b.board)?])?));
    }
    if b.drawing_pdf {
        out.extend(b.drawing_output.files(&b, s)?);
    }
    Ok(out)
}
impl Drawing {
    pub fn template(&self) -> Result<Vec<u8>> {
        self.check()?;
        let mut d = self.clone();
        d.id = Id::nil();
        d.source.clear();
        for sh in &mut d.sheets {
            sh.id = Id::nil();
        }
        d.title = "Drawing".into();
        d.author.clear();
        d.number.clear();
        d.revision.clear();
        d.variant = None;
        for v in d.fields.values_mut() {
            v.clear();
        }
        for o in d.sheets.iter_mut().flat_map(|s| &mut s.items) {
            o.references.clear();
            o.last_lines.clear();
            o.projection.reference = None;
            o.iso_variant = None;
            o.captions.overrides.clear();
            if o.kind == Kind::Revisions {
                o.text.clear();
                o.start = 0;
                o.rows = 0;
                o.table_id = 0;
            }
            for a in &mut o.anchors {
                if !matches!(a.as_str(), "BL" | "BR" | "TL" | "TR") {
                    a.clear();
                }
            }
        }
        Ok(serde_json::to_vec_pretty(&d)?)
    }
    pub fn from_template(s: &ProjectState, bytes: &[u8]) -> Result<Self> {
        Self::from_template_layers(s, bytes, [true; 4])
    }
}
