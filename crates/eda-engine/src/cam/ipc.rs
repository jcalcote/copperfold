//! Strict fixed columns for the Copperfold CUST 0 electrical test profile.
use super::*;
use std::collections::BTreeSet;
#[derive(Clone, Debug, Serialize)]
pub struct Reference {
    pub path: PathBuf,
    pub tick_pm: i64,
    pub terminals: Vec<Terminal>,
    pub(super) bytes: usize,
}
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct Terminal {
    pub net: Option<String>,
    pub reference: String,
    pub pin: String,
    pub face: u8,
    pub center: Point,
    pub width: i64,
    pub height: i64,
    pub rotation: i64,
    pub hole: i64,
    pub mask: u8,
}
const TICK: i64 = INCH / 10000;
impl Reference {
    pub(super) fn read(path: &Path, text: &str) -> Result<Self> {
        let mut lines = text.lines();
        ensure!(
            lines.next() == Some("C  Copperfold bare board electrical test")
                && lines.next() == Some("P  JOB Copperfold")
                && lines.next() == Some("P  UNITS CUST 0"),
            "expected Copperfold IPC header and CUST 0 units"
        );
        let mut terminals = vec![];
        let mut pins = BTreeMap::new();
        let mut aliases = BTreeMap::<String, &str>::new();
        let mut names = BTreeSet::new();
        for (n, line) in lines.by_ref().enumerate() {
            if line == "999" {
                ensure!(lines.next().is_none(), "unexpected data after 999");
                ensure!(
                    aliases.keys().all(|a| !names.contains(a.as_str())),
                    "ambiguous alias chain"
                );
                return Ok(Self {
                    path: path.into(),
                    tick_pm: TICK,
                    terminals,
                    bytes: text.len(),
                });
            }
            ensure!(
                n < 2048 && line.bytes().all(|b| (32..127).contains(&b)),
                "record limit or invalid ASCII at line {}",
                n + 4
            );
            if let Some(rest) = line.strip_prefix("P  NNAME") {
                let (id, name) = rest.split_once(' ').context("missing alias value")?;
                ensure!(
                    terminals.is_empty()
                        && (1..=9).contains(&id.len())
                        && !id.starts_with('0')
                        && id.bytes().all(|b| b.is_ascii_digit())
                        && (1..=65).contains(&name.len())
                        && name.trim() == name
                        && !name.contains("  ")
                        && names.insert(name)
                        && aliases.insert(format!("NNAME{id}"), name).is_none(),
                    "invalid or duplicate net alias at line {}",
                    n + 4
                );
                continue;
            }
            let terminal = Terminal::parse(line, &aliases, &names)
                .with_context(|| format!("IPC line {}", n + 4))?;
            if terminal.reference != "VIA" {
                let key = (terminal.reference.clone(), terminal.pin.clone());
                ensure!(
                    pins.insert(key, terminal.net.clone())
                        .is_none_or(|net| net == terminal.net),
                    "IPC line {} · conflicting nets on {}.{}",
                    n + 4,
                    terminal.reference,
                    terminal.pin
                );
            }
            terminals.push(terminal);
        }
        anyhow::bail!("missing IPC 999 terminator")
    }
}
impl Terminal {
    fn parse(l: &str, aliases: &BTreeMap<String, &str>, names: &BTreeSet<&str>) -> Result<Self> {
        ensure!(
            l.len() == 74
                && matches!(&l[..3], "317" | "327")
                && &l[17..20] == "   "
                && &l[31..32] == " "
                && &l[38..39] == "A"
                && &l[41..42] == "X"
                && &l[49..50] == "Y"
                && &l[57..58] == "X"
                && &l[62..63] == "Y"
                && &l[67..68] == "R"
                && &l[71..73] == " S",
            "unsupported or malformed record"
        );
        let number = |s: &str| -> Result<i64> {
            ensure!(s.bytes().all(|b| b.is_ascii_digit()), "invalid digit");
            Ok(s.parse()?)
        };
        let signed = |s: &str| -> Result<i64> {
            ensure!(s.starts_with(['+', '-']), "missing sign");
            Ok(number(&s[1..])? * if s.starts_with('-') { -TICK } else { TICK })
        };
        let raw = l[3..17].trim_end();
        ensure!(!raw.is_empty() && !raw.contains(' '), "bad net field");
        let net = if raw == "N/C" {
            None
        } else if raw.starts_with("NNAME") {
            Some(aliases.get(raw).context("undefined alias")?.to_string())
        } else {
            ensure!(!names.contains(raw), "ambiguous literal net");
            Some(raw.to_owned())
        };
        let reference = l[20..26].trim_end();
        let pin = l[27..31].trim_end();
        let via = reference == "VIA";
        ensure!(
            !reference.is_empty()
                && !reference.starts_with(' ')
                && !pin.starts_with(' ')
                && if via {
                    pin.is_empty() && &l[26..27] == " "
                } else {
                    !pin.is_empty() && &l[26..27] == "-"
                },
            "invalid terminal identity"
        );
        let face = number(&l[39..41])? as u8;
        let mask = number(&l[73..])? as u8;
        let hole = if l.starts_with("317") {
            ensure!(
                face == 0 && &l[32..33] == "D" && &l[37..38] == "P",
                "unsupported span or hole"
            );
            let d = number(&l[33..37])? * TICK;
            ensure!(d > 0, "missing hole");
            d
        } else {
            ensure!(
                !via && matches!(face, 1 | 2) && &l[32..38] == "      " && mask & (3 - face) != 0,
                "incompatible SMD access or mask"
            );
            0
        };
        let width = number(&l[58..62])? * TICK;
        let height = number(&l[63..67])? * TICK;
        let rotation = number(&l[68..71])?;
        ensure!(
            mask <= 3
                && width > 0
                && matches!(rotation, 0 | 90 | 180 | 270)
                && (!via || height == 0 && rotation == 0),
            "invalid geometry or mask"
        );
        Ok(Self {
            net,
            reference: reference.into(),
            pin: pin.into(),
            face,
            center: Point(signed(&l[42..49])?, signed(&l[50..57])?),
            width,
            height,
            rotation,
            hole,
            mask,
        })
    }
}
