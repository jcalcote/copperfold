use super::*;

fn counterparts(state: &ProjectState, from: Tab, ids: &[Id]) -> Vec<Id> {
    let mut matched: Vec<_> = state
        .pcb
        .components
        .iter()
        .filter_map(|part| {
            let (source, target) = match from {
                Tab::Schematic => (part.source_component_id, part.id),
                Tab::Pcb => (part.id, part.source_component_id),
                Tab::OutputJob => return None,
            };
            ids.binary_search(&source).is_ok().then_some(target)
        })
        .collect();
    matched.sort_unstable();
    matched.dedup();
    if from == Tab::Pcb {
        selection::retain_present(&mut matched, state, Tab::Schematic);
    }
    matched
}

impl DesktopApp {
    pub(super) fn matching_components(&self) -> Vec<Id> {
        self.state
            .as_ref()
            .map_or_else(Vec::new, |s| counterparts(s, self.tab, &self.selection.ids))
    }
    pub(super) fn jump_to_counterparts(&mut self) {
        let ids = self.matching_components();
        if ids.is_empty() {
            self.status = "No transferred component in the selection".into();
            return;
        }
        let target = if self.tab == Tab::Pcb {
            Tab::Schematic
        } else {
            Tab::Pcb
        };
        self.select_tab(target);
        self.selection.ids = ids;
        if let Some(state) = &self.state
            && let Some(p) = object_position(state, target, self.selection.ids[0])
        {
            self.focused = Some((target, p));
        }
        self.status = format!(
            "{} corresponding component(s) selected",
            self.selection.ids.len()
        );
    }
}
