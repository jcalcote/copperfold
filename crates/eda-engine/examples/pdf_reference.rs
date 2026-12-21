//! Build a native documentation fixture in a new directory and export the reopened job.
use eda_engine::{
    Command, Engine,
    export::generate,
    outputs::{Edit::*, profile},
    publishing::{Book, Drawing},
};
use eda_format::project_io::{load_project, save_all};
use eda_model::outputs::Generator::*;
use serde_json::json;
use std::{env, path::PathBuf};
fn main() -> anyhow::Result<()> {
    let mut args = env::args_os().skip(1);
    let src = PathBuf::from(args.next().expect("source .edaproj"));
    let dir = PathBuf::from(args.next().expect("new directory"));
    let mut e = Engine::new(load_project(&src)?);
    let mut book = Book::read(e.snapshot())?;
    book.documents.push(Drawing::standard(e.snapshot()));
    e.execute(
        e.revision(),
        Command::SetDocumentation { book: json!(book) },
    )?;
    let mut apply = |edit| {
        e.execute(e.revision(), Command::EditOutputs { edit })
            .unwrap()
    };
    apply(AddPdf {
        name: "Assembly".into(),
        child: "Books".into(),
        settings: Default::default(),
    });
    let generators = vec![Bom, Draftsman, SchematicPrints, PcbPrints];
    for &generator in &generators {
        if !profile(e.snapshot()).rows.contains(&generator) {
            e.execute(
                e.revision(),
                Command::EditOutputs {
                    edit: Add { generator },
                },
            )?;
        }
    }
    let mut board = vec![
        json!({"name":"Composite","setup":{"paper":[297,210],"margin":12}}),
        json!({"name":"Final","setup":{"paper":[420,297],"mirror":true,"layers":["bottom_copper","board_outline"]}}),
        json!({"name":"Mask Set","setup":{"paper":[210,297],"holes":false,"layers":["top_mask","board_outline"]}}),
    ];
    for l in e
        .snapshot()
        .pcb
        .board
        .layers()
        .iter()
        .filter(|l| l.bit() > 2)
    {
        board.push(json!({"name":format!("Power-Plane Set {}",l.gerber()),"setup":{"paper":[297,210],"layers":[l.gerber(),"board_outline"]}}));
    }
    for edit in [
        ConfigurePrint {
            generator: PcbPrints,
            settings: json!({"board":board}),
        },
        SetLinks { links: generators },
    ] {
        e.execute(e.revision(), Command::EditOutputs { edit })?;
    }
    std::fs::create_dir(&dir)?;
    let dst = dir.join(src.file_name().unwrap());
    save_all(&dst, e.snapshot())?;
    let e = Engine::new(load_project(&dst)?);
    generate(e.snapshot(), e.revision(), &dir.join("outputs"))?;
    Ok(())
}
