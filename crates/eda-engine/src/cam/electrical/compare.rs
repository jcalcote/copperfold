use super::*;

#[derive(Clone, Debug, Serialize)]
pub struct Finding {
    pub reason: String,
    pub center: Point,
    pub member: Option<Member>,
}
#[derive(Clone, Debug, Serialize)]
pub struct Comparison {
    pub status: &'static str,
    pub split_nets: Vec<String>,
    pub shorted_groups: Vec<usize>,
    pub different: Vec<Finding>,
    pub missing: Vec<Finding>,
    pub labels: Vec<String>,
    /// Per extracted group, zero-based record indices in the reference.
    pub terminals: Vec<Vec<usize>>,
}
impl Comparison {
    pub fn summary(&self) -> String {
        format!(
            "Opens (split nets) · {}   Shorts (joined groups) · {}   Missing or ambiguous · {}",
            self.split_nets.len(),
            self.shorted_groups.len(),
            self.missing.len()
        )
    }
}
impl Terminal {
    pub fn description(&self) -> String {
        format!(
            "{} {}.{} A{:02} R{:03} S{} · {:.6} × {:.6} drill {:.6} mm",
            self.net
                .as_ref()
                .map_or_else(|| "unconnected".into(), |s| format!("{s:?}")),
            self.reference,
            self.pin,
            self.face,
            self.rotation,
            self.mask,
            self.width as f64 / MM as f64,
            self.height as f64 / MM as f64,
            self.hole as f64 / MM as f64
        )
    }
    fn fits(&self, l: &Layer, f: &Feature, role: Role, tick: i64) -> bool {
        let t = &l.tools[&f.tool];
        let close = |x: i64, y: i64, grid: i64| 2 * (x - y).abs() < tick + grid;
        let [x_tick, y_tick] = t.dimension_ticks_pm;
        let p = f.kind.center();
        if !close(self.center.0, p.0, l.format.tick_pm)
            || !close(self.center.1, p.1, l.format.tick_pm)
        {
            return false;
        }
        if l.drill {
            return self.face == 0 && close(self.hole, t.width, x_tick);
        }
        if self.face != 0 && (self.face == 1) != (role == Role::Top) {
            return false;
        }
        if self.height == 0 {
            return t.shape == "Circle" && close(self.width, t.width, x_tick);
        }
        let relative = (self.rotation as f64 + t.angle).rem_euclid(180.);
        if !matches!(relative, 0. | 90.) {
            return false;
        }
        let (w, h) = if relative == 90. {
            (self.height, self.width)
        } else {
            (self.width, self.height)
        };
        t.shape != "Circle" && close(w, t.width, x_tick) && close(h, t.height, y_tick)
    }
}
impl Snapshot {
    pub fn compare(&self, a: &[Assignment], e: &Extraction) -> Result<Comparison> {
        ensure!(
            e.source == self.source(a)?,
            "stale extraction · extract the current layers and assignments again"
        );
        let ipc = self
            .ipc
            .as_ref()
            .context("No IPC reference. Opens and shorts unchecked.")?;
        let mut result = Comparison {
            status: "Unchecked",
            split_nets: vec![],
            shorted_groups: vec![],
            different: vec![],
            missing: vec![],
            labels: (1..=e.groups.len()).map(|k| format!("Net{k}")).collect(),
            terminals: vec![vec![]; e.groups.len()],
        };
        let mut claimed = BTreeMap::<Member, Vec<usize>>::new();
        let mut candidates = vec![vec![]; ipc.terminals.len()];
        let owner = e
            .groups
            .iter()
            .enumerate()
            .flat_map(|(k, g)| g.iter().map(move |&m| (m, k)))
            .collect::<BTreeMap<_, _>>();
        for (i, (l, v)) in self.layers.iter().zip(a).enumerate() {
            if !v.role.foil() && !l.drill {
                continue;
            }
            for (j, f) in l.features.iter().enumerate() {
                if !matches!(f.kind, Kind::Flash(_) | Kind::Hit(_)) {
                    continue;
                }
                let m = (i, j);
                let entries = claimed.entry(m).or_default();
                for (n, t) in ipc.terminals.iter().enumerate() {
                    if v.role != Role::Nonplated && t.fits(l, f, v.role, ipc.tick_pm) {
                        entries.push(n);
                        candidates[n].push(m)
                    }
                }
                if entries.is_empty() {
                    result.missing.push(Finding {
                        reason: format!("Unverified {} #{} · no IPC witness (possibly omitted N/C or mechanical)", l.name, j + 1),
                        center: f.kind.center(),
                        member: Some(m),
                    });
                }
            }
        }
        for (n, t) in ipc.terminals.iter().enumerate() {
            let members = &candidates[n];
            let groups = members
                .iter()
                .filter_map(|m| owner.get(m))
                .collect::<BTreeSet<_>>();
            let peers = members
                .first()
                .map(|m| claimed[m].as_slice())
                .unwrap_or_default();
            // Coincident copies are interchangeable only when both their
            // records and their physical evidence are indistinguishable.
            let valid = groups.len() == 1
                && peers.len() <= members.len()
                && peers
                    .iter()
                    .all(|&p| ipc.terminals[p] == *t && candidates[p] == *members)
                && members
                    .iter()
                    .all(|m| owner.contains_key(m) && claimed[m] == peers)
                && [Role::Top, Role::Bottom, Role::Through]
                    .into_iter()
                    .all(|role| {
                        let hits = members
                            .iter()
                            .filter(|&&(i, _)| {
                                a[i].role == role
                                    || role == Role::Through && a[i].role == Role::Plated
                            })
                            .collect::<Vec<_>>();
                        let expected = if t.face == 0
                            || role == Role::Top && t.face == 1
                            || role == Role::Bottom && t.face == 2
                        {
                            peers.len()
                        } else {
                            0
                        };
                        hits.len() == expected
                            && hits.windows(2).all(|w| {
                                let (i, j) = *w[0];
                                let (k, h) = *w[1];
                                let first = &self.layers[i].features[j];
                                let second = &self.layers[k].features[h];
                                i == k
                                    && first.tool == second.tool
                                    && first.kind.center() == second.kind.center()
                            })
                    });
            if !valid {
                result.missing.push(Finding {
                    reason: format!(
                        "Missing or ambiguous flash, plated hit or multiplicity · row {} {}",
                        n + 1,
                        t.description()
                    ),
                    center: t.center,
                    member: members.first().copied(),
                });
                continue;
            }
            result.terminals[**groups.first().unwrap()].push(n);
        }
        let mut named = BTreeMap::<&str, Vec<usize>>::new();
        for (k, rows) in result.terminals.iter().enumerate() {
            let m = e.groups[k][0];
            let center = self.layers[m.0].features[m.1].kind.center();
            if rows.is_empty() {
                result.missing.push(Finding {
                    reason: format!("Net{} has no matched terminals", k + 1),
                    center,
                    member: Some(m),
                });
                continue;
            }
            let mut labels = BTreeSet::new();
            for &n in rows {
                let t = &ipc.terminals[n];
                if let Some(name) = &t.net {
                    let groups = named.entry(name).or_default();
                    if groups.last() != Some(&k) {
                        groups.push(k)
                    }
                    labels.insert(format!("{name:?}"));
                } else {
                    labels.insert(format!("N/C #{}", n + 1));
                }
            }
            if labels.len() > 1 {
                result.shorted_groups.push(k);
                for &n in rows {
                    let t = &ipc.terminals[n];
                    result.different.push(Finding {
                        reason: format!(
                            "Short · Net{} joins {} nets · {}",
                            k + 1,
                            labels.len(),
                            t.description()
                        ),
                        center: t.center,
                        member: candidates[n].first().copied(),
                    });
                }
            } else {
                result.labels[k].push_str(&format!(" · {}", labels.first().unwrap()))
            }
        }
        for (name, groups) in named {
            if groups.len() > 1 {
                result.split_nets.push(name.into());
                for k in groups {
                    let n = *result.terminals[k]
                        .iter()
                        .find(|&&n| ipc.terminals[n].net.as_deref() == Some(name))
                        .unwrap();
                    let t = &ipc.terminals[n];
                    result.labels[k] = format!("Net{}", k + 1);
                    result.different.push(Finding {
                        reason: format!(
                            "Open · {name:?} split · Net{} · {}",
                            k + 1,
                            t.description()
                        ),
                        center: t.center,
                        member: candidates[n].first().copied(),
                    })
                }
            }
        }
        result.status = match (
            result.different.is_empty(),
            result.missing.is_empty() && self.issues(a).is_empty() && !ipc.terminals.is_empty(),
        ) {
            (true, true) => "Compared sites agree",
            (true, false) => "Incomplete · unverified",
            (false, true) => "Different nets",
            (false, false) => "Different nets · incomplete",
        };
        Ok(result)
    }
}
