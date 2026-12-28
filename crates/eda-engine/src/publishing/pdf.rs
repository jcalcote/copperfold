use super::*;
use pdf_writer::{
    Content, Finish, Name, Pdf, Rect, Ref, TextStr,
    types::{ActionType, AnnotationType},
};
use std::collections::HashMap;
use svg2pdf::usvg;
pub(super) fn tree(page: &Page) -> Result<usvg::Tree> {
    let mut options = usvg::Options::default();
    options
        .fontdb_mut()
        .load_font_data(epaint_default_fonts::UBUNTU_LIGHT.to_vec());
    if page.svg.contains("font-family=\"Hack\"") {
        options
            .fontdb_mut()
            .load_font_data(epaint_default_fonts::HACK_REGULAR.to_vec());
    }
    options.fontdb_mut().set_sans_serif_family("Ubuntu");
    options.font_family = "Ubuntu".into();
    Ok(usvg::Tree::from_str(&page.svg, &options)?)
}
// Inspect vector marks instead of sampling a small preview. Fine traces and
// holes must count even if they fall between pixels at the preview scale.
fn has_ink(group: &usvg::Group) -> bool {
    use usvg::{Node, Paint};
    let ink = |paint: &Paint| !matches!(paint,Paint::Color(color) if *color==usvg::Color::white());
    group.children().iter().any(|node| match node {
        Node::Group(g) => has_ink(g),
        Node::Text(t) => has_ink(t.flattened()),
        Node::Image(i) => i.is_visible(),
        Node::Path(p) => {
            p.is_visible()
                && (p.fill().is_some_and(|f| ink(f.paint()))
                    || p.stroke().is_some_and(|s| ink(s.paint())))
        }
    })
}
pub(super) fn output_tree(page: &Page) -> Result<usvg::Tree> {
    // Validate the original text before shaping can substitute missing glyphs.
    let xml = usvg::roxmltree::Document::parse(&page.svg)?;
    let ubuntu = ttf_parser::Face::parse(epaint_default_fonts::UBUNTU_LIGHT, 0)
        .map_err(|_| anyhow::anyhow!("Missing Ubuntu font"))?;
    let hack = ttf_parser::Face::parse(epaint_default_fonts::HACK_REGULAR, 0)
        .map_err(|_| anyhow::anyhow!("Missing Hack font"))?;
    for text in xml.descendants().filter(|n| n.has_tag_name("text")) {
        let family = text.attribute("font-family").unwrap_or("Ubuntu");
        let font = if family == "Hack" { &hack } else { &ubuntu };
        for c in text
            .text()
            .unwrap_or_default()
            .chars()
            .filter(|c| !c.is_whitespace())
        {
            ensure!(
                font.glyph_index(c).is_some(),
                "{} — {family} cannot print {c:?} (U+{:04X}). Replace this character before publishing",
                page.title,
                c as u32
            );
        }
    }
    let result = tree(page)?;
    ensure!(
        has_ink(result.root()),
        "{} is blank. Choose layers with artwork, enable holes or add visible content",
        page.title
    );
    Ok(result)
}
pub fn preview(page: &Page, max: u32) -> Result<(u32, u32, Vec<u8>)> {
    let t = tree(page)?;
    let [w, h] = page.size;
    let ratio = max.clamp(100, 5000) as f64 / w.max(h);
    let x = (w * ratio).round().max(1.) as u32;
    let y = (h * ratio).round().max(1.) as u32;
    let mut pixels = resvg::tiny_skia::Pixmap::new(x, y).context("Page too large")?;
    resvg::render(
        &t,
        resvg::tiny_skia::Transform::from_scale(ratio as f32, ratio as f32),
        &mut pixels.as_mut(),
    );
    Ok((x, y, pixels.take()))
}
pub fn pdf(pages: &[Page]) -> Result<Vec<u8>> {
    ensure!(!pages.is_empty(), "Select at least one page");
    let mut out = Pdf::new();
    let mut next = Ref::new(1);
    let (catalog, root, outline) = (next.bump(), next.bump(), next.bump());
    let ids: Vec<_> = pages.iter().map(|_| next.bump()).collect();
    let marks: Vec<_> = pages.iter().map(|_| next.bump()).collect();
    out.catalog(catalog).pages(root).outlines(outline);
    out.pages(root)
        .kids(ids.iter().copied())
        .count(ids.len() as i32);
    out.outline(outline)
        .first(marks[0])
        .last(marks[marks.len() - 1])
        .count(ids.len() as i32);
    let pt = |mm: f64| (mm * 72. / 25.4) as f32;
    for (i, p) in pages.iter().enumerate() {
        ensure!(
            p.warnings.is_empty(),
            "{} — {}",
            p.title,
            p.warnings.join(", ")
        );
        let (chunk, svg) = svg2pdf::to_chunk(&output_tree(p)?, Default::default())
            .map_err(|e| anyhow::anyhow!("{e:?}"))?;
        let mut map = HashMap::new();
        let chunk = chunk.renumber(|old| *map.entry(old).or_insert_with(|| next.bump()));
        let [w, h] = p.size.map(pt);
        let mut mark = out.outline_item(marks[i]);
        mark.parent(outline).title(TextStr(&p.title));
        if i > 0 {
            mark.prev(marks[i - 1]);
        }
        if let Some(n) = marks.get(i + 1) {
            mark.next(*n);
        }
        mark.dest().page(ids[i]).fit();
        mark.finish();
        let mut links = vec![];
        for (target, [x, y, dx, dy]) in &p.links {
            if let Some(j) = pages
                .iter()
                .position(|t| t.id == Some(*target) || t.destinations.contains_key(target))
            {
                let id = next.bump();
                links.push(id);
                let mut a = out.annotation(id);
                a.subtype(AnnotationType::Link)
                    .rect(Rect::new(pt(*x), h - pt(y + dy), pt(x + dx), h - pt(*y)))
                    .border(0., 0., 0., None);
                let mut action = a.action();
                action.action_type(ActionType::GoTo);
                let dest = action.destination().page(ids[j]);
                if let Some([x, y]) = pages[j].destinations.get(target) {
                    // Leave a little context above and to the left at the reader's existing zoom.
                    dest.xyz(
                        pt((x - 12.).max(0.)),
                        pt(pages[j].size[1] - (y - 12.).max(0.)),
                        None,
                    );
                } else {
                    dest.fit();
                }
            }
        }
        let stream = next.bump();
        let mut page = out.page(ids[i]);
        page.media_box(Rect::new(0., 0., w, h))
            .parent(root)
            .contents(stream);
        if !links.is_empty() {
            page.annotations(links);
        }
        page.resources()
            .x_objects()
            .pair(Name(b"Drawing"), map[&svg]);
        page.finish();
        let mut content = Content::new();
        content
            .transform([w, 0., 0., h, 0., 0.])
            .x_object(Name(b"Drawing"));
        out.stream(stream, &content.finish());
        out.extend(&chunk);
    }
    Ok(out.finish())
}

// Shape all checked objects in one batch, using exactly the same SVG and
// font as preview and print. This also accounts for rotated dimensions.
#[derive(Default)]
pub(super) struct Frames {
    content: String,
    limits: Vec<(XY, XY, String)>,
    captions: HashMap<Id, usize>,
    annotations: HashMap<usize, Id>,
}
impl Frames {
    pub fn add(&mut self, svg: &str, at: XY, size: XY, what: String) {
        if svg.is_empty() {
            return;
        }
        let id = self.limits.len();
        let _ = write!(self.content, r#"<g id="check{id}">{svg}</g>"#);
        self.limits.push((at, size, what));
    }
    pub fn caption(&mut self, page: &Page, start: usize) {
        let i = page.captions.len() - 1;
        let c = &page.captions[i];
        self.captions.insert(c.image, i);
        self.annotations.insert(self.limits.len(), c.image);
        self.add(
            &page.svg[start..],
            [0., 0.],
            page.size,
            format!("Caption {}", c.name),
        );
    }
    pub fn annotation(&mut self, o: &Object, svg: &str, size: XY) {
        self.annotations.insert(self.limits.len(), o.id);
        self.add(svg, [0., 0.], size, format!("{:?} at {:?}", o.kind, o.at));
    }
    pub fn check(
        self,
        page: &mut Page,
        mut labels: Option<&mut std::collections::BTreeMap<Id, resvg::tiny_skia::Pixmap>>,
    ) -> Result<()> {
        if self.limits.is_empty() {
            return Ok(());
        }
        let mut probe = Page::new(String::new(), page.size, Color::Color);
        probe.svg.push_str(&self.content);
        let svg = tree(&probe.finish())?;
        for node in svg.root().children() {
            let Some(i) = node
                .id()
                .strip_prefix("check")
                .and_then(|s| s.parse::<usize>().ok())
            else {
                continue;
            };
            let ([x, y], [w, h], what) = &self.limits[i];
            let b = node.abs_bounding_box();
            if let Some(&id) = self.annotations.get(&i) {
                // The last child is the label (including its rotation), or the
                // label group for balloons and center marks.
                let child = match node {
                    usvg::Node::Group(g) => g.children().last().unwrap_or(node),
                    _ => node,
                };
                let label = child.abs_bounding_box();
                let bounds = [
                    [label.left() as f64, label.top() as f64],
                    [label.right() as f64, label.bottom() as f64],
                ];
                let movable = if let Some(&index) = self.captions.get(&id) {
                    page.captions[index].bounds = bounds;
                    true
                } else if let Some(title) = page.titles.get_mut(&id) {
                    title.bounds = bounds;
                    // Manual titles use a start anchor. Convert centered and
                    // right-aligned titles to a left baseline on pickup.
                    title.origin[0] -= title.align * label.width() as f64;
                    true
                } else {
                    let annotation = page.annotations.entry(id).or_default();
                    annotation.bounds = bounds;
                    annotation.measurement
                };
                if movable && let Some(images) = labels.as_deref_mut() {
                    // Rasterize just the shaped label once, including any rotation.
                    // Bound the longest side even for out-of-frame user suffixes.
                    use resvg::tiny_skia::{Pixmap, Transform};
                    let scale = 16_f32.min(2048. / label.width().max(label.height()));
                    let mut image = Pixmap::new(
                        (label.width() * scale).ceil() as u32,
                        (label.height() * scale).ceil() as u32,
                    )
                    .context("Invalid dimension label")?;
                    resvg::render_node(
                        child,
                        Transform::from_scale(scale, scale),
                        &mut image.as_mut(),
                    )
                    .context("Empty dimension label")?;
                    images.insert(id, image);
                }
            }
            if b.left() < *x as f32 - 0.01
                || b.top() < *y as f32 - 0.01
                || b.right() > (x + w) as f32 + 0.01
                || b.bottom() > (y + h) as f32 + 0.01
            {
                page.warnings.push(format!(
                    "{what} exceeds its frame. Move, resize or split it before publishing."
                ));
            }
        }
        Ok(())
    }
}
