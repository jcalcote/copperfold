//! Machine-readable input for scripts/generic_catalog.py.
use eda_engine::generic::{ALL, display_symbol, pattern};
use eda_model::Symbol;
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn drawing(s: &Symbol) -> Value {
    json!({"leads":s.pin_name_offset.is_some(),"pins":s.pins.iter().map(|p|json!([p.number,p.name,p.position.x,p.position.y])).collect::<Vec<_>>(),
 "solid":s.artwork.iter().enumerate().filter_map(|(i,l)|(l.filled && !l.ink.background).then_some(i)).collect::<Vec<_>>(),
 "paths":s.artwork.iter().map(|l|json!([l.filled,l.width,l.vertices.iter().map(|p|[p.x,p.y]).collect::<Vec<_>>()])).collect::<Vec<_>>(),
 "labels":s.annotations.iter().map(|t|json!([t.value,t.position.x,t.position.y,t.height])).collect::<Vec<_>>()})
}
fn main() -> anyhow::Result<()> {
    let mut families = Vec::new();
    let mut patterns = BTreeMap::new();
    for f in ALL {
        let s = f.part(&f.draft().package)?.symbol;
        let a = drawing(&display_symbol(&s, false));
        let b = drawing(&display_symbol(&s, true));
        families.push(json!({"key":f.key,"name":f.name,"group":f.group,"value":f.default,"packages":f.packages,"ansi":a,"iec":b,"model":!s.import.unwrap().spice_models.is_empty()}));
        for pkg in f.packages.split_whitespace() {
            let fp = pattern(pkg)?;
            patterns.insert(pkg,json!({"array":eda_engine::generic::array_preset(pkg).ok(),"pads":fp.pads.iter().map(|p|json!([p.number,p.position.x,p.position.y,p.width,p.height,p.drill,format!("{:?}",p.shape)])).collect::<Vec<_>>(),
 "legend":fp.legend.iter().map(|l|json!([l.width,l.vertices.iter().map(|p|[p.x,p.y]).collect::<Vec<_>>()])).collect::<Vec<_>>() }));
        }
    }
    let mut guides = Vec::new();
    for a in eda_engine::generic::guide_examples() {
        let fp = eda_engine::generic::array_pattern(std::slice::from_ref(&a))?;
        guides.push(json!({"label":eda_engine::generic::guide_name(a.guide.unwrap()),"array":a,"pads":fp.pads.iter().map(|p|json!([p.number,p.position.x,p.position.y,p.width,p.height,p.drill])).collect::<Vec<_>>(),"assembly":fp.details.assembly,"courtyard":fp.details.courtyard,"silk":fp.legend.iter().map(|l|&l.vertices).collect::<Vec<_>>()}));
    }
    let mut packages = Vec::new();
    for family in eda_engine::library::packages::FAMILIES {
        let preset = family.preset();
        let f = eda_engine::library::packages::generate(&preset)?.footprint;
        packages.push(json!({"name":preset.name,"windows":f.process_windows,"pads":f.pads.iter().map(|p|json!([p.number,p.position.x,p.position.y,p.width,p.height,p.drill,format!("{:?}",p.shape)])).collect::<Vec<_>>(),"legend":f.legend.iter().map(|l|json!([l.width,l.vertices.iter().map(|p|[p.x,p.y]).collect::<Vec<_>>()])).collect::<Vec<_>>() }));
    }
    use eda_engine::generic::{family, physical as generator};
    use eda_model::physical::Density;
    let mut sizing = vec![];
    for key in ["r", "555"] {
        let mut r = generator::calculation_example(family(key).unwrap()).unwrap();
        for density in [Density::Most, Density::Nominal, Density::Least] {
            r.calculation.as_mut().unwrap().density = density;
            let f = generator::generate(&r)?;
            let report = generator::calculate(&r)?.unwrap();
            sizing.push(json!({"name":f.name,"sizing":report,"courtyard":f.details.courtyard,"pads":f.pads.iter().map(|p|json!([p.number,p.position.x,p.position.y,p.width,p.height,p.drill,format!("{:?}",p.shape)])).collect::<Vec<_>>(),"legend":f.legend.iter().map(|l|json!([l.width,l.vertices.iter().map(|p|[p.x,p.y]).collect::<Vec<_>>()])).collect::<Vec<_>>() }));
        }
    }
    let mut models = vec![];
    let mut radial = Vec::new();
    let mut physical = Vec::new();
    for key in ["r", "d", "film", "c", "terminal", "555", "qfn", "electro"] {
        for recipe in eda_engine::generic::family(key).unwrap().physical_presets() {
            let list = if key == "electro" {
                &mut radial
            } else {
                &mut physical
            };
            let f = eda_engine::generic::physical::generate(&recipe)?;
            let mut physical = f.details.physical.as_deref().unwrap().clone();
            physical.recipe.body = Some(eda_model::physical::GeneratedBody {
                below_face_um: if f.pads[0].drill > 0 { 3000 } else { 0 },
            });
            let model = eda_engine::mechanical::package_model(&physical)?;
            let triangles = model
                .solids
                .iter()
                .map(|shell| {
                    shell
                        .iter()
                        .map(|t| t.map(|v| v.map(|x| (x * 1000.).round() as i32)))
                        .collect::<Vec<_>>()
                })
                .collect::<Vec<_>>();
            models.push(json!({"name":format!("{key} · {}",f.name),"shells":triangles,"bounds":model.bounds(),"pads":f.pads.iter().map(|p|[p.position.x as f64*0.00254,p.position.y as f64*0.00254,0.]).collect::<Vec<_>>()}));
            list.push(json!({"name":f.name,"family":key,"windows":f.process_windows,"envelope":f.details.physical.as_ref().unwrap().envelope,"recipe":recipe,"pads":f.pads.iter().map(|p|json!([p.number,p.position.x,p.position.y,p.width,p.height,p.drill,format!("{:?}",p.shape)])).collect::<Vec<_>>(),"legend":f.legend.iter().map(|l|json!([l.width,l.vertices.iter().map(|p|[p.x,p.y]).collect::<Vec<_>>()])).collect::<Vec<_>>() }));
        }
    }
    println!(
        "{}",
        json!({"families":families,"patterns":patterns,"guides":guides,"packages":packages,"radial":radial,"physical":physical,"sizing":sizing,"models":models,"batch":eda_engine::generic::batch::templates()})
    );
    Ok(())
}
