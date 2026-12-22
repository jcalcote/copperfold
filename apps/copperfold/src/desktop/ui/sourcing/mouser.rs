use super::*;
use catalog::mouser::{self, Results};

#[derive(Default)]
pub(super) struct Search {
    exact: bool,
    offset: usize,
    selected: Option<usize>,
    page: Option<Results>,
    pending: Option<Receiver<Result<Results, String>>>,
    message: String,
}

impl Search {
    fn run(&mut self, text: &str, offset: usize) {
        self.page = None;
        self.selected = None;
        self.message.clear();
        self.pending = None;
        if text.trim().is_empty() {
            self.message = "Enter a keyword or part number".into();
            return;
        }
        self.offset = offset;
        let (tx, rx) = std::sync::mpsc::channel();
        self.pending = Some(rx);
        let text = text.trim().to_owned();
        let exact = self.exact;
        std::thread::spawn(move || {
            let result =
                mouser_key::read().and_then(|key| mouser::search(&key, &text, exact, offset));
            let _ = tx.send(result.map_err(|e| e.to_string()));
        });
    }

    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        text: &mut String,
        state: &ProjectState,
        configure: &mut bool,
    ) -> Option<Product> {
        ui.horizontal_wrapped(|ui| {
            ui.strong("Mouser Electronics");
            if ui.button("Configure API key…").clicked() {
                *configure = true;
            }
        });
        let mode = ui.checkbox(&mut self.exact, "Exact part number");
        let field = ui.add(
            egui::TextEdit::singleline(text)
                .hint_text("Keyword, manufacturer or Mouser part number"),
        );
        if field.changed() || mode.changed() {
            self.pending = None;
            self.page = None;
            self.selected = None;
            self.message.clear();
        }
        if ui.button("Search").clicked()
            || (field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
        {
            self.run(text, 0);
        }
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(result) => {
                    self.pending = None;
                    match result {
                        Ok(page) => self.page = Some(page),
                        Err(msg) => self.message = msg,
                    }
                }
                Err(TryRecvError::Empty) => {
                    ui.spinner();
                    ui.ctx().request_repaint_after(Duration::from_millis(100));
                }
                Err(TryRecvError::Disconnected) => {
                    self.pending = None;
                    self.message = "Mouser search interrupted".into();
                }
            }
        }
        if !self.message.is_empty() {
            ui.label(&self.message);
        }
        let page = self.page.as_ref()?;
        let mut next = None;
        ui.horizontal(|ui| {
            if page.parts.is_empty() {
                ui.label("No matching parts");
            } else {
                ui.label(format!(
                    "{}–{} of {}",
                    self.offset + 1,
                    self.offset + page.parts.len(),
                    page.number_of_result
                ));
            }
            if !self.exact && self.offset > 0 && ui.button("Previous").clicked() {
                next = Some(self.offset.saturating_sub(mouser::PAGE_SIZE));
            }
            let end = self.offset + page.parts.len();
            if !self.exact
                && end < page.number_of_result
                && !page.parts.is_empty()
                && ui.button("Next").clicked()
            {
                next = Some(end);
            }
        });
        if let Some(offset) = next {
            self.run(text, offset);
            return None;
        }
        egui::ScrollArea::vertical()
            .max_height(180.)
            .show(ui, |ui| {
                for (index, part) in page.parts.iter().enumerate() {
                    let label = format!(
                        "{} {} · {}",
                        part.manufacturer.as_deref().unwrap_or_default(),
                        part.manufacturer_part_number.as_deref().unwrap_or_default(),
                        part.mouser_part_number.as_deref().unwrap_or_default()
                    );
                    if ui
                        .selectable_label(self.selected == Some(index), label)
                        .clicked()
                    {
                        self.selected = Some(index);
                    }
                }
            });
        let part = page.parts.get(self.selected?)?;
        ui.separator();
        if let Some(description) = &part.description {
            ui.label(description);
        }
        if let Some(availability) = &part.availability {
            ui.label(availability);
        }
        for price in part.price_breaks.iter().flatten() {
            ui.label(format!(
                "{}+    {} {}",
                price.quantity,
                price.price,
                price.currency.as_deref().unwrap_or_default()
            ));
        }
        ui.horizontal_wrapped(|ui| {
            if let Some(mpn) = &part.manufacturer_part_number {
                search_digikey_link(ui, mpn);
            }
            for (title, url) in [
                ("View on Mouser", &part.product_detail_url),
                ("Datasheet", &part.data_sheet_url),
            ] {
                if let Some(url) = url
                    .as_ref()
                    .filter(|v| v.starts_with("https://") || v.starts_with("http://"))
                {
                    ui.hyperlink_to(title, url);
                }
            }
        });
        ui.label(format!(
            "Lifecycle · {}",
            part.lifecycle_status.as_deref().unwrap_or("unknown")
        ));
        for attr in part.product_attributes.iter().flatten() {
            if let (Some(key), Some(value)) = (&attr.attribute_name, &attr.attribute_value) {
                ui.label(format!("{key} · {value}"));
            }
        }
        ui.weak("Supplier information only. Electrical specifications have not been checked.");
        let model = state
            .symbols
            .catalog_parts
            .iter()
            .find(|p| part.matches_local(&p.resistor))
            .map(Product::from)
            .or_else(|| {
                catalog::examples()
                    .0
                    .into_iter()
                    .find(|p| part.matches_local(&p.resistor))
            });
        if let Some(product) = model {
            ui.label(format!(
                "Keeps local {} order code {} · {}",
                product.supplier, product.offers[0].sku, product.resistor.package
            ));
            if ui.button("Use matching local catalog part…").clicked() {
                return Some(product);
            }
        } else {
            ui.weak("No verified local manufacturer, part and package match.");
        }
        None
    }
}
