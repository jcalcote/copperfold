use super::*;
use crate::cross_references::{self as refs, Index};
use eda_model::{
    Component,
    schematic::{
        DrawingKind, FillStyle, PortFacing, PowerStyle, SymbolText, TextAnchor, ZoneOrigin,
    },
};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Expansions {
    pub designator: bool,
    pub labels: bool,
    pub terminals: bool,
    pub sheet: bool,
    pub document: bool,
}
impl Default for Expansions {
    fn default() -> Self {
        Self {
            designator: true,
            labels: false,
            terminals: false,
            sheet: false,
            document: false,
        }
    }
}
pub fn schematic_choices(s: &ProjectState, physical: bool) -> Result<Vec<(Id, String)>> {
    if physical {
        let n = crate::numbering::load(&s.manifest, &s.schematic)?;
        Ok(crate::numbering::rows(&n, &s.manifest, &s.schematic, true)?
            .into_iter()
            .map(|r| (r.id, r.path))
            .collect())
    } else {
        let mut pages = s.schematic.sheets.iter().collect::<Vec<_>>();
        pages.sort_by_key(|p| p.file.is_some());
        Ok(pages.into_iter().map(|p| (p.id, p.name.clone())).collect())
    }
}
const NET: &str = "#132a9c";
pub fn schematics(s: &ProjectState, print: &Print) -> Result<Vec<Page>> {
    s.manifest
        .require(&[eda_model::DocumentKind::Schematic])
        .map_err(anyhow::Error::msg)?;
    render(s, print, None, None)
}
/// Render only the requested page, retaining the print set's numbering and total.
pub fn schematic_page(s: &ProjectState, print: &Print, index: usize) -> Result<Page> {
    render(s, print, Some(index), None)?
        .pop()
        .context("No such schematic page")
}
/// Adjacent pages and expansion changes share one immutable compiled graph.
/// Holding the source prevents address reuse and invalidates on a new snapshot.
#[derive(Default)]
pub struct SchematicPreview {
    snapshot: Option<(std::sync::Arc<ProjectState>, Index)>,
}
impl SchematicPreview {
    pub fn page(
        &mut self,
        s: &std::sync::Arc<ProjectState>,
        print: &Print,
        index: usize,
    ) -> Result<Page> {
        let compiled = print.physical.is_some() || refs::Settings::read(&s.manifest).automatic;
        if compiled
            && self
                .snapshot
                .as_ref()
                .is_none_or(|(source, _)| !std::sync::Arc::ptr_eq(source, s))
        {
            let n = crate::numbering::load(&s.manifest, &s.schematic)?;
            self.snapshot = Some((s.clone(), Index::build(s, &n)?));
        }
        let cached = self.snapshot.as_ref().filter(|_| compiled).map(|(_, v)| v);
        render(s, print, Some(index), cached)?
            .pop()
            .context("No such schematic page")
    }
}
fn render(
    s: &ProjectState,
    print: &Print,
    only: Option<usize>,
    cached: Option<&Index>,
) -> Result<Vec<Page>> {
    let sch = &s.schematic;
    let numbering = if s
        .manifest
        .extensions
        .contains_key(crate::numbering::SECTION)
    {
        crate::numbering::load(&s.manifest, sch)?
    } else {
        Default::default()
    };
    eda_model::schematic::validate_images(sch.sheets.iter().flat_map(|s| &s.graphics))?;
    let lettering = crate::directives::display_overrides(s);
    let physical = print.physical.is_some();
    let references = refs::Settings::read(&s.manifest);
    let numbering = if physical && numbering.compiled_order.is_empty() {
        crate::numbering::load(&s.manifest, sch)?
    } else {
        numbering
    };
    let built;
    let index = if let Some(index) = cached {
        index
    } else {
        built = if physical || references.automatic {
            Index::build(s, &numbering)?
        } else {
            Index::default()
        };
        &built
    };
    let choices = if physical {
        index.pages.iter().map(|r| (r.id, r.path.clone())).collect()
    } else {
        schematic_choices(s, false)?
    };
    let mut sheets: Vec<_> = choices
        .into_iter()
        .filter(|(id, _)| print.sheets.is_empty() || print.sheets.contains(id))
        .collect();
    ensure!(
        !sheets.is_empty() && (print.sheets.is_empty() || sheets.len() == print.sheets.len()),
        "Selected sheet missing or repeated. Review the Data Source and selected pages."
    );
    if !print.sheets.is_empty() {
        sheets.sort_by_key(|(id, _)| print.sheets.iter().position(|v| v == id));
    }
    let source = |id| if physical { index.row(id).sheet } else { id };
    let expand = print.physical.unwrap_or_default();
    let numbers = sheets
        .iter()
        .enumerate()
        .map(|(i, (id, _))| {
            let compiled = expand.sheet.then(|| numbering.compiled.get(id)).flatten();
            (
                *id,
                compiled
                    .or_else(|| numbering.numbers.get(&source(*id)))
                    .cloned()
                    .unwrap_or_else(|| (i + 1).to_string()),
            )
        })
        .collect();
    let captions = index.captions(s, physical, &numbers);
    let mut parts = HashMap::new();
    if physical {
        for (c, package, tab, designator) in crate::channels::physical_occurrences(sch) {
            let scope = crate::channels::drawing_scope(sch, tab);
            parts.insert((scope, c.id), (package, designator));
        }
    }

    // Hash-set iteration order must not change previews or manufacturing outputs.
    let mut dots = crate::connectivity::schematic_junctions(s);
    dots.extend(sch.junctions.iter().map(|j| (j.sheet_id, j.position)));
    dots.sort_unstable_by_key(|(id, p)| (*id, p.x, p.y));
    dots.dedup();
    let leads = crate::alignment::PinLeads::new(sch);
    let mut pages = vec![];
    for (i, (page_id, title)) in sheets.iter().enumerate() {
        let page_id = *page_id;
        let sheet = sch
            .sheets
            .iter()
            .find(|p| p.id == source(page_id))
            .context("Missing sheet")?;
        let scope = physical
            .then(|| index.scopes.get(&page_id).copied())
            .flatten();
        let drawing = |id| scope.map_or(id, |v| crate::channels::scoped(v, id));
        let expanded = |id| index.names.get(&drawing(id));
        let caption = |t: &eda_model::schematic::SheetTerminal| {
            if expand.terminals
                && let Some(name) = expanded(t.id)
            {
                name.clone()
            } else {
                t.caption()
            }
        };
        let child_id = |sym: &eda_model::schematic::SheetSymbol| {
            if physical {
                refs::child(page_id, sym)
            } else {
                sym.child
            }
        };
        if only.is_some_and(|n| n != i) {
            continue;
        }
        let dims = [sheet.width as f64 * MM, sheet.height as f64 * MM];
        let (size, origin, z) = print.layout(dims).map_err(|e| {
            anyhow::anyhow!("{} — {e} Reduce margins or scale and retry.", sheet.name)
        })?;
        let mut p = Page::new(title.clone(), size, print.color);
        p.id = Some(page_id);
        p.group(origin, z);
        let file = s
            .manifest
            .documents
            .iter()
            .find(|d| d.id == sch.file_id(sheet))
            .map(|d| d.path.rsplit('/').next().unwrap_or(&d.path))
            .unwrap_or("Schematic");
        let mut fields = crate::numbering::resolve(
            &s.manifest,
            sheet,
            file,
            (i + 1, sheets.len()),
            &numbering,
            expand.sheet.then_some(page_id),
        );
        if expand.sheet != expand.document {
            let doc = crate::numbering::resolve(
                &s.manifest,
                sheet,
                file,
                (i + 1, sheets.len()),
                &numbering,
                expand.document.then_some(page_id),
            );
            fields.page.document_number = doc.page.document_number;
            for (src, field, resolved) in [
                (&sheet.page.title, &mut fields.page.title, doc.page.title),
                (
                    &sheet.page.drawn_by,
                    &mut fields.page.drawn_by,
                    doc.page.drawn_by,
                ),
                (
                    &sheet.page.revision,
                    &mut fields.page.revision,
                    doc.page.revision,
                ),
            ] {
                if src.eq_ignore_ascii_case("=DocumentNumber") {
                    *field = resolved
                }
            }
        }
        p.border(&fields.page, dims, &fields.pagination, fields.file_number);
        let areas: Vec<_> = sheet
            .directives
            .iter()
            .filter_map(|d| match &d.kind {
                eda_model::directives::Kind::Blanket(b) if !b.collapsed => Some(b.graphic(d.color)),
                _ => None,
            })
            .collect();
        for g in &sheet.graphics {
            if let Some(i) = &g.image {
                let ([x, y], [w, h]) = i.placement(g);
                let _ = write!(
                    p.svg,
                    r#"<g transform="translate({x} {y}) rotate({}) scale({} 1)"><image x="{}" y="{}" width="{w}" height="{h}" preserveAspectRatio="none" xlink:href="data:image/png;base64,{}"/></g>"#,
                    i.turn,
                    if i.reflected { -1 } else { 1 },
                    -w / 2.,
                    -h / 2.,
                    i.png()?
                );
                Page::figure(&mut p, g);
            }
        }
        for g in sheet
            .graphics
            .iter()
            .filter(|g| g.image.is_none())
            .chain(&areas)
        {
            Page::figure(&mut p, g);
        }
        for t in &sheet.notes {
            if t.sheet.is_some() {
                p.sheet_annotation(t, sheet, drawing(sheet.id))
            } else {
                p.note(t, xy(t.position), 0);
            }
        }
        for b in &sheet.buses {
            p.path(
                &b.vertices.iter().copied().map(xy).collect::<Vec<_>>(),
                &b.color.map(rgb).unwrap_or_else(|| NET.into()),
                b.width_um as f64 / 1000.,
                "none",
            );
        }
        for wire in sch.wires.iter().filter(|w| w.sheet_id == sheet.id) {
            let color = wire.color.map(rgb).unwrap_or_else(|| NET.into());
            p.path(
                &wire.vertices.iter().copied().map(xy).collect::<Vec<_>>(),
                &color,
                f64::from(wire.width_um.unwrap_or(250)) / 1000.,
                "none",
            );
        }
        for &(_, point) in dots.iter().filter(|(id, _)| *id == sheet.id) {
            p.circle(xy(point), 0.55, NET, NET);
        }
        for c in sch.components.iter().filter(|c| c.sheet_id == sheet.id) {
            if let Some((package, name)) = parts.get(&(scope, c.id)) {
                let mut copy = c.clone();
                copy.package_id = Some(*package);
                if expand.designator {
                    copy.designator.clone_from(name);
                }
                p.component(s, &copy, &leads)?;
            } else {
                p.component(s, c, &leads)?;
            }
        }
        // Keep manually justified labels above the sheet fill. Automatic
        // placement additionally avoids these rectangles in LabelLayout.
        let exact = s.manifest.exact_names();
        if exact {
            for sym in &sheet.symbols {
                let [w, h] = xy(sym.dimensions());
                p.rect(xy(sym.position), [w, h], "#385837", "#dbebbc");
            }
        }
        let mut layout = LabelLayout::default();
        for l in sch.labels.iter().filter(|l| l.sheet_id == sheet.id) {
            let mut copy;
            let l = if expand.labels
                && let Some(name) = expanded(l.id)
            {
                copy = l.clone();
                copy.name.clone_from(name);
                &copy
            } else {
                l
            };
            let [x, y] = xy(l.position);
            let mut at = [x, y - 0.45];
            if let Some(power) = &l.power {
                use PowerStyle::*;
                let color = l.color.map(rgb).unwrap_or_else(|| RED.into());
                let custom = crate::power::Layout::new(power, &l.name);
                if power.style == Custom {
                    let layout = custom.as_ref().context("Missing power artwork")?;
                    p.power_art([x, y], layout, l.color.unwrap_or([162, 51, 38]));
                } else {
                    let angle = -i32::from(power.rotation);
                    let mirror = if power.mirrored { -1. } else { 1. };
                    let _ = write!(
                        p.svg,
                        r#"<g transform="translate({x} {y}) rotate({angle}) scale({mirror} 1)">"#
                    );
                    let up = matches!(power.style, Positive | Negative | Bar | Flag);
                    let v = if up { -3. } else { 3. };
                    p.line([0., 0.], [0., v], &color, 0.25);
                    match power.style {
                        Custom => unreachable!(),
                        Positive | Negative => p.path(
                            &[[-1.5, v + 1.5], [0., v], [1.5, v + 1.5]],
                            &color,
                            0.3,
                            "none",
                        ),
                        Bar => p.line([-2., v], [2., v], &color, 0.36),
                        Flag => p.path(
                            &[[0., v], [2., v - 1.], [0., v - 2.], [-2., v - 1.], [0., v]],
                            &color,
                            0.22,
                            "none",
                        ),
                        AnalogGround => p.path(
                            &[[-2., v], [2., v], [0., v + 2.], [-2., v]],
                            &color,
                            0.25,
                            "none",
                        ),
                        Chassis => {
                            p.line([-2., v], [2., v], &color, 0.25);
                            for i in [-1.5, 0., 1.5] {
                                p.line([i, v], [i - 0.8, v + 1.5], &color, 0.2);
                            }
                        }
                        Ground | Earth => {
                            if power.style == Earth {
                                p.circle([0., v + 0.65], 2.4, &color, "none");
                            }
                            for i in 0..3 {
                                let w = 2. - i as f64 * 0.65;
                                let y = v + i as f64 * 0.85;
                                p.line([-w, y], [w, y], &color, 0.26);
                            }
                        }
                    }
                    p.end();
                    if custom.is_none() {
                        if power.hide_name {
                            continue;
                        }
                        let theta = (angle as f64).to_radians();
                        at = [
                            x - 2. - v * 2.2 * theta.sin(),
                            y + 0.8 + v * 2.2 * theta.cos(),
                        ];
                        if let Some(d) = power.caption_offset {
                            let r = (360 - power.rotation % 360) % 360;
                            let [a, b] = xy(crate::geometry::rotate(d, r, power.mirrored));
                            p.signal_caption(
                                [x + a, y + b],
                                crate::commands::caption_rotation(
                                    power.caption_rotation,
                                    r,
                                    power.mirrored,
                                ),
                                (&l.name, s.manifest.exact_names()),
                                1.8,
                                &color,
                            );
                            continue;
                        }
                    }
                }
                if let Some(layout) = custom {
                    for (mut label, alpha) in layout.labels.into_iter().chain(layout.caption) {
                        if alpha == 0 {
                            continue;
                        }
                        if label.font.color.is_none() {
                            label.font.color = l.color.or(Some([190, 0, 0]));
                        }
                        let _ = write!(p.svg, r#"<g opacity="{}">"#, f64::from(alpha) / 255.);
                        p.lettering([x, y], &label);
                        p.end();
                    }
                    continue;
                }
            }
            let color = l.color.map(rgb).unwrap_or_else(|| RED.into());
            if l.power.is_some() {
                p.signal_text(at, (&l.name, s.manifest.exact_names()), 2.2, &color);
                continue;
            }
            let LabelCaption { text, bars } = LabelCaption::new(s, l);
            let LabelPlacement {
                origin: [left, top],
                width,
                height,
                anchor,
                ..
            } = layout.place(s, l, &text);
            let start = left + width * f64::from(anchor[0]) / 2.;
            let anchor = ["start", "middle", "end"][usize::from(anchor[0])];
            let _ = write!(
                p.svg,
                r#"<g transform="translate({x} {y}) rotate({})" text-anchor="{anchor}">"#,
                l.style.rotation
            );
            // An explicit stroke survives both SVG shaping and PDF conversion.
            if l.style.overline {
                p.line([left, top], [left + width, top], &color, height * 0.065);
            } else {
                for [a, b] in bars {
                    p.line(
                        [left + a * height, top],
                        [left + b * height, top],
                        &color,
                        height * 0.065,
                    );
                }
            }
            p.text([start, top + height * 0.8], &text, height, &color);
            p.end();
        }
        let mut anchors = std::collections::BTreeMap::new();
        for sym in &sheet.symbols {
            let [x, y] = xy(sym.position);
            let [w, h] = xy(sym.dimensions());
            if !exact {
                p.rect([x, y], [w, h], "#385837", "#dbebbc");
            }
            let child = sch.sheets.iter().find(|t| t.id == sym.child);
            let name = sym
                .channel
                .as_deref()
                .or_else(|| child.map(|t| t.name.as_str()))
                .unwrap_or("Missing");
            p.text([x, y - 0.6], name, 1.9, INK);
            // The instance designator and the shared source filename are
            // separate captions, even when that page is omitted from output.
            if let Some((id, _)) = child.and_then(|sheet| sheet.file)
                && let Some(doc) = s.manifest.documents.iter().find(|doc| doc.id == id)
            {
                p.text([x, y + h + 1.7], &doc.path, 1.9, INK);
            }
            p.links.push((
                child_id(sym),
                [origin[0] + x * z, origin[1] + y * z, w * z, h * z],
            ));
            for e in &sym.entries {
                let [a, b] = xy(e.position);
                let width = caption(e).chars().map(advance).sum::<f64>() * 1.9;
                anchors.insert(e.id, [a - 0.5, b - 1.4, a + width + 1., b + 1.4]);
                p.signal_text(
                    [a + 0.6, b + 0.6],
                    (&caption(e), s.manifest.exact_names()),
                    1.9,
                    INK,
                );
            }
        }
        for port in &sheet.ports {
            let [x, y] = xy(port.position);
            let font = f64::from(sheet.page.appearance.font_percent.unwrap_or(100)) / 100.;
            let w = port.length.map_or_else(
                || caption(port).chars().count() as f64 * 1.45 * font + 4.,
                |length| length as f64 * MM,
            );
            let h = 1.38 * font + 0.32;
            let shoulder = (w * 0.5).min(1.25);
            // The local polygon extends along +X from its left-pointing tip.
            let a = match crate::hierarchy::port_facing(s, sheet.id, port) {
                PortFacing::Left => 0,
                PortFacing::Up => 90,
                PortFacing::Down => 270,
                _ => 180,
            };
            let _ = write!(p.svg, r#"<g transform="translate({x} {y}) rotate({a})">"#);
            p.path(
                &[
                    [0., 0.],
                    [shoulder, -h],
                    [w, -h],
                    [w, h],
                    [shoulder, h],
                    [0., 0.],
                ],
                INK,
                0.18,
                "#faf1ad",
            );
            p.signal_caption(
                [(shoulder + w) * 0.5, 0.],
                if matches!(a, 90 | 180) { 180 } else { 0 },
                (&caption(port), s.manifest.exact_names()),
                2. * font,
                INK,
            );
            p.end();
            let h = h.max(2.);
            let (u, v, dx, dy) = match a {
                180 => (x - w, y - h, w, 2. * h),
                90 => (x - h, y, 2. * h, w),
                270 => (x - h, y - w, 2. * h, w),
                _ => (x, y - h, w, 2. * h),
            };
            anchors.insert(port.id, [u, v, u + dx, v + dy]);
            if let Some(parent) = sch.sheets.iter().find_map(|pg| {
                let symbol = pg.symbols.iter().find(|sym| {
                    sym.child == sheet.id
                        && sym
                            .entries
                            .iter()
                            .any(|e| e.matches_name(&port.name, exact))
                        && (!physical
                            || index
                                .pages
                                .iter()
                                .any(|r| r.sheet == pg.id && refs::child(r.id, sym) == page_id))
                })?;
                if physical {
                    index
                        .pages
                        .iter()
                        .find(|r| r.sheet == pg.id && refs::child(r.id, symbol) == page_id)
                        .map(|r| r.id)
                } else {
                    Some(pg.id)
                }
            }) {
                p.links.push((
                    parent,
                    [origin[0] + u * z, origin[1] + v * z, dx * z, dy * z],
                ));
            }
        }
        // Separate GoTo areas work in PDF viewers with scripting disabled.
        // Keep references ahead of any underlying sheet-symbol link.
        let mut links = Vec::new();
        let font = f64::from(sheet.page.appearance.font_percent.unwrap_or(100)) / 100.;
        let mut occupied: Vec<_> = anchors.values().copied().collect();
        for c in sch.components.iter().filter(|c| c.sheet_id == sheet.id) {
            let [x, y] = xy(c.position);
            occupied.push([x - 6., y - 7., x + 6., y + 7.]);
        }
        for sym in &sheet.symbols {
            let [x, y] = xy(sym.position);
            let [w, h] = xy(sym.dimensions());
            occupied.push([x, y - 2.8, x + w, y]);
            occupied.push([x, y + h, x + w, y + h + 2.2]);
        }
        for l in sch.labels.iter().filter(|l| l.sheet_id == sheet.id) {
            let [a, b] = xy(l.position);
            occupied.push([a - 1., b - 2.5, a + 1.8 * l.name.len() as f64, b + 0.5]);
        }
        let [l, t, r, b] = sheet.page.margins.map(|v| v as f64 * MM);
        let bounds = [l, t, dims[0] - r, dims[1] - b];
        for terminal in sheet
            .ports
            .iter()
            .chain(sheet.symbols.iter().flat_map(|s| &s.entries))
        {
            if references.automatic {
                let [x, y] = xy(terminal.position);
                p.destinations.insert(
                    crate::channels::scoped(page_id, terminal.id),
                    [origin[0] + x * z, origin[1] + y * z],
                );
            }
            let Some(items) = captions.get(&(page_id, terminal.id)) else {
                continue;
            };
            let anchor = anchors[&terminal.id];
            let em = items
                .iter()
                .map(|(_, text)| text.chars().map(advance).sum::<f64>())
                .collect::<Vec<_>>();
            let longest = em.iter().copied().fold(1., f64::max);
            let h = (1.65 * font).min((bounds[2] - l) / longest);
            let max_width = (dims[0] * 0.23).max(longest * h);
            let mut lines = vec![0.];
            let mut offsets = vec![];
            for &size in &em {
                let width = size * h;
                if *lines.last().unwrap() + width > max_width {
                    lines.push(0.);
                }
                offsets.push((*lines.last().unwrap(), lines.len() - 1));
                *lines.last_mut().unwrap() += width + h * 0.75;
            }
            let width = lines.iter().copied().fold(0., f64::max);
            let height = lines.len() as f64 * h * 1.33;
            let [left, top] = refs::place(bounds, anchor, &mut occupied, [width, height], h * 0.45);
            let [_, y] = xy(terminal.position);
            if y < top || y > top + height {
                let a = left.clamp(anchor[0], anchor[2]);
                p.line(
                    [a, y],
                    [a.clamp(left, left + width), y.clamp(top, top + height)],
                    "#456ac8",
                    0.1,
                );
            }
            for (((id, text), width), (dx, line)) in items.iter().zip(em).zip(offsets) {
                let at = left + dx;
                let baseline = top + (line as f64 * 1.33 + 1.) * h;
                p.text([at, baseline], text, h, "#0033bd");
                links.push((
                    *id,
                    [
                        origin[0] + at * z,
                        origin[1] + (baseline - h) * z,
                        width * h * z,
                        h * 1.24 * z,
                    ],
                ));
            }
        }
        links.append(&mut p.links);
        p.links = links;
        for d in &sheet.directives {
            let d = lettering.get(&d.id).unwrap_or(d);
            use eda_model::directives::{Kind, Marker};
            if let Kind::Set(set) = &d.kind {
                let color = rgb(d.color);
                let mut points = crate::directives::marker(set);
                if let Some(&first) = points.first() {
                    points.push(first);
                    if matches!(set.style, Marker::Large | Marker::Small | Marker::Diamond) {
                        p.line(xy(set.position), xy(first), &color, 0.15)
                    }
                    p.path(
                        &points.into_iter().map(xy).collect::<Vec<_>>(),
                        &color,
                        0.15,
                        if set.style == Marker::Dot {
                            &color
                        } else {
                            "none"
                        },
                    );
                }
                for (_, label) in crate::directives::labels(set, d.color) {
                    p.lettering(xy(set.position), &label)
                }
            }
        }
        p.end();
        pages.push(p.finish());
    }
    Ok(pages)
}
pub(crate) fn advance(c: char) -> f64 {
    static FACE: std::sync::LazyLock<ttf_parser::Face<'static>> = std::sync::LazyLock::new(|| {
        ttf_parser::Face::parse(epaint_default_fonts::UBUNTU_LIGHT, 0).expect("bundled Ubuntu")
    });
    let em = f64::from(FACE.units_per_em());
    FACE.glyph_index(c)
        .and_then(|id| FACE.glyph_hor_advance(id))
        .map_or(1., |n| f64::from(n) / em)
}

/// Fit a title cell in physical page units. Reduce the type and wrap long
/// unbroken identifiers, retaining every space on both sides of each break.
pub fn title_lines(text: &str, width: f64, height: f64, max_size: f64) -> (Vec<&str>, f64) {
    let advances: Vec<_> = text.char_indices().map(|(i, c)| (i, advance(c))).collect();
    let mut count = 1;
    loop {
        let size = max_size.min(height / (1.35 * f64::from(count)));
        let mut lines = vec![];
        let mut start = 0;
        let mut length = 0.;
        for &(index, advance) in &advances {
            // Reserve room for side bearings and kerning.
            if index > start && (length + advance) * size * 1.1 > width {
                lines.push(&text[start..index]);
                start = index;
                length = 0.;
            }
            length += advance;
        }
        lines.push(&text[start..]);
        if lines.len() <= count as usize {
            return (lines, size);
        }
        count += 1;
    }
}

impl Page {
    fn title_cell(
        &mut self,
        x: f64,
        center: f64,
        width: f64,
        text: &str,
        max_size: f64,
        ink: &str,
    ) {
        let (lines, size) = title_lines(text, width, 4., max_size);
        let first = center + size * 0.33 - (lines.len() - 1) as f64 * size * 0.675;
        for (index, line) in lines.iter().enumerate() {
            self.text([x, first + index as f64 * size * 1.35], line, size, ink);
        }
    }

    fn figure(p: &mut Self, g: &eda_model::schematic::SheetGraphic) {
        use crate::sheet_art;
        // Keep the original analytic ellipse in plain sheet templates.
        if g.kind == DrawingKind::Ellipse && g.legacy() {
            let [x, y] = xy(g.start);
            let [a, b] = xy(g.end);
            let c = p.tint(&rgb(g.color));
            let w = g.width_mm();
            let _ = write!(
                p.svg,
                r#"<ellipse cx="{}" cy="{}" rx="{}" ry="{}" fill="none" stroke="{c}" stroke-width="{w}"/>"#,
                (x + a) / 2.,
                (y + b) / 2.,
                (a - x).abs() / 2.,
                (b - y).abs() / 2.
            );
            return;
        }
        if let Some(fill) = g.style.fill {
            let path = sheet_art::region(g);
            let data = path.to_svg();
            let color = p.tint(&rgb(fill.color));
            let alpha = f64::from(fill.alpha) / 255.;
            if fill.style == FillStyle::Solid {
                let _ = write!(
                    p.svg,
                    r#"<path d="{data}" fill="{color}" fill-rule="evenodd" fill-opacity="{alpha}" stroke="none"/>"#
                );
            } else {
                let opacity = alpha * 0.4;
                let width = g.width_mm() / 2.;
                let _ = write!(
                    p.svg,
                    r#"<path fill="none" stroke="{color}" stroke-width="{width}" stroke-opacity="{opacity}" d=""#
                );
                for [[x, y], [u, v]] in sheet_art::hatches(g, &sheet_art::flatten(&path, 0.001)) {
                    let _ = write!(p.svg, "M{x},{y}L{u},{v}");
                }
                p.svg.push_str("\"/>");
            }
        }
        if g.style.border {
            let data = sheet_art::path(g).to_svg();
            let c = p.tint(&rgb(g.color));
            let w = g.width_mm();
            let alpha = f64::from(g.style.alpha) / 255.;
            // SVG/PDF consumers may discard zero-length strokes even with
            // round caps. A collapsed pen mark is a disc at the vertex.
            if g.collapsed && g.kind != DrawingKind::Circle && g.start == g.end {
                let [x, y] = xy(g.start);
                let _ = write!(
                    p.svg,
                    r#"<circle cx="{x}" cy="{y}" r="{}" fill="{c}" fill-opacity="{alpha}" stroke="none"/>"#,
                    w / 2.
                );
                return;
            }
            let dash = sheet_art::dash(g);
            let dash = if dash.is_empty() {
                "none".into()
            } else {
                dash.iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(" ")
            };
            let _ = write!(
                p.svg,
                r#"<path d="{data}" fill="none" stroke="{c}" stroke-opacity="{alpha}" stroke-width="{w}" stroke-linecap="round" stroke-linejoin="round" stroke-dasharray="{dash}"/>"#
            );
        }
    }
    fn power_art(&mut self, [x, y]: XY, layout: &crate::power::Layout<'_>, default: [u8; 3]) {
        let color = rgb(default);
        let color = color.as_str();
        let _ = write!(self.svg, r#"<g transform="translate({x} {y})">"#);
        for g in layout.figures(default) {
            Self::figure(self, &g);
        }
        self.end();
        let sym = &layout.art.symbol;
        let at = |q| {
            let [a, b] = xy(layout.offset(q));
            [x + a, y + b]
        };
        for g in crate::appearance::paint_order(sym) {
            let stroke = g.ink.line.map(rgb).unwrap_or_else(|| color.into());
            let fill = if !g.filled {
                "none".to_owned()
            } else if let Some(f) = g.ink.fill {
                rgb(f)
            } else if g.ink.background {
                "#fff4b5".to_owned()
            } else {
                stroke.clone()
            };
            let mut pts = g.vertices.iter().copied().map(at).collect::<Vec<_>>();
            if g.filled && pts.first() != pts.last() {
                pts.push(pts[0]);
            }
            self.path(&pts, &stroke, g.width as f64 * MM, &fill);
        }
        if let Some(b) = &sym.pins[0].inversion {
            self.circle(at(b.center), b.radius as f64 * MM, color, "none");
        }
        for (index, (n, c)) in sym
            .annotations
            .iter()
            .zip(&layout.art.annotation_colors)
            .enumerate()
        {
            let alpha = layout
                .art
                .annotation_alpha
                .get(index)
                .copied()
                .unwrap_or(255);
            if alpha == 0 {
                continue;
            }
            let _ = write!(self.svg, r#"<g opacity="{}">"#, f64::from(alpha) / 255.);
            let (r, m) = layout.orientation;
            let angle = (r + if m { 360 - n.rotation } else { n.rotation }) % 360;
            let mut text = n.clone();
            let flip = matches!(angle, 90 | 180);
            let reversed = |a| match a {
                TextAnchor::Start => TextAnchor::End,
                TextAnchor::End => TextAnchor::Start,
                a => a,
            };
            if flip ^ m {
                text.horizontal = reversed(text.horizontal);
            }
            if flip {
                text.vertical = reversed(text.vertical);
            }
            text.rotation = if angle.is_multiple_of(180) { 0 } else { 270 };
            self.note_ink(
                &text,
                at(n.position),
                0,
                &c.map(rgb).unwrap_or_else(|| color.into()),
            );
            self.end();
        }
    }
    fn sheet_annotation(&mut self, t: &SymbolText, s: &eda_model::Sheet, key: Id) {
        use crate::sheet_text::{layout::layout, variables};
        let l = layout(
            t,
            s.text_variables.get(&key).unwrap_or_else(|| variables(s)),
        );
        // Expression diagnostics are reported at import and in Properties.
        // Keep unresolved text printable for manual review.
        for g in l.figures {
            Self::figure(self, &g);
        }
        for run in l.runs {
            let clipped = if let Some([[a, b], [u, v]]) = run.clip {
                let id = self.svg.len();
                let _ = write!(
                    self.svg,
                    r#"<clipPath id="frame{id}"><rect x="{a}" y="{b}" width="{}" height="{}"/></clipPath><g clip-path="url(#frame{id})">"#,
                    u - a,
                    v - b
                );
                true
            } else {
                false
            };
            let [x, y] = run.at;
            let color = run.color.map(rgb).unwrap_or_else(|| INK.into());
            let c = self.tint(&color);
            let alpha = f64::from(run.alpha) / 255.;
            let _ = write!(
                self.svg,
                r#"<g opacity="{alpha}" transform="translate({x} {y}) rotate({})">"#,
                run.angle
            );
            if run.bar {
                self.line(
                    [0., -run.height * 1.18],
                    [run.width, -run.height * 1.18],
                    &color,
                    run.height * 0.085,
                );
            }
            let _ = write!(
                self.svg,
                r#"<text xml:space="preserve" transform="scale({} 1) skewX({})" font-size="{}" fill="{c}" stroke="{c}" stroke-width="{}">{}</text>"#,
                run.stretch,
                if run.italic { -10 } else { 0 },
                run.height * 1.44,
                run.weight,
                escape(&run.text)
            );
            self.end();
            if clipped {
                self.end();
            }
        }
    }
    fn note(&mut self, n: &SymbolText, at: XY, rotation: u16) {
        self.note_ink(n, at, rotation, INK)
    }
    fn note_ink(&mut self, n: &SymbolText, [x, y]: XY, rotation: u16, color: &str) {
        let anchor = match n.horizontal {
            TextAnchor::Start => "start",
            TextAnchor::Center => "middle",
            _ => "end",
        };
        let h = n.height as f64 * MM;
        let v = match n.vertical {
            TextAnchor::Start => h,
            TextAnchor::Center => h * 0.35,
            _ => 0.,
        };
        let _ = write!(
            self.svg,
            r#"<g transform="translate({x} {y}) rotate({})" text-anchor="{anchor}" font-weight="{}" font-style="{}">"#,
            (rotation + n.rotation) % 360,
            if n.bold { "bold" } else { "normal" },
            if n.italic { "italic" } else { "normal" }
        );
        self.text([0., v], &n.value, h, color);
        self.end();
    }
    fn border(
        &mut self,
        f: &eda_model::schematic::PageStyle,
        [w, h]: XY,
        pagination: &str,
        file_number: bool,
    ) {
        let [l, t, r, b] = f.margins.map(|n| n as f64 * MM);
        let (x, y) = (w - r, h - b);
        let font = f64::from(f.appearance.font_percent.unwrap_or(100)) / 100.;
        let color = f.appearance.ink.map(rgb);
        let ink = color.as_deref().unwrap_or(INK);
        if let Some(c) = f.appearance.paper {
            self.rect([0., 0.], [w, h], "none", &rgb(c));
        }
        if !f.appearance.hide_border {
            self.rect([l, t], [x - l, y - t], ink, "none");
        }
        if f.show_zones {
            let column = (x - l) / f64::from(f.columns);
            for n in 0..f.columns {
                let k = if matches!(f.origin, ZoneOrigin::TopRight | ZoneOrigin::BottomRight) {
                    f.columns - n
                } else {
                    n + 1
                };
                let left = l + column * f64::from(n);
                for (top, bottom) in [(0., t), (y, h)] {
                    if n > 0 {
                        self.line([left, top], [left, bottom], ink, 0.18);
                    }
                    let size = (2.5 * font).min(0.8 * column.min(bottom - top));
                    if size > 0. {
                        self.manual_caption(
                            [left + column / 2., (top + bottom) / 2.],
                            0,
                            &k.to_string(),
                            size,
                            ink,
                        );
                    }
                }
            }
            let row = (y - t) / f64::from(f.rows);
            for n in 0..f.rows {
                let k = if matches!(f.origin, ZoneOrigin::BottomRight | ZoneOrigin::BottomLeft) {
                    f.rows - n - 1
                } else {
                    n
                };
                let top = t + row * f64::from(n);
                for (left, right) in [(0., l), (x, w)] {
                    if n > 0 {
                        self.line([left, top], [right, top], ink, 0.18);
                    }
                    let size = (2.5 * font).min(0.8 * row.min(right - left));
                    if size > 0. {
                        self.manual_caption(
                            [(left + right) / 2., top + row / 2.],
                            0,
                            &((b'A' + k as u8) as char).to_string(),
                            size,
                            ink,
                        );
                    }
                }
            }
        }
        if f.title_block {
            let scale = ((x - l) / 77.).min((y - t) / 14.).min(1.);
            self.group([x - 77. * scale, y - 14. * scale], scale);
            self.rect([0., 0.], [77., 14.], ink, "white");
            self.line([0., 7.], [77., 7.], ink, 0.15);
            self.line([77. * 0.76, 0.], [77. * 0.76, 14.], ink, 0.15);
            self.line([77. * 0.47, 7.], [77. * 0.47, 14.], ink, 0.15);
            self.svg.push_str(r#"<g xml:space="preserve">"#);
            let mut cell = |left: f64, right: f64, top: f64, label: &str, value: &str| {
                let at = left * 77. + 0.9;
                let width = (right - left) * 77. - 2.;
                let caption = (1.8 * font)
                    .min(2.1)
                    .min(width / label.chars().map(advance).sum::<f64>());
                self.text([at, top + 0.25 + caption * 0.82], label, caption, ink);
                self.title_cell(at, top + 4.5, width, value, 3.1 * font, ink);
            };
            cell(0., 0.76, 0., "TITLE", &f.title);
            cell(0.76, 1., 0., "REVISION", &f.revision);
            cell(
                0.,
                0.47,
                7.,
                if file_number { "DOCUMENT" } else { "NUMBER" },
                &f.document_number,
            );
            cell(0.47, 0.76, 7., "DRAWN BY", &f.drawn_by);
            cell(0.76, 1., 7., "SHEET", pagination);
            self.end();
            self.end();
        }
    }
    fn signal_text(&mut self, [x, y]: XY, (name, exact): (&str, bool), height: f64, color: &str) {
        if !exact {
            return self.text([x, y], name, height, color);
        }
        let c = LabelCaption::signal(name);
        for [a, b] in c.bars {
            self.line(
                [x + a * height, y - height * 0.8],
                [x + b * height, y - height * 0.8],
                color,
                height * 0.065,
            );
        }
        self.text([x, y], &c.text, height, color);
    }
    fn signal_caption(
        &mut self,
        [x, y]: XY,
        rotation: u16,
        (name, exact): (&str, bool),
        height: f64,
        color: &str,
    ) {
        if !exact {
            return self.manual_caption([x, y], rotation, name, height, color);
        }
        let c = LabelCaption::signal(name);
        let left = -c.text.chars().map(advance).sum::<f64>() * height / 2.;
        let _ = write!(
            self.svg,
            r#"<g transform="translate({x} {y}) rotate({rotation})">"#
        );
        self.signal_text([left, height * 0.35], (name, true), height, color);
        self.end();
    }
    fn manual_caption(&mut self, [x, y]: XY, rotation: u16, text: &str, height: f64, color: &str) {
        let _ = write!(
            self.svg,
            r#"<g transform="translate({x} {y}) rotate({rotation})" text-anchor="middle">"#
        );
        self.text([0., height * 0.35], text, height, color);
        self.end();
    }
    fn lettering(&mut self, origin: XY, label: &crate::parameters::Label) {
        let [a, b] = xy(label.offset);
        let (x, y, _, h) = label.metrics();
        let color = label.font.color.map(rgb).unwrap_or_else(|| INK.into());
        let scale_x = label.font.width as f64 * MM * 1.56;
        let italic = if label.font.italic { -0.18 } else { 0. };
        let _ = write!(
            self.svg,
            r#"<g opacity="{}" transform="translate({} {}) rotate({}) translate({x} {}) scale({scale_x} {}) skewX({})">"#,
            f64::from(label.font.alpha.unwrap_or(255)) / 255.,
            origin[0] + a,
            origin[1] + b,
            label.angle,
            y + h,
            h * 1.44,
            italic * 57.
        );
        self.signal_text([0., 0.], (&label.text, true), 1., &color);
        if label.font.bold {
            self.signal_text([0.045, 0.], (&label.text, true), 1., &color);
        }
        self.end();
    }
    fn component(
        &mut self,
        s: &ProjectState,
        c: &Component,
        leads: &crate::alignment::PinLeads,
    ) -> Result<()> {
        let symbol = s
            .symbols
            .symbols
            .iter()
            .find(|v| v.id == c.symbol_id)
            .context("Missing symbol")?;
        let iec = c.part_options.symbol_mode.iec(false);
        let symbol = crate::generic::display_symbol(symbol, iec);
        let placed = crate::pin_functions::placed(&symbol, Some(&c.part_options));
        let sym = placed.as_ref();
        let local = c.part_options.local_colors;
        let ink = local.map(|v| rgb(v.lines)).unwrap_or_else(|| RED.into());
        let fill = local
            .map(|v| rgb(v.fill))
            .unwrap_or_else(|| "#ffffba".into());
        let at = |p| xy(crate::connectivity::pin_position(c, p));
        let corners = crate::alignment::symbol_body_corners(&symbol);
        let points = corners.map(at);
        let bounds = |axis: usize| {
            points
                .iter()
                .map(|p| p[axis])
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| {
                    (a.min(v), b.max(v))
                })
        };
        let ((x, x1), (y, y1)) = (bounds(0), bounds(1));
        let generated = symbol.artwork.is_empty() && symbol.annotations.is_empty();
        let resistor = generated
            && sym.pins.len() == 2
            && (crate::appearance::resistor(sym)
                || crate::appearance::resistor_reference(&c.designator));
        let pin_ink = local.map(|v| rgb(v.pins)).unwrap_or_else(|| INK.into());
        if resistor {
            let [a, b] = [at(sym.pins[0].position), at(sym.pins[1].position)];
            let (u, v) = (b[0] - a[0], b[1] - a[1]);
            let len = u.hypot(v).max(0.001);
            let map = |t: f64, d: f64| [a[0] + t * u - v * d / len, a[1] + t * v + u * d / len];
            let mut pts = vec![map(0.25, 0.)];
            if iec {
                pts.extend([
                    map(0.25, 1.),
                    map(0.75, 1.),
                    map(0.75, -1.),
                    map(0.25, -1.),
                    map(0.25, 0.),
                    map(0.25, 1.),
                    map(0.75, 1.),
                    map(0.75, 0.),
                ]);
            } else {
                for k in 0..6 {
                    pts.push(map(
                        0.25 + (k as f64 + 0.5) / 12.,
                        if k % 2 == 0 { 0.95 } else { -0.95 },
                    ));
                }
            }
            pts.push(map(0.75, 0.));
            for (pin, start, t) in [(&sym.pins[0], a, 0.25), (&sym.pins[1], b, 0.75)] {
                if !sym.artwork.iter().any(|g| g.id == pin.id) {
                    self.line(start, map(t, 0.), &pin_ink, 0.17);
                }
            }
            self.path(&pts, &ink, 0.25, "none");
        } else if generated {
            self.rect([x, y], [x1 - x, y1 - y], &ink, &fill);
        }
        let joined = crate::appearance::body_frame(sym)
            .filter(|f| sym.artwork[f.sides[0]].ink.frame_fill)
            .map(|f| f.joined_for_display(sym));
        for g in crate::appearance::paint_order(joined.as_ref().unwrap_or(sym)) {
            let pin = matches!(g.vertices.as_slice(),[start,_] if sym.pins.iter().any(|x| !x.hidden && x.position == *start));
            let stroke = local
                .map(|v| if pin { v.pins } else { v.lines })
                .or(g.ink.line)
                .map(rgb)
                .unwrap_or_else(|| if pin { pin_ink.clone() } else { ink.clone() });
            let body = if !g.filled {
                "none".into()
            } else if g.ink.background || g.ink.fill.is_some() {
                local
                    .map(|v| v.fill)
                    .or(g.ink.fill)
                    .map(rgb)
                    .unwrap_or_else(|| fill.clone())
            } else {
                stroke.clone()
            };
            if !g.filled && g.vertices.iter().all(|p| *p == g.vertices[0]) {
                self.circle(
                    at(g.vertices[0]),
                    (g.width as f64 * MM).max(0.08) * 0.5,
                    "none",
                    &stroke,
                );
                continue;
            }
            let mut vertices = g.vertices.clone();
            if g.filled && vertices.first() != vertices.last() {
                vertices.push(vertices[0]);
            }
            self.path(
                &vertices.into_iter().map(at).collect::<Vec<_>>(),
                &stroke,
                if g.filled && g.width == 0 {
                    0.
                } else {
                    (g.width as f64 * MM).max(0.08)
                },
                &body,
            );
        }
        for t in &sym.annotations {
            self.note(t, at(t.position), c.rotation);
        }
        let mut obstacles = vec![];
        for pin in sym.pins.iter().filter(|p| !p.hidden) {
            let [a, b] = at(pin.position);
            obstacles.push([a - 0.2, b - 0.2, a + 0.2, b + 0.2]);
            for (end, r) in leads.at(
                c.sheet_id,
                crate::connectivity::pin_position(c, pin.position),
            ) {
                let [ex, ey] = xy(end);
                obstacles.push([a.min(ex) - r, b.min(ey) - r, a.max(ex) + r, b.max(ey) + r]);
            }
            if let Some(q) = &pin.inversion {
                self.circle(at(q.center), q.radius as f64 * MM, &pin_ink, "white");
            }
            let lead = pin.shoulder().map(at).or_else(|| {
                sym.artwork
                    .iter()
                    .rev()
                    .find_map(|g| match g.vertices.as_slice() {
                        [p, t] if !g.filled && *p == pin.position => Some(at(*t)),
                        _ => None,
                    })
            });
            let [u, v] = lead.unwrap_or([a.clamp(x, x1), b.clamp(y, y1)]);
            if !resistor && ((generated && lead.is_none()) || pin.lead.is_some()) {
                self.line([a, b], [u, v], &pin_ink, 0.17);
            }
            if let Some(labels) = crate::parameters::pin_labels(sym, pin, (c.rotation, c.mirrored))
            {
                for (_, label) in labels {
                    self.lettering(xy(c.position), &label);
                }
                continue;
            }
            let vert = (a - u).abs() < (b - v).abs();
            let width = pin.number.chars().map(advance).sum::<f64>() * 1.65;
            // Right and top leads start at the body. Leave room for sloped
            // edges and contact blades by moving the number toward the anchor.
            let (tx, ty) = if vert {
                (
                    a - 0.4,
                    if b > v {
                        b - 0.4
                    } else {
                        (b + 0.4 + width).min(v - 0.22)
                    },
                )
            } else {
                (
                    if a < u {
                        a + 0.4
                    } else {
                        (a - 0.4 - width).max(u + 0.22)
                    },
                    b - 0.4,
                )
            };
            obstacles.push(if vert {
                [tx - 1.5, ty - width, tx + 0.2, ty]
            } else {
                [tx, ty - 1.5, tx + width, ty + 0.2]
            });
            let _ = write!(
                self.svg,
                r#"<g transform="translate({tx} {ty}) rotate({})">"#,
                if vert { -90 } else { 0 }
            );
            self.text([0., 0.], &pin.number, 1.65, INK);
            self.end();
            if lead.is_some()
                && !pin.name.is_empty()
                && pin.name != "~"
                && (sym.pin_name_offset.is_some() || pin.lead.is_some())
            {
                let width = pin.name.chars().count() as f64 * 1.05;
                let d = sym.pin_name_offset.unwrap_or(200_000) as f64 * MM;
                if vert {
                    let _ = write!(
                        self.svg,
                        r#"<g transform="translate({} {}) rotate(-90)">"#,
                        u + 0.65,
                        if b < v { v + d + width } else { v - d }
                    );
                    self.text([0., 0.], &pin.name, 1.85, INK);
                    self.end();
                } else {
                    self.text(
                        [if a < u { u + d } else { u - d - width }, v + 0.65],
                        &pin.name,
                        1.85,
                        INK,
                    );
                }
            }
        }
        let (fit, value) = crate::variants::population(
            crate::assembly::job_variant(s),
            c.physical_id(),
            &c.value,
            c.part_options.dnp,
        );
        let reference = s
            .symbols
            .symbols
            .iter()
            .find(|v| v.id == c.symbol_id)
            .map_or_else(
                || c.designator.clone(),
                |v| s.symbols.displayed_reference(v, &c.designator, false),
            );
        let opts = &c.part_options;
        let mut styled = [false; 2];
        for f in crate::parameters::fields(sym, opts) {
            match crate::parameters::role(f) {
                crate::commands::CaptionField::Designator => styled[0] = true,
                crate::commands::CaptionField::Value => styled[1] = true,
                _ => {}
            }
            if !f.hidden {
                let label = crate::parameters::field_label(
                    sym,
                    f,
                    opts,
                    (c.rotation, c.mirrored),
                    &reference,
                    value,
                );
                self.lettering(xy(c.position), &label);
            }
        }
        let mut fields = [
            (
                opts.hide_designator || styled[0],
                reference.as_str(),
                opts.designator_offset,
                opts.designator_rotation,
                [x, y - 1.],
                2.25,
            ),
            (
                opts.hide_value || styled[1],
                value,
                opts.value_offset,
                opts.value_rotation,
                [x, y1 + 2.4],
                2.,
            ),
            (
                false,
                opts.visible_comment().unwrap_or_default(),
                None,
                None,
                [
                    x,
                    y1 + if opts.hide_value || value.is_empty() || opts.value_offset.is_some() {
                        2.4
                    } else {
                        5.4
                    },
                ],
                2.1,
            ),
        ];
        fields.sort_by_key(|f| f.2.is_none());
        for (hidden, text, offset, angle, mut at, height) in fields {
            if hidden || text.is_empty() {
                continue;
            }
            let width = text.chars().map(advance).sum::<f64>() * height * 1.06;
            if let Some(d) = offset {
                let [a, b] = xy(c.position);
                let [u, v] = xy(crate::geometry::rotate(d, c.rotation, c.mirrored));
                let (dx, dy) = if matches!(
                    crate::commands::caption_rotation(angle, c.rotation, c.mirrored),
                    90 | 270
                ) {
                    (height, width / 2.)
                } else {
                    (width / 2., height * 0.65)
                };
                obstacles.push([a + u - dx, b + v - dy, a + u + dx, b + v + dy]);
                self.manual_caption(
                    [a + u, b + v],
                    crate::commands::caption_rotation(angle, c.rotation, c.mirrored),
                    text,
                    height,
                    INK,
                );
            } else {
                let top = at[1] - 0.9 * height;
                let bottom = at[1] + 0.28 * height;
                at[0] = crate::alignment::caption_left(
                    [at[0], top, at[0] + width, bottom],
                    &obstacles,
                    0.45,
                );
                obstacles.push([at[0], top, at[0] + width, bottom]);
                self.text(at, text, height, INK);
            }
        }
        if !fit {
            self.line([x, y], [x1, y1], RED, 0.5);
            self.line([x, y1], [x1, y], RED, 0.5);
        }
        Ok(())
    }
}

#[test]
fn long_parameter_title_lines_preserve_spaces_and_stay_inside_each_cell() {
    use svg2pdf::usvg::Node;
    let value = format!("  {}  ", "WW  W".repeat(50) + "W");
    assert_eq!(value.len(), 255);
    for width in [16., 20., 34., 56.] {
        let mut page = Page::new("Title probe".into(), [77., 14.], Color::Color);
        page.svg.push_str(r#"<g xml:space="preserve">"#);
        page.title_cell(1., 4.5, width, &value, 3., INK);
        page.end();
        let tree = pdf::output_tree(&page.finish()).unwrap();
        fn collect(node: &Node, width: f32, text: &mut String) {
            match node {
                Node::Group(group) => {
                    for child in group.children() {
                        collect(child, width, text)
                    }
                }
                Node::Text(line) => {
                    let bounds = line.abs_bounding_box();
                    assert!(
                        bounds.left() >= 0.
                            && bounds.right() <= width + 1.
                            && bounds.top() >= 0.
                            && bounds.bottom() <= 7.,
                        "{bounds:?}"
                    );
                    for chunk in line.chunks() {
                        text.push_str(chunk.text());
                    }
                }
                _ => {}
            }
        }
        let mut shaped = String::new();
        for node in tree.root().children() {
            collect(node, width as f32, &mut shaped);
        }
        assert_eq!(shaped, value);
    }
}
