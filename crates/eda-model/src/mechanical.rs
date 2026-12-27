//! Board-owned mechanical objects. A link stores a basename and accepted
//! snapshot only. The user's local choice of trusted source never travels.
use crate::{Id, Point};
use serde::{Deserialize, Serialize};

#[derive(Default, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Assembly {
    pub bodies: Vec<FreeBody>,
    pub rules: Vec<Clearance>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FreeBody {
    pub id: Id,
    pub name: String,
    pub filename: String,
    pub contents: String,
    pub linked: bool,
    pub position: Point,
    pub bottom: bool,
    pub rotation_mdeg: [i32; 3],
    pub mirror: [bool; 2],
    pub standoff_um: i32,
    pub opacity: u8,
    pub hidden: bool,
    pub locked: bool,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Scope {
    #[default]
    All,
    Occurrence(Id),
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Clearance {
    pub name: String,
    pub scopes: [Scope; 2],
    pub horizontal_um: i32,
    pub vertical_um: i32,
    pub infinite: bool,
    pub boundary: bool,
    pub exclude_missing: bool,
    pub show_distances: bool,
}
impl Clearance {
    pub fn matches(&self, a: Id, b: Id) -> bool {
        let matches = |s: Scope, id| s == Scope::All || s == Scope::Occurrence(id);
        let [x, y] = self.scopes;
        matches(x, a) && matches(y, b) || matches(y, a) && matches(x, b)
    }
    pub fn disabled(&self) -> bool {
        self.horizontal_um < 0 || (!self.infinite && self.vertical_um < 0)
    }
}
impl Assembly {
    pub fn empty(&self) -> bool {
        self.bodies.is_empty() && self.rules.is_empty()
    }
    pub fn validate(&self) -> Result<(), String> {
        let mut ids = std::collections::HashSet::new();
        let mut names = std::collections::HashSet::new();
        let valid_name =
            |s: &str| !s.trim().is_empty() && s.len() <= 255 && !s.contains(char::is_control);
        if self.bodies.len() > 1024
            || self.rules.len() > 256
            || self.bodies.iter().map(|b| b.contents.len()).sum::<usize>() > 128 * 1024 * 1024
        {
            return Err("Maximum 1024 free bodies, 128 MiB of snapshots and 256 rules".into());
        }
        for body in &self.bodies {
            if body.id.is_nil()
                || !ids.insert(body.id)
                || !valid_name(&body.name)
                || !valid_name(&body.filename)
                || body.filename.contains(['/', '\\', ':'])
                || !body.filename.rsplit_once('.').is_some_and(|(_, ext)| {
                    ext.eq_ignore_ascii_case("step") || ext.eq_ignore_ascii_case("stp")
                })
                || body.contents.is_empty()
                || body.opacity > 100
                || body.position.x.unsigned_abs() > 390_000_000_000
                || body.position.y.unsigned_abs() > 390_000_000_000
                || body
                    .rotation_mdeg
                    .iter()
                    .any(|a| a.unsigned_abs() > 360_000_000)
                || body.standoff_um.unsigned_abs() > 1_000_000_000
            {
                return Err("Invalid 3D body identifier, filename, placement or display".into());
            }
        }
        for r in &self.rules {
            if !valid_name(&r.name)
                || !names.insert(r.name.trim().to_lowercase())
                || r.scopes
                    .iter()
                    .any(|s| matches!(s,Scope::Occurrence(id) if id.is_nil()))
            {
                return Err("Use unique, nonempty rule names and valid scopes".into());
            }
        }
        Ok(())
    }
}
