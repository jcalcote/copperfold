//! Explicit land dimensions and nominal contact positions. No IPC toe or heel assumptions.
use super::*;
use Kind::*;
use Measure::*;
use eda_model::PadShape;

impl super::super::Family {
    pub fn physical_presets(&self) -> Vec<Recipe> {
        let n = self.pins.split_whitespace().count() as u16;
        match self.key {
            "electro" => Recipe::examples().into(),
            "r" => vec![example(Axial, 2), example(Chip, 2)],
            "d" | "rect" | "schottky" | "zener" | "tvs" | "tunnel" => vec![example(AxialDiode, 2)],
            "film" => vec![example(Film, 2)],
            "c" => vec![example(Chip, 2), example(Film, 2)],
            "terminal" => vec![
                example(Terminal, 2),
                example(Terminal, 3),
                example(Terminal, 4),
            ],
            "qfn" => vec![example(Qfn, 16), example(Qfn, 32)],
            _ => self
                .packages
                .split_whitespace()
                .filter_map(|pkg| {
                    if pkg == format!("DIP{n}") {
                        Some(example(Dip, n))
                    } else if pkg == format!("SOIC{n}") {
                        Some(example(Soic, n))
                    } else {
                        None
                    }
                })
                .collect(),
        }
    }
    /// Pick a starting example for this mount. These are illustrative
    /// dimensions, never a claim that the selected stock footprint matches.
    pub fn physical_example(&self, package: &str) -> Option<Recipe> {
        if self.key == "terminal" {
            let pins = package.strip_prefix("Terminal")?.parse::<u16>().ok()?;
            return (2..=64).contains(&pins).then(|| example(Terminal, pins));
        }
        let mut choices = self.physical_presets().into_iter();
        let first = choices.next()?;
        let alternative = match self.key {
            "r" => !package.starts_with("Axial"),
            "c" => package.starts_with("Radial"),
            _ => package.starts_with("SOIC"),
        };
        Some(if alternative {
            choices.next().unwrap_or(first)
        } else {
            first
        })
    }
    pub fn accepts(&self, h: &Housing) -> bool {
        self.physical_presets()
            .iter()
            .any(|p| match (&p.housing, h) {
                (Housing::RadialCan(_), Housing::RadialCan(_)) => true,
                (Housing::Pattern(a), Housing::Pattern(b)) => {
                    a.kind == b.kind && (self.pins == "*" || a.pins == b.pins)
                }
                _ => false,
            })
    }
}

fn example(kind: Kind, pins: u16) -> Recipe {
    let rows = u32::from(pins) / 2;
    let surface = |span_um, length_um, width_um, exposed_um| Lands::Surface {
        span_um,
        length_um,
        width_um,
        exposed_um,
    };
    let holes = Lands::Calculated {
        diametral_allowance_um: 300,
        annular_ring_um: 400,
    };
    let (name, mut dims, lands) = match kind {
        Axial | AxialDiode => {
            let (name, w, d, l) = if kind == Axial {
                ("Axial", 6300, 2500, 600)
            } else {
                ("DO-35", 4000, 2000, 500)
            };
            (
                name.into(),
                vec![(Width, w), (Diameter, d), (Pitch, 10160), (Lead, l)],
                holes,
            )
        }
        Film => (
            "Film".into(),
            vec![
                (Width, 10000),
                (Depth, 5000),
                (Height, 10500),
                (Pitch, 7500),
                (Lead, 600),
            ],
            holes,
        ),
        Chip => (
            "Chip 0603".into(),
            vec![
                (Width, 1600),
                (Depth, 800),
                (Height, 600),
                (ContactLength, 300),
            ],
            surface(1500, 800, 900, 0),
        ),
        Terminal => (
            format!("Terminal {pins}"),
            vec![
                (Width, 5080 * u32::from(pins)),
                (Depth, 9000),
                (Height, 10500),
                (Pitch, 5080),
                (Lead, 800),
                (Thickness, 800),
                (Front, 5500),
            ],
            holes,
        ),
        Dip => (
            format!("DIP-{pins}"),
            vec![
                (Width, 6350),
                (Depth, 2540 * rows),
                (Height, 3500),
                (Pitch, 2540),
                (Span, 7620),
                (Lead, 500),
                (Thickness, 250),
            ],
            holes,
        ),
        Soic => (
            format!("SOIC-{pins}"),
            vec![
                (Width, 3900),
                (Depth, 1270 * rows),
                (Height, 1750),
                (Pitch, 1270),
                (Span, 5400),
                (Lead, 410),
                (ContactLength, 600),
            ],
            surface(5400, 1500, 600, 0),
        ),
        Qfn => {
            let (size, ep) = if pins == 16 {
                (3000, 1500)
            } else {
                (5000, 3000)
            };
            (
                format!("QFN-{pins} + EP"),
                vec![
                    (Width, size),
                    (Depth, size),
                    (Height, 900),
                    (Pitch, 500),
                    (Lead, 250),
                    (ContactLength, 400),
                    (Exposed, ep),
                ],
                surface(size, 800, 250, ep),
            )
        }
    };
    dims.push((Standoff, 0));
    Recipe::new(
        name,
        Housing::Pattern(Pattern {
            kind,
            pins,
            dimensions: dims
                .into_iter()
                .map(|(k, v)| (k, Dimension::nominal(v)))
                .collect(),
        }),
        lands,
    )
}

pub(super) fn generate_pattern(
    recipe: &Recipe,
    p: &Pattern,
    sizing: Option<Sizing>,
) -> Result<Footprint> {
    let Pattern {
        kind,
        pins,
        dimensions: d,
    } = p;
    let n = *pins;
    ensure!(
        match kind {
            Terminal => (2..=64).contains(&n),
            Dip | Soic => (4..=64).contains(&n) && n.is_multiple_of(2),
            Qfn => (8..=128).contains(&n) && n.is_multiple_of(4),
            _ => n == 2,
        },
        "Check package pin count"
    );
    let Housing::Pattern(mut template) = example(*kind, n).housing else {
        unreachable!()
    };
    if *kind == Soic && d.contains_key(&OuterSpan) {
        template.dimensions.remove(&Span);
        template.dimensions.insert(OuterSpan, Dimension::default());
    }
    ensure!(
        d.keys().eq(template.dimensions.keys()),
        "Unexpected or missing package dimensions"
    );
    let nominal = |k: Measure| {
        d[&k]
            .nominal_um
            .with_context(|| format!("Specify nominal {}", k.label()))
    };
    let upper = |k: Measure| {
        d[&k]
            .upper()
            .with_context(|| format!("Specify {}", k.label()))
    };
    // Check the stated limits independently. Keep nominal centers for
    // the generated geometry and the upper envelope for body clearance.
    let lower = |k: Measure| -> Result<u32> {
        let dim = &d[&k];
        dim.min_um
            .or(dim.nominal_um)
            .or(dim.max_um)
            .with_context(|| format!("Specify {}", k.label()))
    };
    let axial = matches!(kind, Axial | AxialDiode);
    let w = upper(Width)?;
    let (depth, h) = if axial {
        let dia = upper(Diameter)?;
        (dia, dia)
    } else {
        (upper(Depth)?, upper(Height)?)
    };
    let stand = upper(Standoff)?;
    let pitch = if *kind == Chip { 0 } else { nominal(Pitch)? };
    let lead = if *kind == Chip { depth } else { upper(Lead)? };
    let mut body_y = 0;
    let mut arrays;
    let mut contact_span = 0;
    let mut windows = None;
    let shape;
    let rows = u32::from(n) / if *kind == Qfn { 4 } else { 2 };
    let run = (rows - 1) * pitch;
    let (min_pitch, max_pitch) = if *kind == Chip {
        (0, 0)
    } else {
        (lower(Pitch)?, upper(Pitch)?)
    };
    let max_run = (rows - 1) * max_pitch;
    if matches!(kind, Dip | Soic | Qfn | Film | Terminal) {
        ensure!(
            min_pitch > lead,
            "Adjacent terminals touch at minimum pitch. Check pitch and lead width limits."
        );
    }
    if matches!(kind, Chip | Soic | Qfn) {
        let lands = if let Some(s) = sizing {
            Lands::Surface {
                span_um: s.applied.span_um,
                length_um: s.applied.length_um,
                width_um: s.applied.width_um,
                exposed_um: 0,
            }
        } else {
            recipe.lands.clone()
        };
        let Lands::Surface {
            span_um: span,
            length_um: len,
            width_um: pad,
            exposed_um: ep,
        } = lands
        else {
            anyhow::bail!("Use surface lands")
        };
        ensure!(
            (1..=500000).contains(&span) && ep <= 50000 && len <= 50000 && pad <= 50000,
            "Check surface land dimensions"
        );
        let l = nominal(ContactLength)?;
        let short = lower(ContactLength)?;
        let long = upper(ContactLength)?;
        // Twice the nearest outer and farthest inner contact edges. Every
        // allowed contact must still reach its land at both span extremes.
        let (outer_min, inner_max) = match kind {
            Chip => (lower(Width)?, i64::from(w) - 2 * i64::from(short)),
            Soic if d.contains_key(&OuterSpan) => (
                lower(OuterSpan)?,
                i64::from(upper(OuterSpan)?) - 2 * i64::from(short),
            ),
            Soic => (
                lower(Span)? + short,
                i64::from(upper(Span)?) - i64::from(short),
            ),
            Qfn => (
                lower(Width)?.min(lower(Depth)?),
                i64::from(w.max(depth)) - 2 * i64::from(short),
            ),
            _ => unreachable!(),
        };
        ensure!(
            outer_min + len > span && inner_max < i64::from(span + len),
            "Contact limits miss the land. Check terminal span, length and land dimensions."
        );
        contact_span = match kind {
            Chip => {
                let width = nominal(Width)?;
                ensure!(2 * long < lower(Width)?, "Terminations meet under chip");
                width - l
            }
            Soic => {
                let (s, min_span) = if d.contains_key(&OuterSpan) {
                    let min_span = lower(OuterSpan)?
                        .checked_sub(long)
                        .context("Check tip-to-tip span")?;
                    (nominal(OuterSpan)? - l, min_span)
                } else {
                    (nominal(Span)?, lower(Span)?)
                };
                ensure!(
                    min_span > w && min_span > long && max_run + lead <= lower(Depth)?,
                    "Check SOIC lead span and body"
                );
                s
            }
            Qfn => {
                let size = nominal(Width)?;
                ensure!(
                    size == nominal(Depth)? && max_run + lead + 2 * long < outer_min,
                    "Check square QFN and corner clearance"
                );
                ensure!(
                    ep > 0 && upper(Exposed)? + 2 * long < outer_min,
                    "Check exposed pad and perimeter contacts"
                );
                // Contact-to-contact and copper-to-copper checks alone miss
                // a short between a contact and a different net's land.
                ensure!(
                    span > len + upper(Exposed)? && outer_min > ep + 2 * long,
                    "Exposed pad reaches a perimeter terminal or land. Check EP side, land length and span."
                );
                ensure!(
                    span > len + run + pad,
                    "QFN lands cross at a corner. Check land span, width and length."
                );
                windows = Some(ep);
                size - l
            }
            _ => unreachable!(),
        };
        ensure!(*kind == Qfn || ep == 0, "Exposed land requires QFN");
        ensure!(
            contact_span.abs_diff(span) < l + len && contact_span > l,
            "Land must overlap its own terminal"
        );
        if *kind != Chip {
            // At the ends of the bank the offset accumulates over half
            // the pitch intervals. Check against the fixed nominal lands.
            let inward = (rows - 1) * (pitch - min_pitch);
            let outward = (rows - 1) * (max_pitch - pitch);
            // End contacts have no outward neighbor.
            let toward_neighbor = inward.max(rows.saturating_sub(3) * (max_pitch - pitch));
            ensure!(
                inward.max(outward) < pad + lower(Lead)?
                    && toward_neighbor + lead + pad < 2 * pitch,
                "Pitch limits allow a contact to miss its land or reach a neighbor."
            );
        }
        let bank = PadArray {
            mount: ArrayMount::Smd,
            shape: PadShape::Rectangle,
            square_first: false,
            width_um: len,
            height_um: pad,
            drill_um: 0,
            ..Default::default()
        };
        arrays = if *kind == Qfn {
            perimeter(n, span, pitch, bank, ep)?
        } else {
            vec![PadArray {
                columns: 2,
                rows: n / 2,
                numbering: ArrayOrder::Counterclockwise,
                pitch_x_um: span,
                pitch_y_um: pitch,
                ..bank
            }]
        };
        shape = TerminalShape::Contact {
            width_um: l,
            depth_um: lead,
        };
    } else {
        shape = if matches!(kind, Terminal | Dip) {
            TerminalShape::FlatLead {
                width_um: lead,
                thickness_um: upper(Thickness)?,
            }
        } else {
            TerminalShape::RoundLead { diameter_um: lead }
        };
        let drill_lead = shape
            .lead_diameter()
            .context("Expected through-hole terminal")?;
        let (hole, land) = through_lands(recipe, drill_lead)?;
        let (cols, lines, span) = match kind {
            Dip => {
                let span = nominal(Span)?;
                ensure!(
                    lower(Span)? > w && max_run + lead <= lower(Depth)?,
                    "Check DIP row span and body"
                );
                (2, n / 2, span)
            }
            Axial | AxialDiode => {
                ensure!(
                    min_pitch >= w + 2 * lead,
                    "Allow at least one lead diameter per axial bend"
                );
                (2, 1, pitch)
            }
            Terminal | Film => {
                ensure!(
                    (u32::from(n) - 1) * max_pitch + lead <= lower(Width)?,
                    "Pins extend beyond the body"
                );
                if *kind == Terminal {
                    let front = nominal(Front)?;
                    let t = upper(Thickness)?;
                    ensure!(
                        2 * lower(Front)? >= t && 2 * upper(Front)? + t <= 2 * lower(Depth)?,
                        "Pin row outside body"
                    );
                    body_y = depth as i32 / 2 - front as i32;
                } else {
                    ensure!(lower(Depth)? >= lead, "Body too shallow for leads");
                }
                (n, 1, pitch)
            }
            _ => unreachable!(),
        };
        arrays = vec![PadArray {
            columns: cols,
            rows: lines,
            pitch_x_um: span,
            pitch_y_um: pitch,
            width_um: land,
            height_um: land,
            drill_um: hole,
            square_first: !matches!(kind, Axial | Film),
            numbering: if *kind == Dip {
                ArrayOrder::Counterclockwise
            } else {
                ArrayOrder::Rows
            },
            ..Default::default()
        }];
    }
    arrays[0].body = Some(PackageBody {
        width_um: w,
        height_um: depth,
        y_um: body_y,
        courtyard_um: sizing.map_or(recipe.courtyard_um, |s| s.applied.courtyard_um),
        clearance_um: recipe.silk_clearance_um,
        mark: if matches!(kind, Film | Axial | Chip) {
            PackageMark::None
        } else {
            PackageMark::PinOne
        },
        ..Default::default()
    });
    let mut fp = materialize(recipe, &arrays)?;
    if let Some(ep) = windows {
        crate::library::packages::exposed_windows(&mut fp, native_um(ep), 2, 200)?;
    }
    let envelope = Body3d {
        center: Point::new(
            0,
            i64::from(body_y.signum()) * native_um(body_y.unsigned_abs()),
        ),
        width: native_um(w),
        depth: native_um(depth),
        height: native_um(h),
        standoff: native_um(stand),
        cylindrical: false,
    };
    ensure!(envelope.valid(), "Invalid mounted envelope");
    let mut terminals = Vec::new();
    for (i, pad) in fp.pads.iter().enumerate() {
        let mut center = pad.position;
        let mut contact = shape.clone();
        if i == usize::from(n) {
            let side = nominal(Exposed)?;
            contact = TerminalShape::Contact {
                width_um: side,
                depth_um: side,
            };
        } else if contact_span > 0 {
            let half = crate::library::authoring::mm(f64::from(contact_span) / 2000.);
            if *kind == Qfn && (i / rows as usize) % 2 == 1 {
                center.y = center.y.signum() * half;
                contact = TerminalShape::Contact {
                    width_um: lead,
                    depth_um: nominal(ContactLength)?,
                };
            } else {
                center.x = center.x.signum() * half;
            }
        }
        terminals.push(eda_model::physical::Terminal {
            pad_number: pad.number.clone(),
            center,
            shape: contact,
        });
    }
    fp.name = format!(
        "{} {:.3} × {:.3} H{:.3} mm · {}",
        recipe.designation,
        w as f64 / 1000.,
        depth as f64 / 1000.,
        (h + stand) as f64 / 1000.,
        recipe.revision
    );
    if let Some(s) = sizing {
        fp.name.push_str(&format!(
            " · {}{}",
            s.label(),
            if s.overridden { " · Override" } else { "" }
        ));
    }
    fp.details.physical = Some(Box::new(PhysicalPackage {
        recipe: recipe.clone(),
        envelope,
        terminals,
    }));
    Ok(fp)
}

/// Top view, down the left edge first, then across the bottom, up the right and back along the top.
pub(crate) fn perimeter(
    n: u16,
    span: u32,
    pitch: u32,
    bank: PadArray,
    ep: u32,
) -> Result<Vec<PadArray>> {
    ensure!(
        span.is_multiple_of(2),
        "Use an even number of µm for opposing QFN land span"
    );
    let offset = (span / 2) as i32;
    let mut arrays = vec![];
    for (i, (x_um, y_um)) in [(-offset, 0), (0, -offset), (offset, 0), (0, offset)]
        .into_iter()
        .enumerate()
    {
        arrays.push(PadArray {
            rows: n / 4,
            pitch_y_um: pitch,
            x_um,
            y_um,
            rotation: i as u16 * 90,
            first: (1 + i * n as usize / 4).to_string(),
            ..bank.clone()
        });
    }
    if ep > 0 {
        arrays.push(PadArray {
            first: (n + 1).to_string(),
            width_um: ep,
            height_um: ep,
            ..bank
        });
    }
    Ok(arrays)
}
