//! Build the two-job release tutorial in a new directory.
use eda_engine::{
    Command, Engine,
    outputs::{Edit::*, profile},
    publishing::{Book, Drawing},
};
use eda_format::project_io::{load_project, save_all};
use eda_model::outputs::{Generator::*, PdfSettings, Registration};
use serde_json::json;
use std::{env, path::PathBuf};
fn main() -> anyhow::Result<()> {
    let mut args = env::args_os().skip(1);
    let source = PathBuf::from(args.next().expect("routed power_io.edaproj"));
    let root = std::path::absolute(args.next().expect("new directory"))?;
    let mut e = Engine::new(load_project(&source)?);
    let mut book = Book::read(e.snapshot())?;
    book.documents.push(Drawing::standard(e.snapshot()));
    e.execute(
        e.revision(),
        Command::SetDocumentation { book: json!(book) },
    )?;
    let fab = profile(e.snapshot()).id;
    let layers = e.snapshot().output_job.gerber_layers.clone();
    for edit in [
        ConfigurePlots {
            registration: Registration::default(),
            layers,
        },
        SetLinks {
            links: vec![Gerber, Drill, Drc],
        },
        AddJob {
            name: "Assembly".into(),
        },
        Add {
            generator: PickPlace,
        },
        ConfigureReport {
            generator: PickPlace,
            report: Default::default(),
            flags: vec![],
        },
        SetLinks {
            links: vec![PickPlace],
        },
        Add { generator: Bom },
        Add {
            generator: Draftsman,
        },
    ] {
        e.execute(e.revision(), Command::EditOutputs { edit })?;
    }
    let p = profile(e.snapshot());
    for edit in [
        SelectFolder {
            id: p.folders[1].id,
        },
        ChangePdf {
            name: "PDF".into(),
            child: "Books".into(),
            settings: PdfSettings {
                separate: true,
                ..Default::default()
            },
        },
        SetLinks {
            links: vec![Bom, Draftsman],
        },
    ] {
        e.execute(e.revision(), Command::EditOutputs { edit })?;
    }
    std::fs::create_dir(&root)?;
    let path = root.join(source.file_name().unwrap());
    save_all(&path, e.snapshot())?;
    load_project(&path)?;
    println!(
        "{}",
        json!({"destination":root.join("releases/[ProjectName]"),"zip":false,"sources":"Sources","sets":[{"kind":"fabrication","child":"Fabrication","jobs":[fab]},{"kind":"assembly","child":"Assembly","jobs":[p.id]}]})
    );
    Ok(())
}
