//! A fabrication source is independent of the direction from which it is viewed.
use super::*;
use eda_model::Layer;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Film {
    #[default]
    Face,
    All,
    Copper(Layer),
    TopMask,
    BottomMask,
    TopPaste,
    BottomPaste,
    TopSilk,
    BottomSilk,
}
impl Film {
    pub(super) fn legacy(&self) -> bool {
        *self == Self::Face
    }
    pub fn choices(s: &ProjectState, classes: [bool; 4]) -> Vec<Self> {
        let mut layers = Vec::new();
        if classes[0] {
            layers.extend(s.pcb.board.layers().into_iter().map(Self::Copper));
        }
        for (enabled, pair) in classes[1..].iter().zip([
            [Self::TopMask, Self::BottomMask],
            [Self::TopPaste, Self::BottomPaste],
            [Self::TopSilk, Self::BottomSilk],
        ]) {
            if *enabled {
                layers.extend(pair)
            }
        }
        layers
    }
    pub fn label(self, s: &ProjectState) -> String {
        match self {
            Self::Face => "Follow View Side".into(),
            Self::All => "All (for document template)".into(),
            Self::Copper(l) => s
                .pcb
                .board
                .stackup()
                .into_iter()
                .find(|r| r.layer == l)
                .map_or_else(|| format!("Missing {} · choose Layer", l.key()), |r| r.name),
            Self::TopMask => "Top Solder Mask".into(),
            Self::BottomMask => "Bottom Solder Mask".into(),
            Self::TopPaste => "Top Paste".into(),
            Self::BottomPaste => "Bottom Paste".into(),
            Self::TopSilk => "Top Overlay (Silk)".into(),
            Self::BottomSilk => "Bottom Overlay (Silk)".into(),
        }
    }
    pub(super) fn plot(self) -> String {
        match self {
            Self::Copper(l) => l.gerber(),
            Self::TopMask => "top_mask".into(),
            Self::BottomMask => "bottom_mask".into(),
            Self::TopPaste => "top_paste".into(),
            Self::BottomPaste => "bottom_paste".into(),
            Self::TopSilk => "top_silkscreen".into(),
            Self::BottomSilk => "bottom_silkscreen".into(),
            Self::All | Self::Face => unreachable!("resolve preview and legacy face first"),
        }
    }
}
impl Object {
    pub fn resolved_film(&self) -> Film {
        match self.film {
            Film::Face if self.bottom => Film::Copper(Layer::BottomCopper),
            Film::Face | Film::All => Film::Copper(Layer::TopCopper),
            f => f,
        }
    }
    pub fn film_name(&self, s: &ProjectState) -> String {
        let name = self.resolved_film().label(s);
        if self.film == Film::All {
            format!("All · preview {name}")
        } else {
            name
        }
    }
    pub(super) fn foil(&self) -> u64 {
        if let Film::Copper(l) = self.resolved_film() {
            l.bit()
        } else {
            0
        }
    }
}
impl DrawingSheet {
    pub fn repeated(&self) -> bool {
        self.items
            .iter()
            .any(|o| o.kind == Kind::Fabrication && o.film == Film::All)
    }
    fn copy_for(&self, film: Film) -> Self {
        let mut sh = self.clone();
        sh.id = Id::new_v4();
        let ids: std::collections::HashMap<_, _> =
            sh.items.iter().map(|o| (o.id, Id::new_v4())).collect();
        for o in &mut sh.items {
            o.id = ids[&o.id];
            o.view = o.view.map(|id| ids[&id]);
            for id in &mut o.control.datums {
                *id = ids[id];
            }
            if o.film == Film::All {
                o.film = film;
            }
        }
        sh.sync_projections();
        sh
    }
}
impl Drawing {
    pub fn read_template(bytes: &[u8]) -> Result<Self> {
        let d: Self = serde_json::from_slice(bytes)?;
        d.check()?;
        for sh in &d.sheets {
            let ids: std::collections::HashMap<_, _> =
                sh.items.iter().map(|o| (o.id, o.kind)).collect();
            let repeated = sh.repeated();
            for o in &sh.items {
                if !o.graphic.png.is_empty() {
                    o.graphic.check_picture()?;
                }

                ensure!(
                    !matches!(o.film, Film::Copper(Layer::Inner(_))),
                    "Fixed inner layers cannot transfer between boards. Choose All or a portable outer layer before saving the template."
                );
                ensure!(
                    !o.id.is_nil()
                        && o.view.is_none_or(|id| ids.get(&id).is_some_and(|&kind| {
                            if o.kind.targets() > 0 {
                                kind.planar()
                            } else {
                                o.accepts_parent(kind)
                            }
                        }))
                        && o.control
                            .datums
                            .iter()
                            .all(|id| ids.get(id) == Some(&Kind::Datum)),
                    "Repair missing or incompatible source views and datums on their own sheet before reuse"
                );
                ensure!(
                    !repeated
                        || !o.kind.table()
                        || o.subset
                        || (o.table_id == 0 && o.rows == 0 && o.start == 0),
                    "Move continued or ranged tables off All sheets before expanding the template"
                );
            }
        }
        serde_json::from_slice(&d.template()?).map_err(Into::into)
    }
    pub fn from_template_layers(
        s: &ProjectState,
        bytes: &[u8],
        classes: [bool; 4],
    ) -> Result<Self> {
        let mut d = Self::read_template(bytes)?;
        let layers = Film::choices(s, classes);
        let mut count = 0;
        let mut expanded_bytes = 0;
        for sh in &d.sheets {
            let copies = if sh.repeated() { layers.len() } else { 1 };
            ensure!(copies > 0, "Select at least one layer class for All");
            expanded_bytes += serde_json::to_vec(sh)?.len() as u64 * copies as u64;
            count += copies;
        }
        ensure!(
            count <= 256,
            "Expansion exceeds 256 sheets. Select fewer layers."
        );
        ensure!(
            expanded_bytes <= 128 * 1024 * 1024,
            "Expanded drawing exceeds 128 MiB. Reduce images or layers."
        );
        let mut sheets = Vec::with_capacity(count);
        for sh in &d.sheets {
            if sh.repeated() {
                sheets.extend(layers.iter().map(|&f| sh.copy_for(f)));
            } else {
                sheets.push(sh.copy_for(Film::Face));
            }
        }
        d.sheets = sheets;
        d.id = Id::new_v4();
        d.refresh(s);
        d.check()?;
        Ok(d)
    }
}
