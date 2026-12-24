//! Long-form CSV keeps adaptive and unrelated X grids separate. A "real"
//! export contains the plotted ordinate only, never an invented phase.
use super::*;
const HEADER: [&str; 12] = [
    "series",
    "analysis",
    "pass",
    "parameters",
    "name",
    "x_unit",
    "unit",
    "physical",
    "projection",
    "x",
    "y",
    "phase_deg",
];
fn delimiter(sep: u8) -> Result<()> {
    ensure!(
        sep == b'\t' || (sep.is_ascii() && !sep.is_ascii_control() && sep != b'"'),
        "Choose a single ASCII delimiter"
    );
    Ok(())
}
pub fn export(series: &[Series], complex: bool, sep: u8) -> Result<Vec<u8>> {
    delimiter(sep)?;
    ensure!(!series.is_empty(), "No waves to export");
    let mut writer = csv::WriterBuilder::new()
        .delimiter(sep)
        .from_writer(Vec::new());
    writer.write_record(HEADER)?;
    let mut size = 0;
    for (i, s) in series.iter().enumerate() {
        s.check()?;
        let w = &s.wave;
        let phase = complex && !s.phase.is_empty();
        let mut row = [
            (i + 1).to_string(),
            s.analysis.map_or_else(|| "XY".into(), |a| format!("{a:?}")),
            s.pass.clone(),
            serde_json::to_string(&s.varied)?,
            w.name.clone(),
            w.x_unit.clone(),
            w.unit.clone(),
            w.physical.clone(),
            if phase { "magnitude_phase" } else { "real" }.into(),
            String::new(),
            String::new(),
            String::new(),
        ];
        for k in 0..w.x.len() {
            row[9] = w.x[k].to_string();
            row[10] = w.y[k].to_string();
            if phase {
                row[11] = s.phase[k].to_string()
            }
            size += row.iter().map(|v| v.len() + 3).sum::<usize>();
            ensure!(size <= MAX_BYTES as usize, "Reduce export size");
            writer.write_record(&row)?;
        }
    }
    Ok(writer.into_inner()?)
}
fn number(s: &str) -> Result<f64> {
    let n = s
        .trim()
        .parse::<f64>()
        .context("Expected numeric CSV values")?;
    ensure!(n.is_finite(), "Nonfinite CSV value");
    Ok(n)
}
// The CSV reader intentionally recovers from unterminated quotes. Data
// exchange must reject a truncated final field even when it parses as f64.
fn check_quotes(bytes: &[u8], sep: u8) -> Result<()> {
    let mut start = true;
    let mut quoted = false;
    let mut closed = false;
    for &b in bytes {
        if quoted {
            if b == b'"' {
                quoted = false;
                closed = true;
            }
        } else if b == sep || matches!(b, b'\r' | b'\n') {
            start = true;
            closed = false;
        } else if b == b'"' {
            ensure!(start || closed, "Unexpected quote in CSV field");
            start = false;
            quoted = true;
            closed = false;
        } else {
            ensure!(!closed, "Characters after quoted CSV field");
            start = false;
        }
    }
    ensure!(!quoted, "Unterminated quoted CSV field");
    Ok(())
}
pub fn import(bytes: &[u8], sep: u8) -> Result<Vec<Series>> {
    delimiter(sep)?;
    ensure!((bytes.len() as u64) <= MAX_BYTES, "CSV too large");
    check_quotes(bytes, sep)?;
    let mut reader = csv::ReaderBuilder::new().delimiter(sep).from_reader(bytes);
    let header = reader.headers()?.clone();
    let long = header.iter().eq(HEADER);
    ensure!(
        long || ((2..=257).contains(&header.len())
            && !header.iter().any(|v| v.trim().is_empty())
            && header.get(0) != Some("series")),
        "Expected XY columns with headers or Copperfold long-form CSV"
    );
    let mut result = vec![];
    if !long {
        let x_unit = trace_unit(&header[0]);
        for name in header.iter().skip(1) {
            let unit = trace_unit(name);
            result.push(Series {
                analysis: None,
                pass: "XY".into(),
                varied: BTreeMap::new(),
                phase: vec![],
                wave: Wave {
                    name: name.into(),
                    x: vec![],
                    y: vec![],
                    x_unit: x_unit.into(),
                    unit: unit.into(),
                    physical: unit.into(),
                },
            });
        }
    }
    let mut samples = 0;
    let mut last = csv::StringRecord::new();
    for row in reader.records() {
        let row = row?;
        if long {
            let id = row[0].parse::<usize>()?;
            if id == result.len() + 1 {
                ensure!(id <= 4096, "Too many series");
                let analysis = if &row[1] == "XY" {
                    None
                } else {
                    Some(
                        Analysis::ALL
                            .into_iter()
                            .find(|a| format!("{a:?}") == row[1])
                            .context("Unknown analysis")?,
                    )
                };
                result.push(Series {
                    analysis,
                    pass: row[2].into(),
                    varied: serde_json::from_str(&row[3])?,
                    phase: vec![],
                    wave: Wave {
                        name: row[4].into(),
                        x: vec![],
                        y: vec![],
                        x_unit: row[5].into(),
                        unit: row[6].into(),
                        physical: row[7].into(),
                    },
                });
                last = row.clone();
            }
            ensure!(
                id > 0 && id == result.len() && last.iter().take(9).eq(row.iter().take(9)),
                "Changing or missing series identity"
            );
            let s = result.last_mut().context("Missing series")?;
            s.wave.x.push(number(&row[9])?);
            s.wave.y.push(number(&row[10])?);
            match &row[8] {
                "magnitude_phase" => s.phase.push(number(&row[11])?),
                "real" if row[11].is_empty() => (),
                _ => bail!("Invalid projection or phase"),
            }
            samples += 1;
        } else {
            let x = number(&row[0])?;
            for (s, y) in result.iter_mut().zip(row.iter().skip(1)) {
                s.wave.x.push(x);
                s.wave.y.push(number(y)?);
            }
            samples += result.len();
        }
        ensure!(samples <= MAX_SAMPLES, "Too many CSV samples");
    }
    ensure!(samples > 0, "Missing CSV samples");
    for s in &result {
        s.check()?
    }
    Ok(result)
}
#[test]
fn unlike_grids_projections_and_bad_rows() {
    let mut data = import(b"time [s],out [V],other\n0,5,0\n0.030001,4,1\n", b',').unwrap();
    data[0].phase = vec![0., -89.];
    data[0].pass = "m3".into();
    data[1].wave.x[1] = 1.;
    for sep in *b",; \t|" {
        let bytes = export(&data, true, sep).unwrap();
        assert_eq!(
            digest(&data).unwrap(),
            digest(&import(&bytes, sep).unwrap()).unwrap()
        );
        let real = import(&export(&data, false, sep).unwrap(), sep).unwrap();
        assert!(real[0].phase.is_empty());
    }
    for s in ["a,b\n0,NaN", "a,b\n1,2\n3", "a,b\n1,2\n1,2", "a,b"] {
        assert!(import(s.as_bytes(), b',').is_err())
    }
}

#[test]
fn reject_truncation_and_never_infer_analysis() {
    for bad in ["x,y\n0,1\n2,\"5", "x,y\n0,1\n2,\"5\"6"] {
        assert!(import(bad.as_bytes(), b',').is_err());
    }
    let d = import(b"frequency [Hz],gain [V]\n1,2\n2,3", b',').unwrap();
    assert_eq!(d[0].analysis, None);
    assert!(
        String::from_utf8(export(&d, false, b',').unwrap())
            .unwrap()
            .contains(",XY,")
    );
}
