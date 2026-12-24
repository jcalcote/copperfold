//! Electrical-only project symbols. Keep the symbol and model in the native
//! library so every placement has a stable source even when offline.
use super::*;
use crate::library::authoring;
use eda_model::{Symbol, schematic::SymbolStroke};
use spice::{SpiceAsset, discover};

pub const GENERICS: &[&str] = &[
    "OpAmp",
    "Resistor",
    "Capacitor",
    "Inductor",
    "Diode",
    "NPN",
    "PNP",
    "NJF",
    "PJF",
    "NMOS",
    "PMOS",
    "Switch",
];
pub const AMPLIFIER: &str = "CF_POWERED_AMP";
pub const LIMITS: &str = "Ideal voltage output. Linear gain clipped at VEE and VCC. DC rails only. No supply current, bandwidth, slew or output current limit.";
pub const WARNING: &str = "Virtual · replace with a physical part before PCB update or release";
pub fn blocker(state: &ProjectState) -> Option<String> {
    let ids: BTreeSet<_> = state
        .symbols
        .symbols
        .iter()
        .filter(|s| s.simulation_only())
        .map(|s| s.id)
        .collect();
    let names: Vec<_> = state
        .schematic
        .components
        .iter()
        .filter(|c| ids.contains(&c.symbol_id))
        .map(|c| c.designator.as_str())
        .collect();
    (!names.is_empty()).then(|| format!("{} · {WARNING}", names.join(", ")))
}
pub fn amplifier(gain: &str) -> Result<SpiceAsset> {
    let gain = spice::analysis_number(gain)?;
    ensure!(gain > 0., "Enter positive gain");
    Ok(discover(
        "OpAmp.mdl",
        &format!(
            "* {LIMITS}\n.subckt {AMPLIFIER} PLUS MINUS OUT VCC VEE PARAMS: GAIN={gain:e}
R1 PLUS MINUS 100MEG
B1 OUT 0 V=max(V(VEE),min(V(VCC),V(PLUS,MINUS)*{{GAIN}}))
.ends"
        ),
    )?
    .remove(0))
}
pub(super) fn rails(s: &Setup, nets: &[&String], reference: &str) -> Result<()> {
    let mut dc = BTreeMap::from([(&s.ground, 0.)]);
    for _ in 0..s.sources.len() {
        for src in s
            .sources
            .iter()
            .filter(|v| v.enabled && !v.current && !v.sine && !v.pulse && v.pattern.is_empty())
        {
            if let Some(v) = dc.get(&src.negative) {
                dc.insert(&src.positive, v + src.dc);
            } else if let Some(v) = dc.get(&src.positive) {
                dc.insert(&src.negative, v - src.dc);
            }
        }
    }
    let positive = dc
        .get(nets[3])
        .with_context(|| format!("{reference} · connect VCC to a DC voltage source"))?;
    let negative = dc
        .get(nets[4])
        .with_context(|| format!("{reference} · connect VEE to a DC voltage source"))?;
    ensure!(positive > negative, "{reference} · VCC must exceed VEE");
    Ok(())
}
pub fn generic(name: &str) -> Result<(Symbol, String)> {
    if let Some((key, value)) = match name {
        "Resistor" => Some(("r", "100K")),
        "Capacitor" => Some(("c", "112p")),
        "Inductor" => Some(("l", "10u")),
        _ => None,
    } {
        let mut s = stock(key)?;
        init(&mut s, name, key.to_ascii_uppercase().as_str(), None, None);
        s.import
            .as_mut()
            .unwrap()
            .parameters
            .insert("Simulation Value".into(), value.into());
        return Ok((s, value.into()));
    }
    let asset = match name {
        "OpAmp" => amplifier("1Meg")?,
        "Diode" => discover("Diode.mdl", ".model DGEN D(IS=2p N=1.8 RS=3.3)")?.remove(0),
        "Switch" => discover(
            "Switch.mdl",
            ".model SWGEN SW(VT=2 VH=0.1 RON=10 ROFF=1Meg)",
        )?
        .remove(0),
        "NPN" | "PNP" | "NJF" | "PJF" => discover(
            &format!("{name}.mdl"),
            &format!(".model {name}GEN {name}(IS=1e-14)"),
        )?
        .remove(0),
        _ => {
            let t = super::generic::LIBRARY
                .iter()
                .find(|t| t.name == name)
                .context("Unknown generic")?;
            t.asset(&t.defaults.iter().map(|(_, v)| *v).collect::<Vec<_>>())?
        }
    };
    let mut s = generate(asset, None)?;
    if matches!(name, "NMOS" | "PMOS") {
        let mut discrete = stock(&name.to_lowercase())?;
        discrete.pins.sort_by_key(|p| match p.name.as_str() {
            "D" => 0,
            "G" => 1,
            _ => 2,
        });
        for (i, p) in discrete.pins.iter_mut().enumerate() {
            p.number = (i + 1).to_string()
        }
        discrete.import = s.import;
        s = discrete;
    }
    s.name = name.into();
    Ok((s, if name == "OpAmp" { "1Meg" } else { name }.into()))
}
fn stock(key: &str) -> Result<Symbol> {
    let mut part = crate::generic::family(key)
        .context("Unknown device")?
        .draft()
        .part()?;
    authoring::duplicate(&mut part);
    Ok(part.symbol)
}
fn init(
    s: &mut Symbol,
    name: &str,
    prefix: &str,
    asset: Option<SpiceAsset>,
    supplier: Option<&str>,
) {
    s.name = name.into();
    let o = s.import.as_mut().unwrap();
    o.provider = Symbol::SIMULATION.into();
    o.prefix = prefix.into();
    o.device_key = s.id.to_string();
    o.revision = "1".into();
    o.footprint_id = Id::nil();
    o.alternate_footprint_ids.clear();
    o.spice_models = asset.into_iter().collect();
    o.source_notice = supplier.map(str::to_owned);
}
pub fn generate(mut asset: SpiceAsset, supplier: Option<&str>) -> Result<Symbol> {
    let d = spice::definition(&asset)?;
    ensure!(
        (2..=32).contains(&d.terminals.len()),
        "Use 2–32 model terminals"
    );
    let kind = d.kind();
    let prefix = match kind {
        "D" => "D",
        "NPN" | "PNP" => "Q",
        "NJF" | "PJF" => "J",
        "NMOS" | "PMOS" => "M",
        "SW" => "S",
        ".SUBCKT" => "U",
        _ => bail!("Unsupported device {kind}"),
    };
    let mut s = if supplier.is_some() {
        rectangle(&d.terminals)
    } else if kind == ".SUBCKT" {
        if asset == amplifier("1Meg")? {
            amp_symbol()?
        } else {
            rectangle(&d.terminals)
        }
    } else if kind == "SW" {
        let mut s = stock("spst")?;
        s.pins[0].name = "P".into();
        s.pins[1].name = "N".into();
        for (n, name, x) in [(3, "CP", -1_000_000), (4, "CN", 1_000_000)] {
            let mut p = authoring::pin(&n.to_string(), Point::new(x, 2_000_000));
            p.name = name.into();

            s.pins.push(p);
        }
        // Mark independent control terminals, without a conductive-looking link.
        for x in [-1_000_000, 1_000_000] {
            s.artwork
                .push(line(&[(x - 130_000, 815_000), (x + 130_000, 815_000)]));
        }
        s.artwork
            .push(line(&[(-1_000_000, 685_000), (-1_000_000, 945_000)]));
        for p in &s.pins[2..] {
            s.artwork.push(line(&[
                (p.position.x, p.position.y),
                (p.position.x, 1_100_000),
            ]));
        }
        s
    } else {
        let mut s = stock(&match kind {
            "NJF" => "njfet".into(),
            "PJF" => "pjfet".into(),
            _ => kind.to_ascii_lowercase(),
        })?;
        if d.is_mosfet() {
            let body = s
                .artwork
                .iter_mut()
                .find(|g| {
                    g.vertices
                        == [
                            Point::new(-100_000, 0),
                            Point::new(700_000, 0),
                            Point::new(700_000, 700_000),
                        ]
                })
                .context("Missing MOS body")?;
            body.vertices = vec![Point::new(2_000_000, 0), Point::new(-100_000, 0)];
            let mut pin = authoring::pin("4", Point::new(2_000_000, 0));
            pin.name = "B".into();
            s.pins.push(pin);
        }
        s.pins
            .sort_by_key(|p| d.terminals.iter().position(|n| n == &p.name));
        s
    };
    asset.pin_hints.clear();
    for (i, (pin, name)) in s.pins.iter_mut().zip(&d.terminals).enumerate() {
        ensure!(&pin.name == name, "Incorrect generated pin order");
        pin.number = (i + 1).to_string();
        asset.pin_hints.insert(name.clone(), pin.number.clone());
    }
    init(&mut s, &d.name, prefix, Some(asset), supplier);
    if d.name == AMPLIFIER
        && let Some(p) = d.parameters.iter().find(|p| p.name == "GAIN")
    {
        s.import.as_mut().unwrap().parameters.insert(
            "Simulation Value".into(),
            if p.value == 1e6 {
                "1Meg".into()
            } else {
                p.value.to_string()
            },
        );
    }
    Ok(s)
}
fn amp_symbol() -> Result<Symbol> {
    let mut s = stock("opamp")?;
    s.artwork.retain(|g| {
        !s.pins
            .iter()
            .any(|p| p.name == "NC" && g.vertices.first() == Some(&p.position))
    });
    s.pins = [
        (2, "PLUS"),
        (1, "MINUS"),
        (5, "OUT"),
        (6, "VCC"),
        (3, "VEE"),
    ]
    .into_iter()
    .map(|(i, name)| {
        let mut p = s.pins[i].clone();
        p.name = name.into();
        p
    })
    .collect();
    Ok(s)
}
fn line(vertices: &[(i64, i64)]) -> SymbolStroke {
    SymbolStroke {
        ink: Default::default(),
        id: Id::new_v4(),
        vertices: vertices.iter().map(|&(x, y)| Point::new(x, y)).collect(),
        width: 85_000,
        filled: false,
    }
}
fn rectangle(names: &[String]) -> Symbol {
    let mut s = authoring::blank().symbol;
    let w = (names.iter().map(String::len).max().unwrap() as i64 / 2 + 3) * 1_000_000;
    let half = names.len().div_ceil(2);
    let h = half as i64 * 1_000_000;
    s.artwork = vec![line(&[(-w, -h), (w, -h), (w, h), (-w, h), (-w, -h)])];
    s.pin_name_offset = Some(250_000);
    s.pins = names
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let side = if i < half { -1 } else { 1 };
            let y = ((i % half) * 2 + 1) as i64 * 1_000_000 - h;
            let mut p = authoring::pin(&(i + 1).to_string(), Point::new(side * (w + 1_000_000), y));
            p.name = name.clone();
            p.lead = Some(Point::new(-side * 1_000_000, 0));
            p
        })
        .collect();
    s
}
/// Preserve wire endpoints and labels. The user explicitly selects all physical
/// pad numbers. Never change the shared virtual symbol or other placements.
pub(crate) fn replace(
    state: &mut ProjectState,
    id: Id,
    footprint: Id,
    pads: Vec<String>,
) -> Result<crate::commands::ApplyEffects> {
    let c = state
        .schematic
        .components
        .iter_mut()
        .find(|c| c.id == id)
        .context("Missing component")?;
    ensure!(!c.part_options.locked, "Unlock the component first");
    let mut s = state
        .symbols
        .symbols
        .iter()
        .find(|s| s.id == c.symbol_id && s.simulation_only())
        .context("Choose a virtual part")?
        .clone();
    let fp = state
        .footprints
        .footprints
        .iter()
        .find(|f| f.id == footprint)
        .context("Choose a physical footprint")?;
    let required: BTreeSet<_> = fp
        .pads
        .iter()
        .filter(|p| !p.footprint_only)
        .map(|p| &p.number)
        .collect();
    ensure!(
        pads.len() == s.pins.len()
            && required.len() == pads.len()
            && required == pads.iter().collect(),
        "Assign one distinct electrical pad to each terminal"
    );
    s.id = Id::new_v4();
    s.name = format!("{} · {}", s.name, fp.name);
    let o = s.import.as_mut().unwrap();
    o.provider = "copperfold.physical".into();
    o.device_key = s.id.to_string();
    o.footprint_id = footprint;
    for g in &mut s.artwork {
        g.id = Id::new_v4()
    }
    let mapping: BTreeMap<_, _> = s
        .pins
        .iter_mut()
        .zip(pads)
        .map(|(p, n)| {
            p.id = Id::new_v4();
            (std::mem::replace(&mut p.number, n.clone()), n)
        })
        .collect();
    for m in &mut o.spice_models {
        for target in m.pin_hints.values_mut() {
            *target = mapping
                .get(target)
                .context("Unknown model mapping")?
                .clone()
        }
    }
    for nc in &mut c.part_options.no_connect {
        *nc = mapping.get(nc).context("Invalid No Connect")?.clone()
    }
    let mut changed = vec![id, s.id];
    crate::commands::bind_library_pins(&s, fp, id, &mut state.schematic.bindings, &mut changed)?;
    c.symbol_id = s.id;
    c.footprint_id = Some(footprint);
    c.part_options.exclude_from_bom = false;
    state.symbols.symbols.push(s);
    eda_format::project_io::validate_project(state)?;
    Ok((changed, vec![state.symbols.id, state.schematic.id], vec![]))
}
