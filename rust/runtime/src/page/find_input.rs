use super::{Page, Surface};
use crate::{
    access::AccessHost,
    controls::{
        characters::Characters,
        input_keys::System,
        typing::{Found, InputTarget, Outcome, Rows, Typed},
    },
    layout::{page::TextHost, tree::Kind},
    values::{Error, Result},
};

impl Page<'_> {
    fn editor_flag(&self, at: usize, key: u16) -> Result<bool> {
        let props = self.session.instances()[at].properties.slice(self.session.properties()).ok_or(Error::InvalidReference)?;
        match props.iter().rev().find(|p| p.key == key) {
            Some(prop) => self.session.values().truth(prop.value),
            None => Ok(false),
        }
    }

    pub(super) fn editor_visible(&self, at: usize) -> Result<bool> {
        let instances = self.session.instances();
        if let Some(e) = self.layout.element(at).filter(|&e| self.layout.identity(e) == instances[at].identity) {
            return Ok(!self.layout.is_out_of_sight(e));
        }
        for index in std::iter::successors(Some(at), |&i| instances[i].parent.map(|id| id as usize)) {
            if self.editor_flag(index, crate::access::key::HIDDEN)? { return Ok(false); }
        }
        Ok(true)
    }

    pub fn find_target(&mut self, input: InputTarget<'_>) -> Result<Option<u32>> {
        use crate::layout::flights::is_named;
        let within = matches!(input, InputTarget::Within(_));
        if !within { self.sync_controls()?; }
        let host_holds = self.host_holds_focus() && matches!(input, InputTarget::Mounted(_));
        let instances = self.session.instances();
        for (index, node) in instances.iter().enumerate() {
            let Some(kind) = Kind::from_code(node.kind).filter(|k| k.is_input()) else { continue };
            if within {
                if self.editor_flag(index, crate::access::key::DISABLED)? || !self.editor_visible(index)? { continue; }
            } else {
                let Some(target) = self.interaction.as_ref().and_then(|state| state.view.targets().get(index)) else { continue };
                let is_open = !target.control.disabled || host_holds && matches!(kind, Kind::KeyEntry | Kind::CodeField);
                let Some(e) = self.layout.element(index).filter(|_| is_open) else { continue };
                if self.layout.is_out_of_sight(e) { continue; }
            }
            let name = match input {
                InputTarget::Mounted(id) if node.identity == id => return Ok(Some(index as u32)),
                InputTarget::Mounted(_) => continue,
                InputTarget::Name(name) | InputTarget::Within(name) => name,
            };
            if name.is_empty() || is_named(&self.session, index, name)? {
                return Ok(Some(index as u32));
            }
            if !within && !matches!(kind, Kind::TextField | Kind::SearchField) { continue; }
            for id in std::iter::successors(node.parent, |&id| instances[id as usize].parent) {
                if is_named(&self.session, id as usize, name)? { return Ok(Some(index as u32)); }
            }
        }
        Ok(None)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn find_input(
        &mut self,
        input: InputTarget<'_>,
        found: Found,
        rules: &impl Characters,
        rows: &Rows,
        system: System,
        surface: Surface,
        host: &mut (impl TextHost + AccessHost),
    ) -> Result<Outcome<'static>> {
        let Some(mut instance) = self.find_target(input)? else { return Ok(Outcome::default()) };
        if found == Found::EmptyCell && !self.has_empty_cell(instance)? {
            return Ok(Outcome::default());
        }
        let mut stored = None;
        let is_new = self.focus() != Some(instance);
        if is_new {
            if self.field_edit().is_some_and(|edit| edit.marked().is_some()) {
                stored = self.type_in(Typed::Unmark, rules, rows, system, surface, host)?.stored;
                let Some(again) = self.find_target(input)? else { return Ok(Outcome { stored, ..Outcome::default() }) };
                instance = again;
            }
            let identity = self.session.instances().get(instance as usize).ok_or(Error::InvalidReference)?.identity;
            if let Some(state) = &mut self.interaction {
                state.opening_field = (!state.view.is_visible_instance(instance)).then_some(identity);
            }
            self.move_focus(Some(instance), surface, host)?;
            self.sync_controls()?;
            if let Some(state) = &mut self.interaction {
                state.typing = None;
            }
            let Some(moved) = self.layout.mounted_instance(identity) else { return Ok(Outcome { stored, ..Outcome::default() }) };
            instance = moved;
        }
        if self.focus() != Some(instance) {
            return Ok(Outcome { stored, ..Outcome::default() });
        }
        if self.is_time(instance) && is_new {
            self.aim_time(0, surface, host)?;
        } else if found == Found::EmptyCell {
            self.shake_empty_cell(instance, surface, host)?;
        } else if !self.is_time(instance) && !self.is_code(instance) && !self.is_entry(instance) {
            self.type_in(Typed::Unmark, rules, rows, system, surface, host)?;
            if found == Found::All {
                self.type_in(Typed::Select([0, usize::MAX]), rules, rows, system, surface, host)?;
            }
        }
        Ok(Outcome { handled: true, stored, ..Outcome::default() })
    }
}
