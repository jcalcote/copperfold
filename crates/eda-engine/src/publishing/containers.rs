//! Compose ordered output rows without changing direct or legacy print profiles.
use super::*;
use eda_model::outputs::{Folder, Generator as G, Profile, valid_child};
use std::collections::HashSet;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct BoardPage {
    pub name: String,
    pub setup: Print,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum PrintSettings {
    Schematic(Print),
    Board(Vec<BoardPage>),
    Drawing {
        document: Option<Id>,
        sheets: Vec<Id>,
        paper: Option<XY>,
        margin: f64,
        scale: Option<f64>,
    },
}
pub fn print_settings(p: &Profile, g: G) -> Result<PrintSettings> {
    if let Some(v) = p.prints.get(&g) {
        return Ok(serde_json::from_value(v.clone())?);
    }
    Ok(match g {
        G::SchematicPrints => PrintSettings::Schematic(Print::default()),
        G::PcbPrints => PrintSettings::Board(vec![BoardPage {
            name: "Composite".into(),
            setup: Book::default().board,
        }]),
        G::Draftsman => PrintSettings::Drawing {
            document: None,
            sheets: vec![],
            paper: None,
            margin: 0.,
            scale: None,
        },
        _ => anyhow::bail!("Choose a print row"),
    })
}
pub fn output_name(g: G) -> &'static str {
    match g {
        G::Bom => "Bill of Materials",
        G::PcbPrints => "PCB Prints",
        G::SchematicPrints => "Schematic Prints",
        G::Draftsman => "Draftsman",
        _ => "Unsupported",
    }
}
pub fn pdf_paths(s: &ProjectState, f: &Folder) -> Result<(String, Vec<String>)> {
    let cfg = f.pdf.as_ref().context("Select PDF")?;
    let expand = |value: &str| {
        value
            .replace("{Project}", &s.manifest.name)
            .replace("{ProjectName}", &s.manifest.name)
            .replace("{ContainerName}", &f.name)
    };
    let mut child = expand(&f.child);
    if child.contains("{VariantName}") {
        ensure!(
            cfg.separate,
            "VariantName requires separate files and one uniform population"
        );
        let variants = f
            .links
            .iter()
            .map(|g| {
                if g.population() {
                    s.output_job.population(*g)
                } else {
                    None
                }
            })
            .collect::<HashSet<_>>();
        ensure!(
            variants.len() <= 1,
            "VariantName requires one uniform population"
        );
        let name = if let Some(id) = variants.into_iter().next().flatten() {
            s.manifest
                .variants
                .get(&id)
                .context("Variant missing")?
                .name
                .as_str()
        } else {
            "Base"
        };
        child = child.replace("{VariantName}", name);
    }
    ensure!(
        valid_child(&child),
        "Use a portable subfolder, ProjectName or ContainerName. OutputName and DataSource are unsupported"
    );
    let files = if cfg.separate {
        f.links
            .iter()
            .map(|g| format!("{}.pdf", output_name(*g)))
            .collect()
    } else {
        let filename = expand(&cfg.filename);
        ensure!(
            valid_child(&filename)
                && filename.len() > 4
                && filename.to_ascii_lowercase().ends_with(".pdf"),
            "Use a portable .pdf filename with ProjectName or ContainerName. VariantName, OutputName and DataSource cannot name a collated PDF"
        );
        vec![filename]
    };
    Ok((child, files))
}
fn planned_pdfs(s: &ProjectState, f: &Folder) -> Result<(String, Vec<String>)> {
    if f.pdf.is_some() {
        return pdf_paths(s, f);
    }
    let mut files = vec![];
    if f.links.contains(&G::Bom) && s.output_job.report(G::Bom).is_some_and(|r| r.pdf) {
        files.push("Bill of Materials.pdf".into());
    }
    if f.links.contains(&G::Pdf) {
        let b = Book::read(s)?;
        if b.schematic_pdf {
            files.push("Schematics.pdf".into())
        }
        if b.board_pdf {
            files.push("PCB.pdf".into())
        }
        if b.drawing_pdf {
            let cfg = &b.drawing_output;
            if cfg.separate {
                for (i, d) in b.documents.iter().enumerate() {
                    if cfg.includes(d.id) {
                        files.push(cfg.filename(Some(i)))
                    }
                }
            } else {
                files.push(cfg.filename(None))
            }
        }
    }
    Ok((f.child.clone(), files))
}
pub fn check_paths(s: &ProjectState) -> Result<()> {
    let p = crate::outputs::profile(s);
    let active = p.folder().context("Missing container")?;
    let (dir, files) = planned_pdfs(s, active)?;
    let mut targets = HashSet::new();
    for file in files {
        ensure!(targets.insert(file.to_lowercase()), "Duplicate PDF target")
    }
    // Compare only with the selected container. An invalid unrelated source
    // must not prevent producing a valid set.
    for f in p.folders.iter().filter(|f| f.id != active.id) {
        if let Ok((other, files)) = planned_pdfs(s, f) {
            ensure!(
                !(dir.eq_ignore_ascii_case(&other)
                    && files
                        .iter()
                        .any(|file| targets.contains(&file.to_lowercase())))
                    && !(dir.is_empty() && targets.contains(&other.to_lowercase()))
                    && !(other.is_empty()
                        && files.iter().any(|file| dir.eq_ignore_ascii_case(file))),
                "PDF path collides with {}. Choose another filename or subfolder",
                f.name
            );
        }
    }
    Ok(())
}

fn checked(page: Page) -> Result<Page> {
    ensure!(
        page.warnings.is_empty(),
        "{} — {}",
        page.title,
        page.warnings.join(", ")
    );
    let tree = pdf::output_tree(&page)?;
    let b = tree.root().abs_bounding_box();
    ensure!(
        b.left() >= -0.01
            && b.top() >= -0.01
            && b.right() <= page.size[0] as f32 + 0.01
            && b.bottom() <= page.size[1] as f32 + 0.01,
        "{} clips content. Choose larger paper or Fit",
        page.title
    );
    Ok(page)
}

// Place the notice in clear space along an existing sheet edge. Do not
// enlarge the paper, rescale the drawing, or paint over a borderless view.
fn mark_extract(page: &mut Page) -> Result<()> {
    let tree = pdf::output_tree(page)?;
    let [width, height] = page.size;
    // The first root child is the white page rectangle from Page::new.
    let occupied = tree
        .root()
        .children()
        .iter()
        .skip(1)
        .map(|n| n.abs_stroke_bounding_box())
        .collect::<Vec<_>>();
    for y in [0.5, height - 5.5] {
        for x in [6., (width - 26.) / 2., width - 32.] {
            if occupied.iter().any(|b| {
                (b.left() as f64) < x + 26.
                    && (b.right() as f64) > x
                    && (b.top() as f64) < y + 5.
                    && (b.bottom() as f64) > y
            }) {
                continue;
            }
            page.title = format!("Extract · {}", page.title);
            page.svg.truncate(page.svg.len() - "</svg>".len());
            page.text([x + 1., y + 3.7], "EXTRACT", 3., RED);
            page.svg.push_str("</svg>");
            return Ok(());
        }
    }
    anyhow::bail!("Leave space at the top or bottom edge for the extract label")
}

pub fn print_output(s: &ProjectState, g: G, settings: &PrintSettings) -> Result<Vec<Page>> {
    let mut pages = Vec::new();
    match (g, settings) {
        (G::SchematicPrints, PrintSettings::Schematic(p)) => {
            ensure!(
                p.layer_colors.is_empty()
                    && !p.mirror
                    && p.holes
                    && p.layers == Print::default().layers,
                "Board settings do not apply to schematics"
            );
            for page in schematic::schematics(s, p)? {
                pages.push(checked(page)?)
            }
        }
        (G::PcbPrints, PrintSettings::Board(set)) => {
            let mut names = HashSet::new();
            for BoardPage { name, setup } in set {
                ensure!(
                    !name.trim().is_empty() && names.insert(name.to_lowercase()),
                    "Choose unique page names"
                );
                ensure!(
                    setup.sheets.is_empty() && setup.paper.is_some(),
                    "Choose PCB paper, without schematic sheet filters"
                );
                let mut page = board::print(s, setup)?;
                page.title = name.clone();
                pages.push(checked(page)?)
            }
        }
        (
            G::Draftsman,
            PrintSettings::Drawing {
                document,
                sheets,
                paper,
                margin,
                scale,
            },
        ) => {
            ensure!(
                document.is_some() || sheets.is_empty(),
                "Choose a document before selecting sheets"
            );
            let profile = DrawingOutput {
                paper: *paper,
                margin: *margin,
                scale: *scale,
                ..Default::default()
            };
            let variant = crate::assembly::review(s, g)
                .map_err(anyhow::Error::msg)?
                .applied;
            for d in Book::read(s)?
                .documents
                .into_iter()
                .filter(|d| document.is_none_or(|id| id == d.id))
            {
                ensure!(
                    d.variant == variant,
                    "{} has a different variant. Match the Draftsman output to the drawing",
                    d.title
                );
                if d.sheets
                    .iter()
                    .flat_map(|sh| &sh.items)
                    .any(|o| o.kind == Kind::Assembly)
                {
                    crate::export::checked_footprints(s)?;
                    let issues = crate::variants::physical_problems(
                        s,
                        crate::assembly::population(s, g),
                        true,
                    );
                    ensure!(
                        issues.is_empty(),
                        "Update PCB before publishing: {}",
                        issues.join(", ")
                    );
                }
                let extract = !sheets.is_empty() && sheets.len() < d.sheets.len();
                let mut rendered = std::collections::HashMap::new();
                let mut series = std::collections::HashMap::new();
                for (index, sh) in d.sheets.iter().enumerate() {
                    let included = sheets.is_empty() || sheets.contains(&sh.id);
                    for key in sh.items.iter().filter_map(Object::table_series) {
                        ensure!(
                            *series.entry(key).or_insert(included) == included,
                            "Include every sheet in the continued table"
                        );
                    }
                    let page = checked(if included {
                        let mut source = d.render(s, index)?;
                        if extract {
                            mark_extract(&mut source)?;
                        }
                        profile.layout_page(source)?
                    } else {
                        d.render(s, index)?
                    })?;
                    ensure!(
                        rendered.insert(sh.id, page).is_none(),
                        "Repeated drawing sheet ID"
                    );
                }
                let ids = if sheets.is_empty() {
                    d.sheets.iter().map(|sh| sh.id).collect()
                } else {
                    sheets.clone()
                };
                for id in ids {
                    let page = rendered
                        .remove(&id)
                        .context("Missing or repeated drawing sheet. Reselect sheets")?;

                    pages.push(page)
                }
            }
        }
        _ => anyhow::bail!("Print settings do not match output"),
    }
    ensure!(
        !pages.is_empty(),
        "Missing document or empty print set. Reselect source"
    );
    Ok(pages)
}

pub fn bom_pages(s: &ProjectState) -> Result<Vec<Page>> {
    let pop = crate::assembly::review(s, G::Bom).map_err(anyhow::Error::msg)?;
    let mut t = crate::assembly::bom_table(s);
    let template = s
        .output_job
        .report(G::Bom)
        .and_then(|r| r.template.as_ref());
    let mut header = None;
    if let Some(template) = template {
        template.check(&t.columns).map_err(anyhow::Error::msg)?;
        ensure!(t.rows.len() <= 10000, "Template exceeds 10,000 rows");
        let layout = &template.content;
        let indices = layout
            .columns
            .iter()
            .map(|c| {
                t.columns
                    .iter()
                    .position(|n| n == &c.field)
                    .with_context(|| format!("Missing field {}", c.field))
            })
            .collect::<Result<Vec<_>>>()?;
        t.columns = layout.columns.iter().map(|c| c.heading.clone()).collect();
        let mut total = 0;
        for (_, cells) in &mut t.rows {
            *cells = indices.iter().map(|&i| cells[i].clone()).collect();
            for v in cells {
                ensure!(
                    v.chars().count() <= 4096,
                    "Report cell exceeds 4,096 characters"
                );
                total += v.len();
                ensure!(total <= 4_194_304, "Report data exceeds 4 MiB");
            }
        }
        header = Some((
            layout.title.clone(),
            format!(
                "Project: {}    Variant: {}    Revision: {}",
                s.manifest.name, pop.name, layout.revision
            ),
        ));
    }
    ensure!(
        !t.rows.is_empty() && !t.columns.is_empty(),
        "BOM contains no data. Check the report filters"
    );
    let face = ttf_parser::Face::parse(epaint_default_fonts::UBUNTU_LIGHT, 0)
        .map_err(|_| anyhow::anyhow!("Missing BOM font"))?;
    let measure = |c: char| -> Result<f64> {
        let advance = face
            .glyph_index(c)
            .and_then(|id| face.glyph_hor_advance(id))
            .with_context(|| {
                format!("BOM font cannot print {c:?}. Change the report columns or source text")
            })?;
        Ok(advance as f64 * 2.65 / f64::from(face.units_per_em()))
    };
    if let Some((title, meta)) = &header {
        for (value, scale) in [(title, 4.0), (meta, 3.0)] {
            let width = value.chars().map(measure).sum::<Result<f64>>()? * scale / 2.5;
            ensure!(
                width < 245.,
                "Report header too wide. Shorten title, project, variant or revision"
            );
        }
    }
    for c in pop.name.chars() {
        measure(c)?;
    }
    // Leave room for shaping and cell spacing around the 2.5 mm type.
    let mut widths = vec![10f64; t.columns.len()];
    for values in std::iter::once(&t.columns).chain(t.rows.iter().map(|(_, r)| r)) {
        for (v, w) in values.iter().zip(&mut widths) {
            let mut len = 0.;
            for c in v.chars() {
                len += measure(if c.is_whitespace() { ' ' } else { c })?;
            }
            *w = w.max(len);
        }
    }
    let total = |widths: &[f64]| 24. + widths.iter().map(|w| w + 3.).sum::<f64>();
    let size = if total(&widths) <= 297. {
        [297., 210.]
    } else {
        [420., 297.]
    };
    for limit in (10..=100).rev() {
        if total(&widths) <= size[0] {
            break;
        }
        for w in &mut widths {
            *w = w.min(limit as f64);
        }
    }
    ensure!(
        total(&widths) <= size[0],
        "BOM too wide for A3. Choose fewer columns"
    );
    let wrap = |values: &[String]| -> Result<Vec<Vec<String>>> {
        let mut lines = vec![vec![String::new(); values.len()]];
        for (i, (v, w)) in values.iter().zip(&widths).enumerate() {
            let mut len = 0.;
            let mut j = 0;
            for raw in v.chars() {
                let c = if raw.is_whitespace() { ' ' } else { raw };
                let width = measure(c)?;
                if len + width > *w {
                    j += 1;
                    len = 0.;
                    if j == lines.len() {
                        lines.push(vec![String::new(); values.len()])
                    }
                }
                lines[j][i].push(c);
                len += width;
            }
        }
        Ok(lines)
    };
    let headings = wrap(&t.columns)?;
    let row = |page: &mut Page, values: &[String], y: f64| {
        let mut x = 12.;
        for (v, w) in values.iter().zip(&widths) {
            page.text([x, y], v, 2.5, INK);
            x += w + 3.;
        }
    };
    let mut pages = vec![];
    let mut y = size[1];
    for (_, values) in &t.rows {
        let lines = wrap(values)?;
        if y + 4. * lines.len() as f64 > size[1] - 7. {
            y = size[1]
        }
        for line in lines {
            if y > size[1] - 11. {
                let title = if let Some((label, _)) = &header {
                    format!("{label} · Page {}", pages.len() + 1)
                } else {
                    format!("Bill of Materials · {} · {}", pop.name, pages.len() + 1)
                };
                let mut page = Page::new(title.clone(), size, Color::Color);
                page.text([12., 12.], &title, 4., INK);
                y = 20.;
                if let Some((_, meta)) = &header {
                    page.text([12., 18.], meta, 3., INK);
                    y = 26.;
                }
                for line in &headings {
                    row(&mut page, line, y);
                    y += 4.;
                }
                page.line([12., y - 2.], [size[0] - 12., y - 2.], INK, 0.25);
                pages.push(page);
                y += 3.;
            }
            row(pages.last_mut().unwrap(), &line, y);
            y += 4.;
        }
        y += 1.;
    }
    pages.into_iter().map(|p| checked(p.finish())).collect()
}

pub(crate) fn pdf_files(
    s: &ProjectState,
    f: &Folder,
    p: &Profile,
) -> Result<Vec<(String, Vec<u8>)>> {
    if f.pdf.as_ref().is_some_and(|cfg| !cfg.separate)
        && f.links.contains(&G::Bom)
        && f.links.contains(&G::Draftsman)
    {
        ensure!(
            s.output_job.population(G::Bom) == s.output_job.population(G::Draftsman),
            "Match Bill of Materials and Draftsman variants"
        );
    }
    let (_, files) = pdf_paths(s, f)?;
    let separate = f.pdf.as_ref().unwrap().separate;
    let mut outputs = vec![];
    let mut all = vec![];
    for (i, &g) in f.links.iter().enumerate() {
        let pages = if g == G::Bom {
            bom_pages(s)?
        } else {
            print_output(s, g, &print_settings(p, g)?)?
        };
        if separate {
            outputs.push((files[i].clone(), pdf(&pages)?))
        } else {
            all.extend(pages)
        }
    }
    if !separate {
        outputs.push((files[0].clone(), pdf(&all)?))
    }
    Ok(outputs)
}
