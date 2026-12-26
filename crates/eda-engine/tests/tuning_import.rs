//! Supply disposable copies of public KiCad demos with COPPERFOLD_TUNING_DEMOS.
use eda_engine::kicad_project::convert_project;
#[test]
fn public_tuning_copper() {
    let Some(root) = std::env::var_os("COPPERFOLD_TUNING_DEMOS") else {
        return;
    };
    for (name, groups, paths, count) in [("CM5_MINIMA_3", 15, 20, 613), ("CM5IO", 4, 4, 30)] {
        let (s, _) =
            convert_project(&std::path::Path::new(&root).join(format!("{name}.kicad_pcb")))
                .unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("stock.cfproj");
        eda_format::project_io::save_all(&file, &s).unwrap();
        let reopened = eda_format::project_io::load_project(&file).unwrap();
        assert_eq!(reopened.pcb, s.pcb);
        let p = &reopened.pcb.board.patterns;
        assert_eq!(p.len(), groups);
        assert_eq!(p.iter().flat_map(|g| &g.lanes).count(), paths);
        assert_eq!(
            p.iter()
                .flat_map(|g| &g.lanes)
                .map(|l| l.original.len())
                .sum::<usize>(),
            count
        );
        // Independent control computed from each original chord and midpoint angle.
        let (expected, tiny): (&[u64], usize) = if name == "CM5IO" {
            (&[721398, 2230842, 6578586, 6860318], 0)
        } else {
            (
                &[
                    1899231, 2060588, 2117439, 2157880, 2189972, 2540643, 2656672, 2722099,
                    2940431, 4620868, 7942890, 7942895, 10593995, 10594004, 14701116, 14701126,
                    16465796, 16465802, 17660065, 17974872,
                ],
                23,
            )
        };
        let lanes = p.iter().flat_map(|g| &g.lanes);
        let mut lengths: Vec<_> = lanes
            .clone()
            .map(|l| (l.length_mm() * 1e6).round() as u64)
            .collect();
        lengths.sort_unstable();
        assert_eq!(lengths, expected);
        assert_eq!(
            lanes
                .flat_map(|l| &l.original)
                .filter(|m| m.length_nm() < 2.54)
                .count(),
            tiny
        );
        let mut failed = 0;
        for g in p {
            assert!(g.editable(), "{g:?}");
            use eda_engine::signals::{Action, preview};
            let mut profile = g.profile.clone();
            profile.height_um += 10;
            let edit = preview(
                &reopened,
                &Action::RevisePattern {
                    id: g.id,
                    profile,
                    layer: None,
                },
            );
            match edit {
                Ok(next) => {
                    use eda_format::model_codec::{decode_pcb, encode_pcb};
                    assert!(next.pcb.valid_patterns());
                    let saved = encode_pcb(&next.pcb).unwrap();
                    assert_eq!(decode_pcb(&saved).unwrap(), next.pcb);
                    let updated = next.pcb.pattern(g.id).unwrap();
                    assert_eq!(updated.source, g.source);
                    assert_eq!(updated.lanes.len(), g.lanes.len());
                    for (a, b) in g.lanes.iter().zip(&updated.lanes) {
                        assert_eq!(a.original, b.original);
                        assert_eq!(a.net_id, b.net_id);
                        assert_eq!(a.baseline, b.baseline);
                        assert_ne!(a.members, b.members);
                    }
                    if let Err(e) = preview(&next, &Action::RemovePattern { id: g.id }) {
                        failed += 1;
                        eprintln!("DELETE {} {e}", g.id);
                    }
                }
                Err(e) => {
                    failed += 1;
                    eprintln!("EDIT {} {e}", g.id);
                }
            }
            for l in &g.lanes {
                eprintln!(
                    "{} {} {} {:.6}",
                    g.id,
                    l.original.len(),
                    l.members.len(),
                    l.length_mm()
                );
            }
        }
        assert_eq!(failed, 0);
    }
}
