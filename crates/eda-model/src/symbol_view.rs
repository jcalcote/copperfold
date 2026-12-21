//! Library authoring options. No placed schematic or electrical semantics.
use serde::{Deserialize, Serialize};
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Options {
    pub metric: bool,
    pub snap: bool,
    pub visible: bool,
    pub snap_step: i64,
    pub visible_step: i64,
    pub border: bool,
    pub border_color: [u8; 3],
    pub paper: [u8; 3],
    pub designator: bool,
    pub comment: bool,
    pub hidden: bool,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            metric: false,
            snap: true,
            visible: true,
            snap_step: 1_000_000,
            visible_step: 1_000_000,
            border: true,
            border_color: [38, 70, 106],
            paper: [255, 255, 232],
            designator: true,
            comment: true,
            hidden: false,
        }
    }
}
impl Options {
    pub fn validate(&self) -> Result<(), String> {
        if [self.snap_step, self.visible_step]
            .into_iter()
            .all(|n| (1..=393_700_787).contains(&n))
        {
            Ok(())
        } else {
            Err("Grid spacing must be at least one native unit and at most 1000 mm".into())
        }
    }
    pub fn cycle(&mut self, reverse: bool) {
        let presets: &[i64] = if self.metric {
            &[98425, 196850, 393701, 984252]
        } else {
            &[100000, 500000, 1000000]
        };
        self.snap_step = if reverse {
            *presets
                .iter()
                .rev()
                .find(|&&v| v < self.snap_step)
                .unwrap_or(presets.last().unwrap())
        } else {
            *presets
                .iter()
                .find(|&&v| v > self.snap_step)
                .unwrap_or(&presets[0])
        };
    }
}
