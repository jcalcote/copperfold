use eda_engine::cam::*;
use std::{fs, path::Path};

const DRILL: &str = "M48
METRIC,TZ
;FILE_FORMAT=4:3
FMAT,2
G90
T01C0.2
%
T01
X1000Y2000
X1000Y2000
X600Y2000G85X1400Y2000
M30
";
const FILM: &str = "%FSLAX43Y43*%
%MOMM*%
%LPD*%
%ADD10O,1.0X0.5*%
G01*
D10*
X1000Y2000D03*
M02*
";
fn read(path: &Path) -> Snapshot {
    Snapshot::load(
        &plan(path).unwrap(),
        Input::Folder {
            gerber: true,
            drill: true,
        },
        None,
    )
    .unwrap()
}
#[test]
fn registration_preserves_duplicates_and_checks_disks() {
    let d = tempfile::tempdir().unwrap();
    for name in ["top_copper.gbr", "bottom_copper.gbr"] {
        fs::write(d.path().join(name), FILM).unwrap()
    }
    let path = d.path().join("plated.drl");
    fs::write(&path, DRILL).unwrap();
    let s = read(d.path());
    assert!(s.issues(&s.assignments()).is_empty());
    let l = &s.layers[1];
    assert_eq!(l.candidates(Point(MM, 2 * MM)), [2, 1, 0]);
    fs::write(
        &path,
        DRILL
            .replace("X1000", "X1001")
            .replace("X600", "X599")
            .replace("X1400", "X1401"),
    )
    .unwrap();
    let s = read(d.path());
    let issues = s.issues(&s.assignments());
    assert_eq!(issues.len(), 6);
    assert_eq!(
        issues
            .iter()
            .filter(|x| x.reason.contains("center"))
            .count(),
        4
    );
    assert_eq!(
        issues
            .iter()
            .filter(|x| x.feature == Some(2) && x.reason.contains("outside"))
            .count(),
        2
    );
    fs::rename(path, d.path().join("nonplated.drl")).unwrap();
    let s = read(d.path());
    assert!(s.issues(&s.assignments()).is_empty());
}
#[test]
fn x2_order_and_classic_confirmation_are_separate_from_logical_indices() {
    let d = tempfile::tempdir().unwrap();
    for (name, attr) in [
        ("top", "L1,Top"),
        ("inner_2", "L2,Inr"),
        ("inner_1", "L3,Inr"),
        ("bottom", "L4,Bot"),
    ] {
        fs::write(
            d.path().join(format!("{name}_copper.gbr")),
            FILM.replace("%LPD", &format!("%TF.FileFunction,Copper,{attr}*%\n%LPD")),
        )
        .unwrap()
    }
    fs::write(d.path().join("micro-L1-L2.drl"), DRILL).unwrap();
    let s = read(d.path());
    let mut a = s.assignments();
    assert_eq!(a[1].order, 3);
    assert_eq!(a[2].order, 2);
    assert!(s.issues(&a).is_empty());
    a.swap(1, 2);
    assert_eq!(s.issues(&a).len(), 2);
    a.swap(1, 2);
    a[3].last = 3;
    assert!(s.issues(&a).iter().any(|i| i.reason.contains("span")));
    for l in s.layers.iter().filter(|l| !l.drill) {
        fs::write(&l.path, FILM).unwrap()
    }
    let classic = read(d.path());
    let mut a = classic.assignments();
    assert!(!classic.issues(&a).is_empty());
    a[1].order = 3;
    a[2].order = 2;
    assert!(classic.issues(&a).is_empty());
}
#[test]
fn clear_erases_only_prior_features_and_refill_is_queryable() {
    let d = tempfile::tempdir().unwrap();
    fs::write(
        d.path().join("top_copper.gbr"),
        FILM.replace("G01", "%ADD11C,0.1*%\nG01").replace(
            "M02*",
            "%LPC*%
G36*
X800Y1800D02*
X1200Y1800D01*
X1200Y2200D01*
X800Y2200D01*
X800Y1800D01*
G37*
%LPD*%
D11*
X1000Y2000D03*
M02*",
        ),
    )
    .unwrap();
    fs::write(d.path().join("bottom_copper.gbr"), FILM).unwrap();
    let s = read(d.path());
    let top = &s.layers[1];
    assert_eq!(top.candidates(Point(MM, 2 * MM)), [2]);
    assert!(top.candidates(Point(MM + MM / 10, 2 * MM)).is_empty());
    assert_eq!(s.layers[0].candidates(Point(MM + MM / 10, 2 * MM)), [0]);
    assert_eq!(top.candidates(Point(MM + MM / 3, 2 * MM)), [0]);
}
#[test]
fn bad_records_append_and_refresh_cannot_replace_snapshot() {
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("plated.drl");
    fs::write(&path, DRILL).unwrap();
    fs::write(d.path().join("output_manifest.json"), "{}").unwrap();
    let s = read(d.path());
    assert_eq!(s.skipped.len(), 1);
    assert!(Snapshot::load(std::slice::from_ref(&path), Input::Drill, Some(&s)).is_err());
    for invalid in [
        DRILL.replace("M30", ""),
        DRILL.replace("T01C", "T02C"),
        DRILL.replace("G90", "G91"),
        DRILL.replace(";FILE_FORMAT=4:3\n", ""),
        DRILL.replace("0.2", "NaN"),
        DRILL.replace("X600", "X12345678"),
    ] {
        fs::write(&path, invalid).unwrap();
        assert!(Snapshot::load(std::slice::from_ref(&path), Input::Refresh, None).is_err())
    }
    assert_eq!(s.layers[0].features.len(), 3);
    let path = d.path().join("top_copper.gbr");
    for invalid in [
        FILM.replace("M02*", ""),
        FILM.replace("G01", "G02"),
        FILM.replace("D03", "D02"),
        FILM.replace("O,", "Unknown,"),
        FILM.replace("%LPD", "%MOIN*%\n%LPD"),
    ] {
        fs::write(&path, invalid).unwrap();
        assert!(Snapshot::load(std::slice::from_ref(&path), Input::Gerber, None).is_err())
    }
}
#[cfg(unix)]
#[test]
fn links_are_not_loaded() {
    let d = tempfile::tempdir().unwrap();
    let source = tempfile::NamedTempFile::new().unwrap();
    fs::write(source.path(), FILM).unwrap();
    std::os::unix::fs::symlink(source.path(), d.path().join("top_copper.gbr")).unwrap();
    assert!(
        Snapshot::load(
            &plan(d.path()).unwrap(),
            Input::Folder {
                gerber: true,
                drill: true
            },
            None
        )
        .is_err()
    )
}

#[test]
fn x2_and_drill_grids_compare_in_physical_units() {
    let d = tempfile::tempdir().unwrap();
    let plot = FILM
        .replace("43", "46")
        .replace("X1000Y2000", "X1000500Y2000000");
    for name in ["top_copper.gbr", "bottom_copper.gbr"] {
        fs::write(d.path().join(name), &plot).unwrap()
    }
    let path = d.path().join("plated.drl");
    fs::write(&path, DRILL.replace("X600Y2000G85X1400Y2000\n", "")).unwrap();
    let s = read(d.path());
    assert!(s.issues(&s.assignments()).is_empty());
    fs::write(
        d.path().join("top_copper.gbr"),
        plot.replace("1000500", "1000501"),
    )
    .unwrap();
    let s = read(d.path());
    assert_eq!(s.issues(&s.assignments()).len(), 2);
}

#[test]
fn signed_trailing_suppression_and_explicit_zero_retention() {
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("plated.drl");
    let drill = "M48\n;FILE_FORMAT=2:3\nINCH,LZ\nFMAT,2\nG90\nT01C0.01\n%\nT01\nX-001Y002\nM30\n";
    fs::write(&path, drill).unwrap();
    let s = read(d.path());
    assert_eq!(
        s.layers[0].features[0].kind.center(),
        Point(-INCH / 10, INCH / 5)
    );
    fs::write(&path, drill.replace(",LZ", "")).unwrap();
    assert!(Snapshot::load(&[path], Input::Drill, None).is_err());
}
#[test]
fn appending_excluded_paths_updates_report() {
    let d = tempfile::tempdir().unwrap();
    let film = d.path().join("top_copper.gbr");
    fs::write(&film, FILM).unwrap();
    fs::write(d.path().join("plated.drl"), DRILL).unwrap();
    let mut s = Snapshot::load(
        &plan(d.path()).unwrap(),
        Input::Folder {
            gerber: false,
            drill: true,
        },
        None,
    )
    .unwrap();
    assert_eq!(s.skipped, std::slice::from_ref(&film));
    let next = Snapshot::load(&[film], Input::Gerber, Some(&s)).unwrap();
    s.append(next);
    assert!(s.skipped.is_empty());
    assert_eq!(s.layers.len(), 2);
}
#[test]
fn crossing_folded_and_touching_regions_fail_even_with_nonzero_area() {
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("test.gbr");
    for contour in [
        "X5000Y5000D01*\nX0Y5000D01*\nX3000Y0D01*",
        "X5000Y0D01*\nX3000Y0D01*\nX3000Y5000D01*",
        "X5000Y0D01*\nX5000Y5000D01*\nX3000Y0D01*\nX0Y5000D01*",
    ] {
        fs::write(
            &path,
            FILM.replace(
                "M02*",
                &format!("G36*\nX0Y0D02*\n{contour}\nX0Y0D01*\nG37*\nM02*"),
            ),
        )
        .unwrap();
        let error = Snapshot::load(std::slice::from_ref(&path), Input::Gerber, None).unwrap_err();
        assert!(format!("{error:#}").contains("region"));
    }
}
#[cfg(unix)]
#[test]
fn invalid_utf8_in_skipped_paths_returns_an_error() {
    use std::os::unix::ffi::OsStrExt;
    let d = tempfile::tempdir().unwrap();
    fs::write(d.path().join("top_copper.gbr"), FILM).unwrap();
    // APFS can reject the name before the loader sees it.
    let mut paths = plan(d.path()).unwrap();
    paths.push(d.path().join(std::ffi::OsStr::from_bytes(&[255])));
    let err = Snapshot::load(
        &paths,
        Input::Folder {
            gerber: true,
            drill: true,
        },
        None,
    )
    .unwrap_err();
    assert!(err.to_string().contains("non-UTF-8"));
}
#[test]
fn logical_conflicts_and_duplicate_spans_do_not_override_x2_order() {
    let d = tempfile::tempdir().unwrap();
    for (filename, title, attr) in [
        ("top", "top", "L1,Top"),
        ("inner_1", "inner_2", "L2,Inr"),
        ("inner_2", "inner_1", "L3,Inr"),
        ("bottom", "bottom", "L4,Bot"),
    ] {
        fs::write(
            d.path().join(format!("{filename}_copper.gbr")),
            format!(
                "G04 {title}_copper*\n{}",
                FILM.replace("%LPD", &format!("%TF.FileFunction,Copper,{attr}*%\n%LPD"))
            ),
        )
        .unwrap()
    }
    for name in ["micro-L1-L2.drl", "micro-L01-L02.drl"] {
        fs::write(d.path().join(name), DRILL).unwrap()
    }
    let s = read(d.path());
    let a = s.assignments();
    assert_eq!(a[1].order, 2);
    assert_eq!(a[2].order, 3);
    let issues = s.issues(&a);
    assert_eq!(
        issues
            .iter()
            .filter(|i| i.reason.contains("logical layer"))
            .count(),
        2
    );
    assert_eq!(
        issues
            .iter()
            .filter(|i| i.reason.contains("Duplicate NC"))
            .count(),
        1
    );
}
