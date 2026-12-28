//! Portable Width rules bind by unique names. No project IDs cross the file boundary.
use anyhow::{Context, Result, ensure};
use eda_model::{
    Id, Layer, Microns, Pcb, ProjectState,
    routing::{DEFAULT_SET, Policy, Rule, RuleSet},
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct File {
    format: String,
    pub sets: Vec<Group>,
    pub widths: Vec<Width>,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Group {
    pub name: String,
    pub disabled: bool,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Width {
    pub name: String,
    pub owner: String,
    pub priority: usize,
    pub disabled: bool,
    width: [Option<Microns>; 3],
    #[serde(deserialize_with = "explicit_scope")]
    net: Option<String>,
    #[serde(deserialize_with = "explicit_scope")]
    class: Option<String>,
    #[serde(deserialize_with = "explicit_scope")]
    component: Option<String>,
    excluded: Vec<String>,
    #[serde(deserialize_with = "explicit_scope")]
    layer: Option<(Layer, String)>,
}
// Absence is ambiguous and must not broaden a scope. The portable
// representation uses an explicit JSON null for unrestricted conditions.
fn explicit_scope<'de, T: Deserialize<'de>, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Option<T>, D::Error> {
    Option::deserialize(d)
}
const FORMAT: &str = "Copperfold Width rules 1";
fn named<T: Copy>(name: &str, items: impl Iterator<Item = (T, String)>) -> Result<T> {
    let mut rows = items.filter(|(_, n)| n.to_lowercase() == name.to_lowercase());
    let id = rows
        .next()
        .with_context(|| format!("Missing scope · {name}"))?
        .0;
    ensure!(
        !name.trim().is_empty() && rows.next().is_none(),
        "Ambiguous scope · {name}"
    );
    Ok(id)
}
impl Width {
    pub fn summary(&self) -> String {
        format!(
            "#{} {} · {} · {} · {} µm · {} · {} · {} · {} · exclusions [{}]",
            self.priority,
            self.owner,
            self.name,
            if self.disabled { "Disabled" } else { "Enabled" },
            self.width
                .map(|v| v.map_or("—".into(), |x| x.to_string()))
                .join(" / "),
            self.net.as_deref().unwrap_or("All nets"),
            self.class.as_deref().unwrap_or("All classes"),
            self.component.as_deref().unwrap_or("All components"),
            self.layer.as_ref().map_or("All layers", |(_, n)| n),
            self.excluded.join(", ")
        )
    }
    fn bind(&self, p: &Pcb, policy: &Policy) -> Result<Rule> {
        let net = |n: &String| named(n, p.nets.iter().map(|v| (v.id, v.name.clone())));
        let component = self
            .component
            .as_ref()
            .map(|n| named(n, p.components.iter().map(|c| (c.id, c.designator.clone()))))
            .transpose()?;
        let class = self
            .class
            .as_ref()
            .map(|n| {
                named(
                    n,
                    policy
                        .classes
                        .iter()
                        .enumerate()
                        .map(|(i, c)| (i, c.name.clone())),
                )
                .map(|i| policy.classes[i].name.clone())
            })
            .transpose()?;
        let layer = if let Some((kind, title)) = &self.layer {
            let b = &p.board;
            let l = named(title, b.layers().into_iter().map(|l| (l, b.title(l))))?;
            ensure!(
                l == *kind && b.signal(l),
                "Incompatible signal layer · {title}"
            );
            Some(l)
        } else {
            None
        };
        Ok(Rule {
            id: Some(Id::new_v4()),
            name: self.name.clone(),
            disabled: self.disabled,
            width: Some(self.width),
            net: self.net.as_ref().map(net).transpose()?,
            exclude_nets: self.excluded.iter().map(net).collect::<Result<_>>()?,
            layer,
            class,
            component,
            ..Default::default()
        })
    }
}
pub fn owner(policy: &Policy, id: Option<Id>) -> &str {
    policy.group(id).map_or(DEFAULT_SET, |s| &s.name)
}
pub fn export(p: &Pcb, policy: &Policy, indices: &BTreeSet<usize>) -> Result<File> {
    ensure!(!indices.is_empty(), "Select a set or Width rules");
    policy.validate(p).map_err(anyhow::Error::msg)?;
    let mut file = File {
        format: FORMAT.into(),
        sets: vec![],
        widths: vec![],
    };
    for set in std::iter::once(None).chain(policy.sets.iter().map(|v| Some(v.id))) {
        if indices
            .iter()
            .any(|&i| policy.rules.get(i).is_some_and(|r| r.set == set))
        {
            file.sets.push(Group {
                name: owner(policy, set).into(),
                disabled: policy.group(set).is_some_and(|s| s.disabled),
            });
        }
    }
    for &i in indices {
        let r = policy.rules.get(i).context("Selection changed")?;
        ensure!(
            policy.portable(p, r),
            "{} is a protected or mixed rule. Select independent Width rules only.",
            r.name
        );
        let net = |id: Id| p.nets.iter().find(|n| n.id == id).unwrap().name.clone();
        let w = Width {
            name: r.name.clone(),
            owner: owner(policy, r.set).into(),
            priority: i + 1,
            disabled: r.disabled,
            width: r.width.unwrap(),
            net: r.net.map(net),
            component: r.component.map(|id| {
                p.components
                    .iter()
                    .find(|c| c.id == id)
                    .unwrap()
                    .designator
                    .clone()
            }),
            excluded: r.exclude_nets.iter().copied().map(net).collect(),
            class: r.class.clone(),
            layer: r.layer.map(|l| (l, p.board.title(l))),
        };
        w.bind(p, policy)?;
        file.widths.push(w);
    }
    Ok(file)
}
#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub enum Action {
    #[default]
    Add,
    Matching,
    Replace,
}
#[derive(Clone, PartialEq, Default)]
pub enum Target {
    #[default]
    All,
    Existing(Option<Id>),
    New(String),
}
#[derive(Default)]
pub struct Options {
    pub target: Target,
    pub actions: BTreeMap<String, Action>,
    pub omit: BTreeSet<usize>,
}
pub fn suffix(name: &str, names: impl Iterator<Item = String>) -> String {
    let used = names.map(|n| n.to_lowercase()).collect::<BTreeSet<_>>();
    for i in 1.. {
        let tail = format!("_{i}");
        let mut base = name;
        while base.len() + tail.len() > 128 {
            base = &base[..base.char_indices().last().unwrap().0];
        }
        let n = format!("{base}{tail}");
        if !used.contains(&n.to_lowercase()) {
            return n;
        }
    }
    unreachable!()
}
pub fn duplicate(policy: &mut Policy, id: Id) -> Result<Id> {
    let mut group = policy.group(Some(id)).context("Select a user set")?.clone();
    group.name = suffix(&group.name, policy.sets.iter().map(|s| s.name.clone()));
    group.id = Id::new_v4();
    group.force = false;
    for i in (0..policy.rules.len()).rev() {
        let mut r = policy.rules[i].clone();
        if r.set != Some(id) {
            continue;
        }
        r.name = suffix(&r.name, policy.rules.iter().map(|r| r.name.clone()));
        r.set = Some(group.id);
        r.id = Some(Id::new_v4());
        policy.rules.insert(i + 1, r);
    }
    let new = group.id;
    policy.sets.push(group);
    Ok(new)
}
pub fn preview(
    state: &ProjectState,
    policy: &Policy,
    file: &File,
    options: &Options,
) -> Result<(Policy, Vec<String>)> {
    ensure!(
        file.format == FORMAT,
        "Incompatible file. Choose Copperfold Width rules 1."
    );
    let p = &state.pcb;
    let mut next = policy.clone();
    let mut log = vec![];
    let mut groups = BTreeSet::new();
    let mut mapping = BTreeMap::new();
    let mut bound = vec![];
    let mut priority = 0;
    let mut names = BTreeSet::new();
    let valid = |n: &str| {
        !n.is_empty() && n.trim() == n && n.len() <= 128 && !n.chars().any(char::is_control)
    };
    for w in &file.widths {
        ensure!(
            valid(&w.name) && names.insert(w.name.to_lowercase()) && w.priority > priority,
            "Invalid or duplicate rule name or priority"
        );
        priority = w.priority;
        bound.push(w.bind(p, policy)?);
    }
    let mut validation = policy.clone();
    validation.rules = bound.clone();
    validation.validate(p).map_err(anyhow::Error::msg)?;
    for group in &file.sets {
        ensure!(
            valid(&group.name)
                && groups.insert(group.name.to_lowercase())
                && !group.name.eq_ignore_ascii_case("All Rules")
                && (!group.name.eq_ignore_ascii_case(DEFAULT_SET) || !group.disabled),
            "Invalid or duplicate rule set"
        );
        ensure!(
            file.widths.iter().any(|w| w.owner == group.name),
            "Empty source set"
        );
        if !file
            .widths
            .iter()
            .enumerate()
            .any(|(i, w)| w.owner == group.name && !options.omit.contains(&i))
        {
            continue;
        }
        let target = match &options.target {
            Target::All => group.name.clone(),
            Target::Existing(id) => {
                ensure!(
                    id.is_none() || policy.group(*id).is_some(),
                    "Missing target"
                );
                owner(policy, *id).into()
            }
            Target::New(name) => {
                ensure!(
                    !name.eq_ignore_ascii_case(DEFAULT_SET)
                        && !policy
                            .sets
                            .iter()
                            .any(|g| g.name.to_lowercase() == name.to_lowercase()),
                    "New name already exists"
                );
                name.clone()
            }
        };
        let action = options
            .actions
            .get(&group.name)
            .copied()
            .unwrap_or_default();
        let existing = next
            .sets
            .iter()
            .find(|s| s.name.to_lowercase() == target.to_lowercase());
        let dest = if existing.is_some() || target.eq_ignore_ascii_case(DEFAULT_SET) {
            let dest = existing.map(|s| s.id);
            ensure!(
                !mapping.values().any(|&(id, _)| id == dest),
                "Select a single source set for this destination"
            );
            let force = existing.is_some_and(|s| s.force);
            if action != Action::Add {
                ensure!(
                    !force,
                    "Clear Force Batch Check and save before replacing {}",
                    target
                );
                ensure!(
                    policy
                        .rules
                        .iter()
                        .filter(|r| r.set == dest)
                        .all(|r| policy.portable(p, r)),
                    "Protected members in {target}"
                );
            }
            if action == Action::Replace {
                let count = next.rules.iter().filter(|r| r.set == dest).count();
                log.push(format!("Remove all {count} members in {target}"));
                next.rules.retain(|r| r.set != dest);
            }
            log.push(format!(
                "{} to {} · {action:?} · retain {} · Force {}",
                group.name,
                target,
                if existing.is_some_and(|s| s.disabled) {
                    "Disabled"
                } else {
                    "Enabled"
                },
                if force { "On" } else { "Off" }
            ));
            dest
        } else {
            let id = Id::new_v4();
            next.sets.push(RuleSet {
                id,
                name: target.clone(),
                disabled: group.disabled,
                force: false,
            });
            log.push(format!(
                "{} to new {} · {} · Force Off",
                group.name,
                target,
                if group.disabled {
                    "Disabled"
                } else {
                    "Enabled"
                }
            ));
            Some(id)
        };
        mapping.insert(group.name.clone(), (dest, action));
    }
    ensure!(!mapping.is_empty(), "Choose rules to import");
    // Reserve the rest of the file's names so an earlier suffix cannot
    // accidentally be replaced by a later matching row.
    for (i, (w, mut rule)) in file.widths.iter().zip(bound).enumerate() {
        ensure!(
            file.sets.iter().any(|g| g.name == w.owner),
            "Unknown rule set"
        );
        if options.omit.contains(&i) {
            log.push(format!("Omit {}", w.name));
            continue;
        }
        let (dest, action) = mapping[&w.owner];
        rule.set = dest;
        if let Some(slot) = next
            .rules
            .iter()
            .position(|r| r.name.to_lowercase() == rule.name.to_lowercase())
        {
            if action == Action::Matching && next.rules[slot].set == dest {
                log.push(format!("Replace #{} {}", slot + 1, w.name));
                next.rules[slot] = rule;
                continue;
            }
            rule.name = suffix(
                &rule.name,
                next.rules
                    .iter()
                    .map(|r| r.name.clone())
                    .chain(names.iter().cloned()),
            );
        }
        log.push(format!(
            "{} to #{} {}",
            w.name,
            next.rules.len() + 1,
            rule.name
        ));
        next.rules.push(rule);
    }
    next.validate(p).map_err(anyhow::Error::msg)?;
    let mut trial = state.clone();
    trial.pcb.board.routing = next.clone();
    crate::requirements::board(&trial).map_err(anyhow::Error::msg)?;
    Ok((next, log))
}
