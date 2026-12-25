//! Detached CAM data. No project, plot writer or manifest is consulted.
//! Coordinates and dimensions are signed integer picometres.
mod decode;
mod ipc;
pub use ipc::*;
mod electrical;
pub use electrical::*;
mod registration;
use anyhow::{Context, Result, ensure};
use serde::Serialize;
use std::{
    collections::BTreeMap,
    fs,
    io::Read,
    path::{Path, PathBuf},
};
/// Standard center-line and circular primitives, rotating all centers
/// and outlines about the aperture origin. Dimensions precede the angle.
pub(crate) const TURN_MACROS: &str = "%AMTurnRect*
21,1,$1,$2,0,0,$3*%
%AMTurnOval*
$4=($1-$2)/2*
21,1,$4x2,$2,0,0,$3*
1,1,$2,$4,0,$3*
1,1,$2,0-$4,0,$3*%
%AMTurnRound*
$5=$1/2-$3*
$6=$2/2-$3*
21,1,$1,$6x2,0,0,$4*
21,1,$5x2,$2,0,0,$4*
1,1,$3x2,$5,$6,$4*
1,1,$3x2,0-$5,$6,$4*
1,1,$3x2,$5,0-$6,$4*
1,1,$3x2,0-$5,0-$6,$4*%
";
pub const MM: i64 = 1_000_000_000;
pub const INCH: i64 = 25_400_000_000;
#[derive(Clone, Copy, Debug, Default, Serialize, PartialEq, Eq, PartialOrd, Ord)]
pub struct Point(pub i64, pub i64);
impl Point {
    fn cross(self, p: Self) -> i128 {
        self.0 as i128 * p.1 as i128 - self.1 as i128 * p.0 as i128
    }
    pub fn midpoint(self, b: Self) -> Self {
        Self((self.0 + b.0) / 2, (self.1 + b.1) / 2)
    }
}
#[derive(Clone, Copy, Default, Debug, Serialize)]
pub struct Format {
    pub whole: u32,
    pub decimal: u32,
    pub unit_pm: i64,
    pub tick_pm: i64,
    pub suppression: &'static str,
}
#[derive(Clone, Debug, Serialize)]
pub struct Aperture {
    pub angle: f64,
    pub dimension_ticks_pm: [i64; 2],
    pub shape: &'static str,
    pub width: i64,
    pub height: i64,
    pub radius: i64,
}
impl Aperture {
    // Erode the rounded rectangle by the disk radius, including the case
    // where the disk is larger than the corner.
    fn covers(&self, c: Point, p: Point, d: i64) -> bool {
        let r = (2 * self.radius - d).max(0);
        if self.angle != 0. {
            let (sin, cos) = self.angle.to_radians().sin_cos();
            let (x, y) = ((p.0 - c.0) as f64, (p.1 - c.1) as f64);
            let dx = (2. * (x * cos + y * sin).abs() - (self.width - d - r) as f64).max(0.);
            let dy = (2. * (y * cos - x * sin).abs() - (self.height - d - r) as f64).max(0.);
            return dx.hypot(dy) <= r as f64;
        }
        let x = (2 * (p.0 - c.0).abs() - self.width + d + r).max(0) as i128;
        let y = (2 * (p.1 - c.1).abs() - self.height + d + r).max(0) as i128;
        x * x + y * y <= (r as i128).pow(2)
    }
}
#[derive(Clone, Debug, Serialize)]
pub enum Kind {
    Hit(Point),
    Slot(Point, Point),
    Stroke(Point, Point),
    Flash(Point),
    Region(Vec<Point>),
}
impl Kind {
    pub fn center(&self) -> Point {
        match *self {
            Self::Hit(a) | Self::Flash(a) => a,
            Self::Slot(a, b) | Self::Stroke(a, b) => a.midpoint(b),
            Self::Region(_) => {
                let (a, b) = self.bounds();
                a.midpoint(b)
            }
        }
    }
    fn bounds(&self) -> (Point, Point) {
        let (a, b) = match *self {
            Self::Hit(a) | Self::Flash(a) => return (a, a),
            Self::Slot(a, b) | Self::Stroke(a, b) => (a, b),
            Self::Region(ref pts) => {
                return pts.iter().fold((pts[0], pts[0]), |(mut a, mut b), p| {
                    a.0 = a.0.min(p.0);
                    a.1 = a.1.min(p.1);
                    b.0 = b.0.max(p.0);
                    b.1 = b.1.max(p.1);
                    (a, b)
                });
            }
        };
        (
            Point(a.0.min(b.0), a.1.min(b.1)),
            Point(a.0.max(b.0), a.1.max(b.1)),
        )
    }
}
#[derive(Clone, Debug, Serialize)]
pub struct Feature {
    pub kind: Kind,
    pub tool: u32,
    pub clear: bool,
}
impl Feature {
    pub fn bounds(&self, l: &Layer) -> (Point, Point) {
        let (mut a, mut b) = self.kind.bounds();
        if let Some(t) = l.tools.get(&self.tool) {
            let (s, c) = t.angle.to_radians().sin_cos();
            let (w, h) = (
                (t.width - 2 * t.radius) as f64 / 2.,
                (t.height - 2 * t.radius) as f64 / 2.,
            );
            let x = (w * c.abs() + h * s.abs()).ceil() as i64 + t.radius;
            let y = (w * s.abs() + h * c.abs()).ceil() as i64 + t.radius;
            a.0 -= x;
            a.1 -= y;
            b.0 += x;
            b.1 += y;
        }
        (a, b)
    }
    pub fn contains(&self, l: &Layer, p: Point) -> bool {
        match self.kind {
            Kind::Hit(c) | Kind::Flash(c) => l.tools[&self.tool].covers(c, p, 0),
            Kind::Slot(a, b) | Kind::Stroke(a, b) => {
                let (dx, dy) = ((b.0 - a.0) as f64, (b.1 - a.1) as f64);
                let (x, y) = ((p.0 - a.0) as f64, (p.1 - a.1) as f64);
                let t = ((x * dx + y * dy) / (dx * dx + dy * dy).max(1.)).clamp(0., 1.);
                (x - t * dx).hypot(y - t * dy) <= l.tools[&self.tool].radius as f64
            }
            Kind::Region(ref pts) => {
                let mut inside = false;
                let mut a = *pts.last().unwrap();
                for &b in pts {
                    let cross = Point(b.0 - a.0, b.1 - a.1).cross(Point(p.0 - a.0, p.1 - a.1));
                    if cross == 0
                        && (a.0.min(b.0)..=a.0.max(b.0)).contains(&p.0)
                        && (a.1.min(b.1)..=a.1.max(b.1)).contains(&p.1)
                    {
                        return true;
                    }
                    if (a.1 > p.1) != (b.1 > p.1) && (cross > 0) == (b.1 > a.1) {
                        inside = !inside
                    }
                    a = b
                }
                inside
            }
        }
    }
}
#[derive(Clone, Copy, Debug, Serialize, Default, PartialEq, Eq)]
pub enum Role {
    #[default]
    Unknown,
    Top,
    Inner,
    Bottom,
    Profile,
    Mechanical,
    TopMask,
    BottomMask,
    TopPaste,
    BottomPaste,
    TopLegend,
    BottomLegend,
    Through,
    Plated,
    Laser,
    Nonplated,
}
impl Role {
    pub fn foil(self) -> bool {
        matches!(self, Self::Top | Self::Bottom | Self::Inner)
    }
}
#[derive(Clone, Copy, Default, Debug, Serialize, PartialEq, Eq)]
pub struct Assignment {
    pub role: Role,
    pub order: usize,
    pub first: usize,
    pub last: usize,
}
#[derive(Default, Clone, Debug, Serialize)]
pub struct Layer {
    pub path: PathBuf,
    pub name: String,
    pub drill: bool,
    pub title: String,
    pub x2: Option<(Role, usize)>,
    pub negative: bool,
    pub format: Format,
    pub tools: BTreeMap<u32, Aperture>,
    pub features: Vec<Feature>,
    bytes: usize,
}
impl Layer {
    pub fn candidates(&self, p: Point) -> Vec<usize> {
        let mut v = vec![];
        for (i, f) in self.features.iter().enumerate().rev() {
            if f.contains(self, p) {
                if f.clear {
                    break;
                }
                v.push(i)
            }
        }
        v
    }
}
#[derive(Default, Clone, Debug, Serialize)]
pub struct Snapshot {
    pub ipc: Option<Reference>,
    pub layers: Vec<Layer>,
    pub skipped: Vec<PathBuf>,
}
#[derive(Clone, Debug, Serialize)]
pub struct Issue {
    pub layer: Option<usize>,
    pub feature: Option<usize>,
    pub reason: String,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    Folder { gerber: bool, drill: bool },
    Gerber,
    Drill,
    Netlist,
    Refresh,
}
pub fn plan(folder: &Path) -> Result<Vec<PathBuf>> {
    ensure!(
        folder.symlink_metadata()?.is_dir(),
        "select a regular directory"
    );
    let mut paths = vec![];
    for entry in fs::read_dir(folder)? {
        ensure!(paths.len() < 512, "folder exceeds 512 entries");
        paths.push(entry?.path());
    }
    paths.sort();
    Ok(paths)
}
impl Snapshot {
    /// Merge a selection checked against this snapshot by load.
    pub fn append(&mut self, next: Self) {
        let absolute = |p: &PathBuf| std::path::absolute(p).unwrap_or_else(|_| p.clone());
        let mut selected = next
            .layers
            .iter()
            .map(|l| absolute(&l.path))
            .collect::<std::collections::BTreeSet<_>>();
        if let Some(ipc) = next.ipc {
            selected.insert(absolute(&ipc.path));
            self.ipc = Some(ipc);
        }
        self.skipped.retain(|p| !selected.contains(&absolute(p)));
        self.layers.extend(next.layers);
    }
    pub fn load(paths: &[PathBuf], input: Input, existing: Option<&Self>) -> Result<Self> {
        ensure!(paths.len() <= 512, "too many paths");
        let mut s = Self::default();
        let mut bytes: usize = existing
            .into_iter()
            .flat_map(|s| &s.layers)
            .map(|l| l.bytes)
            .sum();
        let prior = existing.and_then(|s| s.ipc.as_ref());
        bytes += prior.map_or(0, |r| r.bytes);
        let mut count: usize = existing
            .into_iter()
            .flat_map(|s| &s.layers)
            .map(|l| l.features.len())
            .sum();
        for path in paths {
            ensure!(
                path.to_str().is_some(),
                "Unsupported non-UTF-8 path {path:?}"
            );
            let ext = path
                .extension()
                .and_then(|v| v.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let drill = ext == "drl";
            if let Input::Folder { gerber, drill: nc } = input {
                if !(ext == "ipc" || (drill && nc) || (ext == "gbr" && gerber)) {
                    s.skipped.push(path.clone());
                    continue;
                }
            } else {
                ensure!(
                    matches!(
                        (ext.as_str(), input),
                        ("ipc", Input::Netlist | Input::Refresh)
                            | ("gbr", Input::Gerber | Input::Refresh)
                            | ("drl", Input::Drill | Input::Refresh)
                    ),
                    "{}: unexpected file type",
                    path.display()
                )
            }
            let name = path
                .file_name()
                .and_then(|s| s.to_str())
                .context("unsupported filename")?
                .to_owned();
            ensure!(
                ext == "ipc" || s.layers.len() + existing.map_or(0, |s| s.layers.len()) < 128,
                "layer limit exceeded"
            );
            ensure!(
                !existing
                    .into_iter()
                    .flat_map(|s| &s.layers)
                    .chain(&s.layers)
                    .any(|l| l.name.eq_ignore_ascii_case(&name)),
                "{}: duplicate filename",
                path.display()
            );
            let result = (|| -> Result<()> {
                if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
                    ensure!(
                        dir.symlink_metadata()?.is_dir(),
                        "directory link or changed folder"
                    );
                }
                let m = path.symlink_metadata()?;
                ensure!(m.is_file(), "links and special files are unsupported");
                ensure!(m.len() <= 8_388_608, "file exceeds 8 MiB");
                let mut data = String::new();
                let len = fs::File::open(path)?
                    .take(8_388_609)
                    .read_to_string(&mut data)?;
                bytes += len;
                ensure!(
                    len <= 8_388_608 && bytes <= 33_554_432,
                    "CAM byte limit exceeded"
                );
                if ext == "ipc" {
                    ensure!(
                        s.ipc.is_none() && prior.is_none(),
                        "duplicate IPC reference"
                    );
                    s.ipc = Some(Reference::read(path, &data)?);
                    return Ok(());
                }
                let mut l = Layer {
                    path: path.clone(),
                    name,
                    drill,
                    bytes: len,
                    ..Layer::default()
                };
                decode::read(&mut l, &data)?;
                count += l.features.len();
                ensure!(count <= 250_000, "feature limit exceeded");
                s.layers.push(l);
                Ok(())
            })();
            result.with_context(|| path.display().to_string())?;
        }
        ensure!(
            !s.layers.is_empty() || s.ipc.is_some(),
            "no selected .gbr, .drl or .ipc files"
        );
        Ok(s)
    }
}
