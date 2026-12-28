use crate::publishing::Book;
use eda_model::{
    Id, OutputJob, ProjectState,
    outputs::{Folder, Generator as G, Layout, Profile},
    project::FabricationOutput as F,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Edit {
    ManageFolder {
        release_managed: bool,
    },
    ConfigureCopies {
        files: Vec<String>,
    },
    Remove {
        generator: G,
    },
    AddJob {
        name: String,
    },
    DuplicateJob {
        name: String,
    },
    RenameJob {
        name: String,
    },
    SelectJob {
        id: Id,
    },
    DeleteJob {
        id: Id,
    },
    AddPdf {
        name: String,
        child: String,
        settings: eda_model::outputs::PdfSettings,
    },
    DuplicatePdf {
        name: String,
        child: String,
        settings: eda_model::outputs::PdfSettings,
    },
    ChangePdf {
        name: String,
        child: String,
        settings: eda_model::outputs::PdfSettings,
    },
    MoveContainer {
        position: usize,
    },
    ConfigurePrint {
        generator: G,
        settings: serde_json::Value,
    },
    AddFolder {
        name: String,
        child: String,
    },
    DuplicateFolder {
        name: String,
        child: String,
    },
    ChangeFolder {
        name: String,
        child: String,
    },
    SelectFolder {
        id: Id,
    },
    DeleteFolder {
        id: Id,
    },
    AddSchematic {
        settings: serde_json::Value,
    },
    Add {
        generator: G,
    },
    SetSeparate {
        separate: bool,
    },
    SetPopulation {
        generator: G,
        variant_id: Option<Id>,
    },
    ConfigureReport {
        generator: G,
        report: eda_model::outputs::Report,
        flags: Vec<eda_model::project::AssemblyOutput>,
    },
    ConfigureReviewedPlots {
        registration: eda_model::outputs::Registration,
        layers: Vec<String>,
        #[serde(default)]
        all_copper: Option<bool>,
    },
    ConfigureCopper {
        registration: eda_model::outputs::Registration,
        layers: Vec<String>,
        all_copper: bool,
    },
    ConfigurePlots {
        registration: eda_model::outputs::Registration,
        layers: Vec<String>,
    },
    SetLinks {
        links: Vec<G>,
    },
}
pub(crate) const SOURCE_REVIEW: &str = "extension.kicad_plot";
pub fn pending_plot_review(j: &OutputJob, drill: bool) -> bool {
    j.extensions.get(SOURCE_REVIEW).is_some_and(|flags| {
        flags.get("pending").is_none_or(|v| v != "0")
            && (!drill || flags.get("registration").is_none_or(|v| v != "0"))
    })
}
pub const FAB: [F; 6] = [
    F::DrillDrawingTop,
    F::DrillDrawingBottom,
    F::DrillGuide,
    F::DrillCoordinates,
    F::IpcNetlist,
    F::TestCoverage,
];
pub fn profile(s: &ProjectState) -> Profile {
    profile_for(s, &s.output_job)
}
pub fn profile_for(s: &ProjectState, j: &OutputJob) -> Profile {
    if let Some(l) = &j.layout {
        return l.active.clone();
    }
    let mut p = Profile::new(j.id, Id::from_u128(j.id.as_u128() ^ 1));
    for g in G::ALL.into_iter().filter(|g| !g.print()) {
        let enabled = match g {
            G::Gerber => !j.gerber_layers.is_empty(),
            G::Drc => j.drc_enabled,
            G::Drill => j.drill_enabled,
            G::Pdf => Book::read_for_job(s, j)
                .is_ok_and(|b| b.schematic_pdf || b.board_pdf || b.drawing_pdf),
            G::Fabrication => FAB.iter().any(|k| j.fabrication_enabled(*k)),
            _ => g.assembly().is_some_and(|a| j.assembly_enabled(a)),
        };
        if !matches!(g, G::Erc | G::CopyFiles)
            && (g != G::Drc || enabled)
            && g.assembly().is_none_or(|a| j.has_job_output(a))
        {
            p.rows.push(g);
        }
        if enabled {
            p.folders[0].links.push(g);
        }
    }
    p
}
pub fn link(j: &mut OutputJob, g: G, enabled: bool) {
    if let Some(l) = &mut j.layout {
        let p = &mut l.active;
        if enabled && !p.rows.contains(&g) {
            p.rows.push(g);
        }
        let f = p.folders.iter_mut().find(|f| f.id == p.selected).unwrap();
        if !enabled {
            f.links.retain(|k| *k != g);
        } else if !f.links.contains(&g) {
            f.links.push(g);
        }
    }
}
fn swap(j: &mut OutputJob, l: &mut Layout, index: usize) {
    let revision = j.revision;
    let (p, other) = &mut l.inactive[index];
    std::mem::swap(p, &mut l.active);
    std::mem::swap(j, other);
    j.revision = revision;
    other.revision = 0;
}
pub(crate) fn edit(s: &mut ProjectState, edit: Edit) -> Result<Vec<Id>, String> {
    use Edit::*;
    let mut ids = vec![s.output_job.id];
    if s.output_job.layout.is_none() {
        let p = profile(s);
        // Split legacy embedded drawings into shared native drawing documents before switching.
        if s.drawings.is_empty() {
            let b = Book::read(s).map_err(|e| e.to_string())?;
            if !b.documents.is_empty() {
                ids.extend(
                    crate::publishing::set_book(s, serde_json::json!(b))
                        .map_err(|e| e.to_string())?,
                );
                ids.sort();
                ids.dedup();
            }
        }
        s.output_job.layout = Some(Layout {
            active: p,
            inactive: vec![],
        });
    }
    let edit = if let AddSchematic { settings } = edit {
        let active = &mut s.output_job.layout.as_mut().unwrap().active;
        if !active.rows.contains(&G::SchematicPrints) {
            active.rows.push(G::SchematicPrints);
        }
        ConfigurePrint {
            generator: G::SchematicPrints,
            settings,
        }
    } else {
        edit
    };
    if let ConfigurePrint {
        generator,
        settings,
    } = &edit
    {
        crate::publishing::print_output(
            s,
            *generator,
            &serde_json::from_value(settings.clone()).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
    }
    let validate_template =
        matches!(&edit,ConfigureReport{report,generator:G::Bom,..} if report.template.is_some());
    let validate_paths = matches!(
        edit,
        AddPdf { .. }
            | ChangePdf { .. }
            | DuplicatePdf { .. }
            | AddFolder { .. }
            | ChangeFolder { .. }
            | DuplicateFolder { .. }
            | SetLinks { .. }
    );
    let j = &mut s.output_job;
    let mut l = j.layout.take().unwrap();
    let p = &mut l.active;
    let index = p
        .folders
        .iter()
        .position(|f| f.id == p.selected)
        .ok_or("Missing folder")?;
    let duplicate = matches!(
        edit,
        DuplicateJob { .. } | DuplicatePdf { .. } | DuplicateFolder { .. }
    );
    let reviewed = matches!(edit, ConfigureReviewedPlots { .. });
    let intent = match &edit {
        ConfigureReviewedPlots { all_copper, .. } => *all_copper,
        ConfigureCopper { all_copper, .. } => Some(*all_copper),
        _ => None,
    };
    match edit {
        AddJob { name } | DuplicateJob { name } => {
            let mut next = j.clone();
            next.name = name;
            let mut next_profile = Profile::new(Id::new_v4(), Id::new_v4());
            if duplicate {
                next_profile.all_copper = p.all_copper;
                next_profile.copies = p.copies.clone();
                next_profile.prints = p.prints.clone();
                next_profile.publication = p.publication.clone();
                next_profile.rows = p.rows.clone();
                next_profile.folders = p.folders.clone();
                for (i, f) in next_profile.folders.iter_mut().enumerate() {
                    f.id = Id::new_v4();
                    if i == index {
                        next_profile.selected = f.id;
                    }
                }
            } else {
                next_profile.folders.push(Folder {
                    manual: false,
                    id: Id::new_v4(),
                    name: "PDF".into(),
                    child: String::new(),
                    links: vec![],
                    pdf: Some(Default::default()),
                });
                next.registration = None;
                next.variant_id = None;
                next.extensions.clear();
                next.drc_enabled = false;
                next.drill_enabled = false;
                next.gerber_layers = s
                    .pcb
                    .board
                    .layers()
                    .into_iter()
                    .map(eda_model::Layer::gerber)
                    .chain(["board_outline".into()])
                    .collect();
            }
            let i = l.inactive.len();
            l.inactive.push((next_profile, next));
            swap(j, &mut l, i);
        }
        RenameJob { name } => j.name = name,
        SelectJob { id } => {
            let i = l
                .inactive
                .iter()
                .position(|(p, _)| p.id == id)
                .ok_or("Choose another job")?;
            swap(j, &mut l, i);
        }
        DeleteJob { id } => {
            if id != p.id || l.inactive.is_empty() {
                return Err("Select a job to delete and retain one job".into());
            }
            swap(j, &mut l, 0);
            l.inactive.remove(0);
        }
        ConfigurePrint {
            generator,
            settings,
        } => {
            p.prints.insert(generator, settings);
        }
        MoveContainer { position } => {
            if !(1..=p.folders.len()).contains(&position) {
                return Err("Invalid container position".into());
            }
            let f = p.folders.remove(index);
            p.folders.insert(position - 1, f);
        }
        AddPdf {
            name,
            child,
            settings,
        }
        | DuplicatePdf {
            name,
            child,
            settings,
        } => {
            if duplicate && p.folders[index].pdf.is_none() {
                return Err("Select a PDF first".into());
            }
            p.selected = Id::new_v4();
            p.folders.push(Folder {
                manual: false,
                id: p.selected,
                name,
                child,
                pdf: Some(settings),
                links: if duplicate {
                    p.folders[index].links.clone()
                } else {
                    vec![]
                },
            });
        }
        ChangePdf {
            name,
            child,
            settings,
        } => {
            let f = &mut p.folders[index];
            if f.pdf.is_none() {
                return Err("Select a PDF first".into());
            }
            f.name = name;
            f.child = child;
            f.pdf = Some(settings);
        }
        AddFolder { name, child } | DuplicateFolder { name, child } => {
            if duplicate && p.folders[index].pdf.is_some() {
                return Err("Select a folder first".into());
            }
            p.selected = Id::new_v4();
            p.folders.push(Folder {
                manual: duplicate && p.folders[index].manual,
                pdf: None,
                id: p.selected,
                name,
                child,
                links: if duplicate {
                    p.folders[index].links.clone()
                } else {
                    vec![]
                },
            });
        }
        SelectFolder { id } => p.selected = id,
        ChangeFolder { name, child } => {
            if p.folders[index].pdf.is_some() {
                return Err("Use PDF Settings".into());
            }
            p.folders[index].name = name;
            p.folders[index].child = child;
        }
        DeleteFolder { id } => {
            if id != p.selected || p.folders.len() == 1 {
                return Err("Retain one folder".into());
            }
            p.folders.remove(index);
            p.selected = p.folders[0].id;
        }
        ManageFolder { release_managed } => {
            if p.folders[index].pdf.is_some() {
                return Err("Use PDF Settings".into());
            }
            p.folders[index].manual = !release_managed;
        }
        ConfigureCopies { files } => {
            if !p.rows.contains(&G::CopyFiles) {
                return Err("Add Copy Files first".into());
            }
            crate::release::check_copies(&files).map_err(|e| e.to_string())?;
            p.copies = files;
        }
        Remove { generator } => {
            if !generator.removable() || !p.rows.contains(&generator) {
                return Err("Select an existing folder output".into());
            }
            // Delete the row from this logical job, including mappings into other
            // containers. Keep shared plot/drill registration and layer settings.
            p.publication.variants.remove(&generator);
            p.publication.reports.remove(&generator);
            if let Some(a) = generator.assembly() {
                j.remove_job_output(a);
            }
            if matches!(generator, G::Bom | G::PickPlace) {
                for &flag in crate::assembly::flags(generator) {
                    j.set_assembly_enabled(flag, false);
                }
            }
            if generator == G::Fabrication {
                for flag in FAB {
                    j.set_fabrication_enabled(flag, false);
                }
            }
            if generator == G::CopyFiles {
                p.copies.clear()
            }
            p.rows.retain(|g| *g != generator);
            for f in &mut p.folders {
                f.links.retain(|g| *g != generator);
            }
        }
        AddSchematic { .. } => unreachable!(),
        Add { generator } => {
            p.rows.push(generator);
            if let Some(a) = generator.assembly() {
                j.add_job_output(a);
            }
        }
        SetSeparate { separate } => p.publication.separate = separate,
        SetPopulation {
            generator,
            variant_id,
        } => {
            if !p.rows.contains(&generator)
                || !generator.population()
                || variant_id.is_some_and(|id| !s.manifest.variants.contains_key(&id))
            {
                return Err("Missing output or variant".into());
            }
            p.publication.variants.insert(generator, variant_id);
        }
        ConfigureReport {
            generator,
            report,
            flags,
        } => {
            if !p.rows.contains(&generator) {
                return Err("Add output first".into());
            }
            crate::assembly::configure(j, p, generator, report, &flags)?;
        }
        ConfigureReviewedPlots {
            registration,
            layers,
            ..
        }
        | ConfigureCopper {
            registration,
            layers,
            ..
        }
        | ConfigurePlots {
            registration,
            layers,
        } => {
            if !registration.valid() {
                return Err("Invalid Gerber/NC origin".into());
            }
            if layers.is_empty() && p.folders.iter().any(|f| f.links.contains(&G::Gerber)) {
                return Err("Choose a layer or unlink Gerber first".into());
            }
            if layers
                .iter()
                .filter_map(|l| eda_model::Layer::from_plot(l))
                .any(|l| l.bit() & s.pcb.board.mask() == 0)
            {
                return Err("Reselect missing copper layers".into());
            }
            if let Some(all) = intent {
                if all
                    && !s
                        .pcb
                        .board
                        .layers()
                        .iter()
                        .all(|l| layers.contains(&l.gerber()))
                {
                    return Err(
                        "Select every copper layer before enabling automatic expansion".into(),
                    );
                }
                p.all_copper = Some(all);
            } else if layers != j.gerber_layers && p.all_copper.is_some() {
                p.all_copper = Some(false);
            }
            if reviewed {
                if !layers.iter().any(|k| k == "board_outline")
                    || s.pcb
                        .board
                        .layers()
                        .iter()
                        .any(|l| !layers.contains(&l.gerber()))
                {
                    return Err("Review requires every copper layer and the board outline.".into());
                }
                let flags = j
                    .extensions
                    .get_mut(SOURCE_REVIEW)
                    .ok_or("No imported preset to review")?;
                flags.insert("pending".into(), "0".into());
            }
            j.registration = Some(registration);
            j.gerber_layers = layers;
        }
        SetLinks { links } => {
            if links.contains(&G::Gerber) && j.gerber_layers.is_empty() {
                return Err("Configure at least one layer before linking Gerber".into());
            }
            p.folders[index].links = links;
        }
    }
    if let Some(f) = l.active.folder() {
        j.drill_enabled = f.links.contains(&G::Drill);
        j.drc_enabled = f.links.contains(&G::Drc);
        for g in G::ALL {
            if let Some(a) = g.assembly() {
                if l.active.rows.contains(&g) {
                    j.add_job_output(a);
                }
                j.set_assembly_enabled(a, f.links.contains(&g));
            }
        }
    }
    j.layout = Some(l);
    j.check_layout()?;
    if validate_template {
        crate::publishing::bom_pages(s).map_err(|e| e.to_string())?;
    }
    if validate_paths {
        crate::publishing::check_paths(s).map_err(|e| e.to_string())?;
    }
    Ok(ids)
}

/// Rebinding project-scoped PCB rules changes the Draftsman source hash.
/// Keep current drawings current and leave stale drawings stale. Inspect
/// every logical job, including inactive containers, without generating files.
pub fn prepare_template_outputs(
    original: &ProjectState,
    copy: &mut ProjectState,
) -> anyhow::Result<()> {
    use anyhow::ensure;
    let mut book = Book::read(original)?;
    for drawing in &mut book.documents {
        ensure!(
            drawing
                .variant
                .is_none_or(|id| copy.manifest.variants.contains_key(&id)),
            "Missing drawing variant"
        );
        if !drawing.stale(original) {
            drawing.refresh(copy);
            if let Some(file) = copy.drawings.get_mut(&drawing.id) {
                file.content["source"] = drawing.source.clone().into();
            }
        }
    }
    if original.drawings.is_empty() && !book.documents.is_empty() {
        let raw = serde_json::to_string(&serde_json::to_string(&book)?)?;
        copy.output_job
            .extensions
            .entry("extension.documentation".into())
            .or_default()
            .insert("book".into(), raw);
    }

    for (profile, job) in crate::release::profiles(copy) {
        let mut review = copy.job_view(job.id).map_err(anyhow::Error::msg)?;
        if profile.id != self::profile(&review).id {
            edit(&mut review, Edit::SelectJob { id: profile.id }).map_err(anyhow::Error::msg)?;
        }
        Book::read(&review)?;
        for id in profile
            .publication
            .variants
            .values()
            .copied()
            .chain([review.output_job.variant_id])
            .flatten()
        {
            ensure!(
                review.manifest.variants.contains_key(&id),
                "Missing job variant"
            );
        }
        for folder in &profile.folders {
            if let Some(layout) = &mut review.output_job.layout {
                layout.active.selected = folder.id;
            }
            crate::publishing::check_paths(&review)?;
        }
    }
    Ok(())
}

fn pdf_folder() -> Folder {
    Folder {
        id: Id::new_v4(),
        manual: false,
        name: "PDF".into(),
        child: String::new(),
        links: vec![],
        pdf: Some(Default::default()),
    }
}
pub fn initial(s: &ProjectState, mut job: OutputJob) -> OutputJob {
    let mut active = profile_for(s, &job);
    active.folders.push(pdf_folder());
    job.layout = Some(Layout {
        active,
        inactive: vec![],
    });
    job
}
pub fn blank(id: Id) -> OutputJob {
    let mut active = Profile::new(Id::new_v4(), Id::new_v4());
    active.folders.insert(0, pdf_folder());
    active.selected = active.folders[0].id;
    OutputJob {
        id,
        name: "Default".into(),
        layout: Some(Layout {
            active,
            inactive: vec![],
        }),
        ..Default::default()
    }
}

pub fn directory(s: &ProjectState) -> Vec<serde_json::Value> {
    s.manifest
        .documents
        .iter()
        .filter(|d| d.kind == eda_model::DocumentKind::OutputJob)
        .map(|d| {
            let j = s.job(d.id);
            serde_json::json!({
                "job_id": d.id,
                "path": d.path,
                "primary": s.manifest.primary_job() == Some(d.id),
                "error": s.unavailable_jobs.get(&d.id),
                "job": j,
                "active": j.map(|j| profile_for(s,j))
            })
        })
        .collect()
}

pub fn validate_file(s: &ProjectState, id: Id) -> anyhow::Result<()> {
    let file = s
        .job(id)
        .ok_or_else(|| anyhow::anyhow!("Output job unavailable"))?;
    file.check_layout().map_err(anyhow::Error::msg)?;
    for (p, job) in crate::release::profiles(s)
        .into_iter()
        .filter(|(_, j)| j.id == id)
    {
        validate_inputs(s, &p, job)?;
        crate::release::check_copies(&p.copies)?;
        for path in &p.copies {
            anyhow::ensure!(
                s.manifest.attachments.values().any(|v| v == path),
                "Add Copy Files input {path} before restoring {}",
                job.name
            );
        }
    }
    Ok(())
}
pub(crate) fn validate_inputs(s: &ProjectState, p: &Profile, j: &OutputJob) -> anyhow::Result<()> {
    use anyhow::ensure;
    j.check_layout().map_err(anyhow::Error::msg)?;
    for id in p
        .publication
        .variants
        .values()
        .copied()
        .chain([j.variant_id])
        .flatten()
    {
        ensure!(
            s.manifest.variants.contains_key(&id),
            "Missing variant · {}",
            j.name
        );
    }
    for (g, r) in &p.publication.reports {
        crate::assembly::validate(*g, r).map_err(anyhow::Error::msg)?;
        crate::assembly::validate_designators(s, *g, r).map_err(anyhow::Error::msg)?;
    }
    for key in &j.gerber_layers {
        if let Some(layer) = eda_model::Layer::from_plot(key) {
            ensure!(
                s.pcb.board.layers().contains(&layer),
                "Unavailable plot layer {key}"
            )
        }
    }
    let mut view = s.job_view(j.id).map_err(anyhow::Error::msg)?;
    view.output_job = j.clone();
    view.output_job.layout = Some(Layout {
        active: p.clone(),
        inactive: vec![],
    });
    let _ = Book::read(&view)?;
    for &g in p.prints.keys() {
        let settings = crate::publishing::print_settings(p, g)?;
        match &settings {
            crate::publishing::PrintSettings::Drawing {
                document: None,
                sheets,
                ..
            } if sheets.is_empty() && g == G::Draftsman => {}
            _ => {
                crate::publishing::print_output(&view, g, &settings)?;
            }
        }
    }
    Ok(())
}
