//! View-local assembly captions. The PCB placement ID survives a designator change.
use super::*;
use std::collections::{BTreeMap, HashMap};

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CaptionPosition {
    #[default]
    TopLeft,
    Top,
    TopRight,
    Left,
    Center,
    Right,
    BottomLeft,
    Bottom,
    BottomRight,
    Fit,
    Silkscreen,
    Assembly,
    Manual,
}
impl CaptionPosition {
    pub const OPTIONS: [(Self, &'static str); 13] = [
        (Self::TopLeft, "Top Left"),
        (Self::Top, "Top"),
        (Self::TopRight, "Top Right"),
        (Self::Left, "Left"),
        (Self::Center, "Center"),
        (Self::Right, "Right"),
        (Self::BottomLeft, "Bottom Left"),
        (Self::Bottom, "Bottom"),
        (Self::BottomRight, "Bottom Right"),
        (Self::Fit, "Center/Fit"),
        (Self::Silkscreen, "Silkscreen"),
        (Self::Assembly, "Assembly Drawing"),
        (Self::Manual, "Manual"),
    ];
}
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct CaptionStyle {
    pub position: CaptionPosition,
    pub hidden: bool,
    pub offset: XY,
    pub rotation: u16,
    pub height: Option<f64>,
    pub color: [u8; 3],
}
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Captions {
    pub defaults: CaptionStyle,
    pub overrides: BTreeMap<Id, CaptionStyle>,
    pub bom: bool,
}
impl Captions {
    pub(super) fn is_default(&self) -> bool {
        self == &Self::default()
    }
    pub fn style(&self, id: Id) -> CaptionStyle {
        self.overrides.get(&id).copied().unwrap_or(self.defaults)
    }
    pub(super) fn valid(&self) -> bool {
        self.overrides.values().chain([&self.defaults]).all(|s| {
            s.offset.iter().all(|n| n.abs() <= 10000.)
                && s.rotation < 360
                && s.rotation.is_multiple_of(90)
                && s.height.is_none_or(|h| (0.1..=100.).contains(&h))
        })
    }
}
#[derive(Debug, Clone)]
pub struct CaptionGeometry {
    pub height: f64,
    pub view: Id,
    pub component: Id,
    pub name: String,
    pub center: XY,
    pub body: [XY; 2],
    pub at: XY,
    pub rotation: u16,
    pub bounds: [XY; 2],
    pub visible: bool,
    pub image: Id,
}

pub(super) fn draw(
    page: &mut Page,
    s: &ProjectState,
    o: &Object,
    bodies: crate::assembly_drawing::Bodies,
    frames: &mut pdf::Frames,
    editor: bool,
) -> Result<()> {
    use CaptionPosition::*;
    let board = board::Board::new(s, o.bottom)?;
    let (origin, z) = views::placement(board, o);
    let project = |[x, y]: XY| {
        [
            origin[0] + (x - board.origin[0]) * z,
            origin[1] + (y - board.origin[1]) * z,
        ]
    };
    let rows = if o.captions.bom {
        crate::assembly::bom_for(s, crate::assembly::job_variant(s), true)
    } else {
        vec![]
    };
    let numbers: HashMap<_, _> = rows
        .iter()
        .enumerate()
        .flat_map(|(i, r)| r.designators.iter().map(move |d| (d.as_str(), i + 1)))
        .collect();
    let footprints: HashMap<_, _> = s.footprints.footprints.iter().map(|f| (f.id, f)).collect();
    for c in s.pcb.components.iter().filter(|c| c.bottom == o.bottom) {
        let Some(bounds) = bodies.get(&c.id) else {
            continue;
        };
        let body = bounds.map(project);
        let [[x0, y0], [x1, y1]] = body;
        let center = board.point(crate::geometry::P {
            x: c.position.x as f64,
            y: c.position.y as f64,
        });
        let center = [origin[0] + center[0] * z, origin[1] + center[1] * z];
        let style = o.captions.style(c.id);
        let mut visible = !style.hidden;
        let value = if o.captions.bom {
            numbers.get(c.designator.as_str()).map_or_else(
                || {
                    visible = false;
                    String::new()
                },
                usize::to_string,
            )
        } else {
            c.designator.clone()
        };
        let mut h = style.height.unwrap_or(1.1 * z);
        let mut rotation = style.rotation;
        let mut at = match style.position {
            Manual => [center[0] + style.offset[0], center[1] + style.offset[1]],
            Silkscreen | Assembly => {
                let source = if style.position == Silkscreen {
                    let l = crate::legend::editable_style(c);
                    visible &= l.visible;
                    Some((l.offset, l.height, l.rotation))
                } else if let Some(refs) = &c.fab_references {
                    refs.iter().find(|r| !r.opposite).map(|r| {
                        visible &= r.visible;
                        (r.offset, r.height, r.rotation)
                    })
                } else {
                    footprints
                        .get(&c.footprint_id)
                        .and_then(|fp| {
                            fp.details.drawings.iter().find(|d| {
                                d.layer == "F.Fab"
                                    && matches!(
                                        d.text.as_deref(),
                                        Some(".Designator" | "REF**" | "${REFERENCE}" | "%R")
                                    )
                                    && d.height > 0
                            })
                        })
                        .and_then(|d| Some((*d.points.first()?, d.height, d.rotation)))
                };
                if let Some((offset, height, angle)) = source {
                    let local = crate::geometry::rotate(offset, c.rotation, c.bottom);
                    h = height as f64 * MM * z;
                    rotation = (angle % 360
                        + if c.bottom {
                            360 - c.rotation % 360
                        } else {
                            c.rotation % 360
                        })
                        % 360;
                    [
                        center[0] + local.x as f64 * MM * z * if c.bottom { -1. } else { 1. },
                        center[1] - local.y as f64 * MM * z,
                    ]
                } else {
                    if visible {
                        page.warnings.push(format!(
                            "{} has no assembly designator. Choose another caption position.",
                            c.designator
                        ));
                    }
                    visible = false;
                    center
                }
            }
            pos => {
                let units = value.chars().count().max(1) as f64 * 0.62;
                if pos == Fit {
                    h = h.min((x1 - x0) / units).min(y1 - y0);
                }
                let width = h * units;
                let x = match pos {
                    Left => x0 - width - 0.25 * z,
                    Right => x1 + 0.25 * z,
                    TopLeft | BottomLeft => x0,
                    TopRight | BottomRight => x1 - width,
                    _ => (x0 + x1 - width) * 0.5,
                };
                let y = match pos {
                    Top | TopLeft | TopRight => y0 - 0.25 * z,
                    Bottom | BottomLeft | BottomRight => y1 + h + 0.25 * z,
                    _ => (y0 + y1) * 0.5 + h * 0.35,
                };
                [x, y]
            }
        };
        if !visible {
            at = center;
        }
        let [x, y] = at;
        page.captions.push(CaptionGeometry {
            height: h,
            view: o.id,
            component: c.id,
            name: c.designator.clone(),
            center,
            body,
            at,
            rotation,
            bounds: [at; 2],
            visible,
            image: Id::new_v4(),
        });
        if !visible {
            continue;
        }
        let start = page.svg.len();
        let [r, g, b] = style.color;
        let _ = write!(
            page.svg,
            r##"<g transform="translate({x} {y}) rotate(-{rotation})"><text x="0" y="0" font-size="{h}" fill="#{r:02x}{g:02x}{b:02x}">{}</text></g>"##,
            escape(&value)
        );
        frames.caption(page, start);
        if editor {
            page.svg.truncate(start);
        }
    }
    Ok(())
}
