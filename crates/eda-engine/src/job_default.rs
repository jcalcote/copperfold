//! Portable standalone Output Jobs. Validate every profile independently of
//! current visibility, selected container and generator enablement.
use crate::{
    assembly, outputs,
    publishing::{self, Book, Print, PrintSettings},
};
use anyhow::{Context, Result, bail, ensure};
use eda_model::{
    Id, Layer, OutputJob, ProjectState,
    outputs::{Generator as G, Layout, Profile},
    project::{AssemblyOutput, FabricationOutput},
};
use std::collections::HashSet;

pub fn read(bytes: &[u8]) -> Result<OutputJob> {
    let mut j = eda_format::manifest::parse_output_template(std::str::from_utf8(bytes)?)?;
    if j.layout.is_none() {
        let mut s = crate::fixture::empty_project("Template");
        s.output_job = j;
        let active = outputs::profile(&s);
        j = s.output_job;
        j.layout = Some(Layout {
            active,
            inactive: vec![],
        });
    }
    validate(&j, None)?;
    Ok(j)
}

pub fn profiles(j: &OutputJob) -> impl Iterator<Item = (&Profile, &OutputJob)> {
    j.layout.iter().flat_map(move |l| {
        std::iter::once((&l.active, j)).chain(l.inactive.iter().map(|(p, j)| (p, j)))
    })
}

fn layers(keys: &[String], destination: Option<&ProjectState>) -> Result<()> {
    ensure!(
        OutputJob::valid_layers(keys),
        "Reselect valid, distinct layers"
    );
    if let Some(s) = destination {
        for key in keys {
            if let Some(layer) = Layer::from_plot(key) {
                ensure!(
                    s.pcb.board.layers().contains(&layer),
                    "Layer {key} unavailable. Add a matching PCB first or reselect the source layers."
                );
            }
        }
    }
    Ok(())
}

fn print(p: &Print, destination: Option<&ProjectState>) -> Result<()> {
    p.check()?;
    ensure!(
        p.sheets.is_empty(),
        "Remove explicit sheet IDs and choose all sheets"
    );
    ensure!(
        p.paper
            .is_none_or(|size| size.iter().all(|d| *d > 2. * p.margin)),
        "Reduce print margins"
    );
    layers(
        &p.layer_colors.keys().cloned().collect::<Vec<_>>(),
        destination,
    )?;
    layers(&p.layers, destination)
}

fn schematic_print(setup: &Print, destination: Option<&ProjectState>) -> Result<()> {
    print(setup, destination)?;
    ensure!(
        setup.layer_colors.is_empty()
            && !setup.mirror
            && setup.holes
            && setup.layers == Print::default().layers,
        "Remove board settings from schematic prints"
    );
    Ok(())
}

fn extensions(j: &OutputJob, destination: Option<&ProjectState>) -> Result<()> {
    for (section, values) in &j.extensions {
        for (key, value) in values {
            if section == "extension.documentation" && key == "book" {
                let b: Book = serde_json::from_str(&serde_json::from_str::<String>(value)?)?;
                ensure!(
                    b.documents.is_empty() && b.drawing_output.selected.is_empty(),
                    "Remove embedded drawings and choose all drawings"
                );
                schematic_print(&b.schematic, destination)?;
                let mut board = b.board.clone();
                // The legacy PCB renderer uses A4 landscape for unspecified paper.
                board.paper.get_or_insert([297., 210.]);
                print(&board, destination)?;
                print(&b.drawing_output.layout(), destination)?;
                ensure!(!b.board.layers.is_empty(), "Select PCB print layers");
                b.check_settings()?;
                continue;
            }
            ensure!(
                value == "1",
                "Invalid flag or unsupported extension {section}.{key}. Remove it in a copy."
            );
            let name = serde_json::Value::String(key.clone());
            match section.as_str() {
                "extension.assembly" | "extension.outputs" => {
                    let a: AssemblyOutput = serde_json::from_value(name).with_context(|| {
                        format!(
                            "Remove unsupported assembly setting {key} or select Base population"
                        )
                    })?;
                    ensure!(
                        section == "extension.assembly" || a.is_job_output(),
                        "Invalid output {key}"
                    );
                }
                "extension.fabrication" => {
                    serde_json::from_value::<FabricationOutput>(name)?;
                }
                _ => bail!("Remove unsupported extension {section} in a copy"),
            }
        }
        ensure!(!values.is_empty(), "Remove empty extension {section}");
    }
    Ok(())
}

fn check_profile(
    p: &Profile,
    j: &OutputJob,
    destination: Option<&ProjectState>,
    scratch: &mut ProjectState,
) -> Result<()> {
    ensure!(
        p.copies.is_empty(),
        "Remove Copy Files attachments before reuse"
    );
    ensure!(
        j.variant_id.is_none() && p.publication.variants.values().all(Option::is_none),
        "Choose Base for the job and all per-output variants"
    );
    for (g, r) in &p.publication.reports {
        ensure!(
            r.designators.is_empty(),
            "Clear explicit designator filters before reuse"
        );
        assembly::validate(*g, r).map_err(anyhow::Error::msg)?;
        assembly::validate_coordinates(r, |a| j.assembly_enabled(a)).map_err(anyhow::Error::msg)?;
    }
    extensions(j, destination)?;
    layers(&j.gerber_layers, destination)?;
    ensure!(
        !j.gerber_layers.is_empty() || !p.folders.iter().any(|f| f.links.contains(&G::Gerber)),
        "Configure linked Gerber layers"
    );
    ensure!(
        p.all_copper != Some(true) || both_outer(j),
        "All copper requires both outer layers"
    );
    for &g in p.prints.keys() {
        match (g, publishing::print_settings(p, g)?) {
            (G::SchematicPrints, PrintSettings::Schematic(setup)) => {
                schematic_print(&setup, destination)?;
            }
            (G::PcbPrints, PrintSettings::Board(pages)) => {
                let mut names = HashSet::new();
                ensure!(!pages.is_empty(), "Add a PCB print page");
                for page in pages {
                    print(&page.setup, destination)?;
                    ensure!(
                        page.setup.paper.is_some()
                            && !page.setup.layers.is_empty()
                            && !page.name.trim().is_empty()
                            && names.insert(page.name.to_lowercase()),
                        "Choose PCB paper, layers and unique page names"
                    );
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
                    document.is_none() && sheets.is_empty(),
                    "Choose all drawings without sheet IDs"
                );
                print(
                    &Print {
                        paper,
                        margin,
                        scale,
                        ..Default::default()
                    },
                    destination,
                )?;
            }
            _ => bail!("Repair mismatched {g:?} settings"),
        }
    }
    scratch.output_job = OutputJob {
        layout: Some(Layout {
            active: p.clone(),
            inactive: vec![],
        }),
        ..j.clone()
    };
    for f in &p.folders {
        scratch.output_job.layout.as_mut().unwrap().active.selected = f.id;
        publishing::check_paths(scratch)?;
        if f.pdf.as_ref().is_some_and(|cfg| cfg.separate) {
            let mut collated = f.clone();
            collated.pdf.as_mut().unwrap().separate = false;
            collated.child.clear();
            publishing::pdf_paths(scratch, &collated)?;
        }
    }
    Ok(())
}

pub fn both_outer(j: &OutputJob) -> bool {
    ["top_copper", "bottom_copper"]
        .iter()
        .all(|k| j.gerber_layers.iter().any(|l| l == k))
}

pub fn validate(job: &OutputJob, destination: Option<&ProjectState>) -> Result<()> {
    ensure!(
        !job.id.is_nil() && job.layout.is_some(),
        "Review a native Output Job File"
    );
    job.check_layout().map_err(anyhow::Error::msg)?;
    let mut scratch =
        crate::fixture::empty_project(destination.map_or("Template", |s| &s.manifest.name));
    for (p, j) in profiles(job) {
        check_profile(p, j, destination, &mut scratch)
            .with_context(|| format!("Output Job {}", j.name))?;
    }
    Ok(())
}

pub(crate) fn instantiate(s: &ProjectState, mut j: OutputJob, id: Id) -> Result<OutputJob> {
    validate(&j, Some(s))?;
    let mut l = j.layout.take().context("Review Output Job profiles")?;
    for (p, job) in
        std::iter::once((&mut l.active, &mut j)).chain(l.inactive.iter_mut().map(|(p, j)| (p, j)))
    {
        ensure!(
            !both_outer(job) || p.all_copper.is_some(),
            "Choose all copper or explicit layers for {}",
            job.name
        );
        p.all_copper.get_or_insert(false);
        job.id = id;
        job.revision = 0;
        p.id = Id::new_v4();
        for f in &mut p.folders {
            let selected = f.id == p.selected;
            f.id = Id::new_v4();
            if selected {
                p.selected = f.id;
            }
        }
    }
    j.layout = Some(l);
    Ok(j)
}
