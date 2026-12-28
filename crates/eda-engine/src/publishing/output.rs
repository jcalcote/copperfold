use super::*;
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct DrawingOutput {
    pub paper: Option<XY>,
    pub margin: f64,
    pub scale: Option<f64>,
    pub separate: bool,
    pub name: String,
    pub selected: Vec<Id>,
}
impl DrawingOutput {
    pub fn is_default(&self) -> bool {
        self == &Self::default()
    }
    pub(crate) fn layout(&self) -> Print {
        Print {
            paper: self.paper,
            margin: self.margin,
            scale: self.scale,
            ..Default::default()
        }
    }
    pub fn includes(&self, id: Id) -> bool {
        self.selected.is_empty() || self.selected.contains(&id)
    }
    pub(super) fn check(&self, ds: &[Drawing]) -> Result<()> {
        self.layout().check()?;
        ensure!(
            self.selected.len() <= ds.len()
                && self
                    .selected
                    .iter()
                    .collect::<std::collections::HashSet<_>>()
                    .len()
                    == self.selected.len()
                && self
                    .selected
                    .iter()
                    .all(|id| !id.is_nil() && ds.iter().any(|d| d.id == *id)),
            "Missing drawing in job selection"
        );
        ensure!(
            self.name.len() <= 64
                && self
                    .name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || " _-".contains(c)),
            "Use letters, digits, spaces, dash or underscore for the drawing PDF suffix"
        );
        Ok(())
    }
    /// Direct drawing print uses inclusive, one-based sheet numbers.
    pub fn print_pages(
        &self,
        d: &Drawing,
        s: &ProjectState,
        range: Option<(usize, usize)>,
    ) -> Result<Vec<Page>> {
        let (first, last) = range.unwrap_or((1, d.sheets.len()));
        ensure!(
            first > 0 && first <= last && last <= d.sheets.len(),
            "Invalid drawing page range"
        );
        let mut selected = Vec::new();
        for i in 0..d.sheets.len() {
            let page = d.render(s, i).map_err(|e| {
                anyhow::anyhow!(
                    "{} · Sheet {} ({}) — {e}",
                    d.filename(s),
                    i + 1,
                    d.sheets[i].name
                )
            })?;
            ensure!(page.warnings.is_empty(), "{}", page.warnings.join(", "));
            if (first..=last).contains(&(i + 1)) {
                selected.push(self.layout_page(page)?);
            } else {
                pdf::output_tree(&page)?;
            }
        }
        Ok(selected)
    }
    pub fn page(&self, d: &Drawing, s: &ProjectState, i: usize) -> Result<Page> {
        self.layout_page(d.render(s, i)?)
    }
    pub(super) fn layout_page(&self, page: Page) -> Result<Page> {
        let (size, [x, y], scale) = self.layout().layout(page.size)?;
        if size == page.size && scale == 1. {
            return Ok(page);
        }
        let mut output = Page::new(page.title, size, Color::Color);
        output.warnings = page.warnings;
        let _ = write!(
            output.svg,
            r#"<g transform="translate({x} {y}) scale({scale})">{}</g>"#,
            page.svg
        );
        Ok(output.finish())
    }
    pub(super) fn filename(&self, index: Option<usize>) -> String {
        let mut stem = String::from("Drawings");
        if !self.name.trim().is_empty() {
            stem.push('-');
            stem.push_str(self.name.trim());
        }
        match index {
            Some(i) => format!("{stem}-{:02}.pdf", i + 1),
            None => format!("{stem}.pdf"),
        }
    }
    pub(super) fn files(&self, b: &Book, s: &ProjectState) -> Result<Vec<(String, Vec<u8>)>> {
        let mut out = vec![];
        let mut all = vec![];
        for (index, d) in b
            .documents
            .iter()
            .enumerate()
            .filter(|(_, d)| self.includes(d.id))
        {
            let pages = (0..d.sheets.len())
                .map(|i| self.page(d, s, i))
                .collect::<Result<Vec<_>>>()?;
            if self.separate {
                out.push((self.filename(Some(index)), pdf(&pages)?));
            } else {
                all.extend(pages);
            }
        }
        if !all.is_empty() {
            out.push((self.filename(None), pdf(&all)?));
        }
        ensure!(!out.is_empty(), "Select at least one drawing");
        Ok(out)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct SheetFormat {
    pub size: XY,
    pub border: bool,
    pub title_block: bool,
    pub heading: bool,
}
impl DrawingSheet {
    pub fn format(&self) -> SheetFormat {
        SheetFormat {
            size: self.size,
            border: !self.hide_border,
            title_block: !self.hide_title,
            heading: !self.hide_heading,
        }
    }
    pub fn apply_format(&mut self, f: &SheetFormat) -> Result<()> {
        ensure!(
            f.size.iter().all(|v| (110.0..=3000.).contains(v)),
            "Invalid sheet dimensions"
        );
        self.size = f.size;
        self.hide_border = !f.border;
        self.hide_title = !f.title_block;
        self.hide_heading = !f.heading;
        Ok(())
    }
}
