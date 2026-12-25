use super::*;
use Role::*;

fn by_name(name: &str) -> Assignment {
    let key = name.to_ascii_lowercase();
    let stem = key
        .strip_suffix(".gbr")
        .or_else(|| key.strip_suffix(".drl"))
        .unwrap_or(&key);
    let mut a = Assignment::default();
    a.role = match stem {
        "top_copper" => Top,
        "bottom_copper" => Bottom,
        s if s.starts_with("inner_") && s.ends_with("_copper") => Inner,
        "board_outline" => Profile,
        "top_mask" => TopMask,
        "bottom_mask" => BottomMask,
        "top_paste" => TopPaste,
        "bottom_paste" => BottomPaste,
        "top_silkscreen" => TopLegend,
        "bottom_silkscreen" => BottomLegend,
        s if s.starts_with("mechanical_") => Mechanical,
        "plated" => Through,
        "nonplated" => Nonplated,
        s => match s.split("-l").collect::<Vec<_>>().as_slice() {
            [kind, i, j] if matches!(*kind, "micro" | "plated") => {
                a.first = i.parse().unwrap_or(0);
                a.last = j.parse().unwrap_or(0);
                if *kind == "micro" { Laser } else { Plated }
            }
            _ => Unknown,
        },
    };
    a
}
impl Layer {
    fn detected(&self) -> Assignment {
        let mut a = by_name(&self.name);
        if self.drill != matches!(a.role, Through | Plated | Laser | Nonplated) {
            a = Assignment::default()
        }
        if let Some((role, order)) = self.x2 {
            a.role = role;
            a.order = order
        } else if !self.drill && a.role == Unknown {
            let role = by_name(&self.title).role;
            if !matches!(role, Through | Laser | Plated | Nonplated) {
                a.role = role
            }
        }
        a
    }
}
impl Snapshot {
    pub fn assignments(&self) -> Vec<Assignment> {
        let mut v = self.layers.iter().map(Layer::detected).collect::<Vec<_>>();
        let n = v.iter().filter(|a| a.role.foil()).count();
        for a in &mut v {
            match a.role {
                Through | Nonplated => {
                    a.first = 1;
                    a.last = n
                }
                Top if a.order == 0 => a.order = 1,
                Bottom if a.order == 0 => a.order = n,
                Inner if a.order == 0 && n == 3 => a.order = 2,
                _ => (),
            }
        }
        v
    }
    pub fn issues(&self, v: &[Assignment]) -> Vec<Issue> {
        let mut issues = vec![];
        let n = v.iter().filter(|a| a.role.foil()).count();
        let mut stack = BTreeMap::new();
        let mut valid = true;
        if n < 2
            || [Top, Bottom]
                .iter()
                .any(|r| v.iter().filter(|a| a.role == *r).count() != 1)
        {
            issues.push(Issue {
                layer: None,
                feature: None,
                reason: "Load or assign exactly one top and bottom foil".into(),
            });
            valid = false
        }
        for (i, (l, a)) in self.layers.iter().zip(v).enumerate() {
            let mut flag = |s: &str| {
                issues.push(Issue {
                    layer: Some(i),
                    feature: None,
                    reason: s.to_owned(),
                })
            };
            let original = l.detected();
            let name = by_name(&l.name);
            let title = by_name(&l.title);
            if !matches!(a.role, Unknown | Mechanical | Inner | Plated | Laser)
                && v[..i].iter().any(|other| other.role == a.role)
            {
                flag("Duplicate role. Check Layers and remove ambiguous files before reloading")
            }
            if matches!(a.role, Plated | Laser)
                && v[..i].iter().any(|other| {
                    other.role == a.role && other.first == a.first && other.last == a.last
                })
            {
                flag(
                    "Duplicate NC program for the same technology and span. Check Layers Sets and reload",
                )
            }
            if matches!(name.role, Inner | Mechanical)
                && title.role == name.role
                && !Path::new(&l.name)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .is_some_and(|s| s.eq_ignore_ascii_case(&l.title))
            {
                flag(
                    "Filename and G04 logical layer identity disagree. Check source names and reload",
                )
            }
            if a.role == Unknown {
                flag("Assign a layer type")
            }
            if l.x2
                .is_some_and(|(r, k)| r != a.role || r.foil() && k != a.order)
            {
                flag("Assignment contradicts X2. Restore file function and order")
            }
            if name.role != Unknown && name.role != a.role
                || title.role != Unknown && title.role != a.role
            {
                flag("Filename or title conflicts with role. Check source and reload")
            }
            if a.role.foil()
                && (!(1..=n).contains(&a.order)
                    || stack.insert(a.order, i).is_some()
                    || match a.role {
                        Top => a.order != 1,
                        Bottom => a.order != n,
                        _ => a.order == 1 || a.order == n,
                    })
            {
                flag("Missing, duplicate or misplaced foil. Confirm Layers Order");
                valid = false
            }
            if l.drill {
                if a.first == 0
                    || a.last > n
                    || a.first >= a.last
                    || matches!(a.role, Through | Nonplated) && (a.first != 1 || a.last != n)
                    || a.role == Laser && a.last - a.first != 1
                {
                    flag(
                        "Invalid span. Check contiguous endpoints, through limits and laser adjacency",
                    )
                }
                if matches!(original.role, Plated | Laser)
                    && (original.first != a.first || original.last != a.last)
                {
                    flag("Span conflicts with NC filename. Check Layers Sets")
                }
            }
        }
        if !valid {
            return issues;
        }
        for (&order, &index) in &stack {
            let foil = &self.layers[index];
            let mut lands = BTreeMap::new();
            let mut clear = false;
            for f in &foil.features {
                clear |= f.clear;
                if let Kind::Flash(p) = f.kind
                    && !f.clear
                {
                    // Index both axes. A packed column must not be scanned
                    // once per hit, even when every X coordinate is identical.
                    lands
                        .entry(p.0)
                        .or_insert_with(BTreeMap::new)
                        .entry(p.1)
                        .or_insert_with(Vec::new)
                        .push(&foil.tools[&f.tool])
                }
            }
            for (i, (l, a)) in self.layers.iter().zip(v).enumerate() {
                if !l.drill
                    || !matches!(a.role, Through | Plated | Laser)
                    || !(a.first == order || a.last == order)
                {
                    continue;
                }
                // Each format contributes half a least-significant increment.
                // A full tick of displacement on identical grids is always visible.
                let tol = (foil.format.tick_pm + l.format.tick_pm) / 2
                    - i64::from(foil.format.tick_pm == l.format.tick_pm);
                for (j, f) in l.features.iter().enumerate() {
                    let p = f.kind.center();
                    let mut matched = false;
                    let mut contained = false;
                    let candidates = lands.range(p.0 - tol..=p.0 + tol).flat_map(|(&x, column)| {
                        column
                            .range(p.1 - tol..=p.1 + tol)
                            .map(move |(&y, tools)| (Point(x, y), tools))
                    });
                    for (c, tools) in candidates {
                        matched = true;
                        let d = l.tools[&f.tool].width;
                        contained = tools.iter().any(|t| match f.kind {
                            Kind::Slot(a, b) => t.covers(c, a, d) && t.covers(c, b, d),
                            _ => t.covers(c, p, d),
                        });
                        if contained {
                            break;
                        }
                    }
                    let reason = if !matched {
                        "no matching flash center. Eccentric lands require manual containment review"
                    } else if !contained {
                        "tool extends outside flash"
                    } else if clear {
                        "inconclusive due to clear operations"
                    } else {
                        continue;
                    };
                    issues.push(Issue {
                        layer: Some(i),
                        feature: Some(j),
                        reason: format!("L{order} {reason}. Check registration and source"),
                    })
                }
            }
        }
        issues
    }
}
