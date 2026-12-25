//! Copperfold's single-line lettering. Each digit pair is a pen position
//! (x, y), cap line 8, baseline 2, descenders 0. Spaces lift the pen.
use super::{LegendStroke, P, Primitive};
use eda_model::schematic::TextAnchor;

fn paths(ch: char) -> &'static str {
    match ch {
        'A' => "023862 1555",
        'B' => "02085867665505 5564635202",
        'C' => "6758180703125263",
        'D' => "020838576663524202",
        'E' => "68080262 0555",
        'F' => "020868 0555",
        'G' => "67581807031252636535",
        'H' => "0802 0565 6862",
        'I' => "0868 3832 0262",
        'J' => "08686352120304",
        'K' => "0802 0268 3562",
        'L' => "080262",
        'M' => "0208346862",
        'N' => "02086268",
        'O' => "185867635212030718",
        'P' => "02085867665505",
        'Q' => "185867635212030718 3461",
        'R' => "02085867665505 3562",
        'S' => "675818070615556463521203",
        'T' => "0868 3832",
        'U' => "080312526368",
        'V' => "083268",
        'W' => "0812355268",
        'X' => "0862 0268",
        'Y' => "083568 3532",
        'Z' => "08680262",
        'a' => "0516566562 640403125263",
        'b' => "0802 0516566563521203",
        'c' => "6556160503125263",
        'd' => "6862 6556160503125263",
        'e' => "04646556160503125263",
        'f' => "68382722 0656",
        'g' => "6661501001 6556160503125263",
        'h' => "0802 0516566562",
        'i' => "3837 3632",
        'j' => "5857 56514010",
        'k' => "0802 0266 2462",
        'l' => "18132252",
        'm' => "0602 0516263532 3546566562",
        'n' => "0602 0516566562",
        'o' => "165665635212030516",
        'p' => "0600 0516566563521203",
        'q' => "6660 6556160503125263",
        'r' => "0602 042666",
        's' => "65561605145463521203",
        't' => "28233262 0666",
        'u' => "0603125263 6662",
        'v' => "063266",
        'w' => "0612345266",
        'x' => "0662 0266",
        'y' => "0632 66321000",
        'z' => "06660262",
        'µ' => "0600 03125263 6662",
        '0' => "185867635212030718 1367",
        '1' => "063832 0262",
        '2' => "06185867650262",
        '3' => "086835556463521203",
        '4' => "5852 580464",
        '5' => "680805456463521203",
        '6' => "675818070312526364551504",
        '7' => "086822",
        '8' => "185867665515060718 1564635212030415",
        '9' => "031252636758180706155566",
        '%' => "0268 0828260608 4464624244",
        '+' => "0565 3832",
        '-' => "0565",
        '*' => "3832 0763 0367",
        '/' => "0268",
        '\\' => "0862",
        '.' => "3332",
        ',' => "333220",
        ':' => "3635 3332",
        ';' => "3635 333220",
        '"' => "1816 5856",
        '\'' => "3836",
        '`' => "1836",
        '^' => "063866",
        '_' => "0161",
        '~' => "05165566",
        '=' => "0666 0464",
        '<' => "680562",
        '>' => "086502",
        '|' => "3831",
        '!' => "3834 3332",
        '#' => "2822 4842 0666 0464",
        '$' => "675818070615556463521203 3931",
        '@' => "521203071858676354555424232353",
        '&' => "625218071828370403125264",
        '(' => "482716142342",
        ')' => "184756544322",
        '[' => "58080252",
        ']' => "18585212",
        '{' => "58181605141252",
        '}' => "18585665545212",
        ' ' => "",
        _ => "06185867663534 3332",
    }
}
fn advance(ch: char) -> f64 {
    match ch {
        'l' => 0.56,
        'I' | 'i' | 'j' | '.' | ',' | ':' | ';' | '!' | '|' | '\'' => 0.41,
        'r' | 'f' | 't' | '(' | ')' | '[' | ']' => 0.6,
        'M' | 'W' | 'w' | 'm' | '%' | '@' => 1.1,
        'A'..='Z' => 0.89,
        ' ' => 0.66,
        _ => 0.82,
    }
}
fn span(row: &str) -> f64 {
    (row.chars().map(advance).sum::<f64>() - 0.27).max(0.1)
}
pub fn size(p: &Primitive) -> (f64, f64) {
    let Some(c) = p.caption.as_deref() else {
        return (0., 0.);
    };
    let lines = p.lettering().split('\n');
    let units = lines.clone().map(span).fold(0.0, f64::max);
    let w = if p.text_width > 0 {
        (p.text_width - p.width) as f64
    } else {
        units * if c.advance == 0 { p.height } else { c.advance } as f64
    };
    (
        w,
        p.height as f64 * (1. + 1.61 * (lines.count() - 1) as f64),
    )
}
pub fn rotation(p: &Primitive) -> f64 {
    let angle = p.text_angle();
    if p.caption.as_ref().is_some_and(|c| c.upright) && angle > 90. && angle <= 270. {
        (angle + 180.) % 360.
    } else {
        angle
    }
}
pub(super) fn marks(p: &Primitive) -> Vec<LegendStroke> {
    let mut out = vec![];
    let Some(origin) = p.points.first() else {
        return out;
    };
    if p.hidden_text() {
        return out;
    }
    let c = p.caption.as_deref().unwrap();
    let (width, height) = size(p);
    let angle = rotation(p);
    let (sin, cos) = match angle {
        0. => (0., 1.),
        90. => (1., 0.),
        180. => (0., -1.),
        270. => (-1., 0.),
        _ => angle.to_radians().sin_cos(),
    };
    let h = p.height as f64;
    let scale = width / p.lettering().split('\n').map(span).fold(0., f64::max);
    let y0 = match c.vertical {
        TextAnchor::Start => -h,
        TextAnchor::Center => height / 2. - h + 0.045 * h,
        TextAnchor::End => height - h,
    };
    for (i, row) in p.lettering().split('\n').enumerate() {
        let mut x0 = match c.horizontal {
            TextAnchor::Start => 0.,
            TextAnchor::Center => -span(row) / 2.,
            TextAnchor::End => -span(row),
        };
        for ch in row.chars() {
            let step = advance(ch);
            let point = |v: &[u8; 2]| {
                let x = (x0 + f64::from(v[0] - b'0') * (step - 0.27) / 6.) * scale;
                let y = y0 + h * ((f64::from(v[1] - b'0') - 2.) / 6. - 1.61 * i as f64);
                let x = if p.mirror_x { -x } else { x };
                let y = if p.mirror_y { -y } else { y };
                let (x, y) = (x * cos - y * sin, x * sin + y * cos);
                P {
                    x: origin.x as f64 + x,
                    y: origin.y as f64 + y,
                }
            };
            for path in paths(ch).split_whitespace() {
                let mut vertices = path.as_bytes().as_chunks::<2>().0.iter().map(point);
                if let Some(mut from) = vertices.next() {
                    for to in vertices {
                        out.push(LegendStroke {
                            owner: p.id,
                            text: true,
                            width: eda_model::dimension::physical_ticks(p.width, p.width_nm),
                            from,
                            to,
                        });
                        from = to;
                    }
                }
            }
            x0 += step;
        }
    }
    out
}
