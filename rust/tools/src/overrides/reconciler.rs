//! After the build or the screen has moved on, each stored change is kept, merged onto the new screen, or queued to be
//! redone (`loom_compiler::changes::waiting`), with the checks of the resolver for a merged screen.
//!
//! The screen resolver, the sources of the new screens and the clock are arguments.

use super::{
    module_overrides::{Compiler, ScreenResolver},
    policy::Outcome,
    record::{Date, OverrideRecord, State},
    signing::OverrideError,
    storage::Folder,
    waiting::Step,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
};

pub struct Reconciler<C: Compiler> {
    pub resolver: ScreenResolver<C>,
    pub base_source: Box<dyn Fn(&str) -> Option<String>>,
    pub bundled_document: Box<dyn Fn(&str) -> Option<C::Doc>>,
    pub now: Rc<dyn Fn() -> Date>,
}

impl<C: Compiler> Reconciler<C> {
    pub fn new(
        resolver: ScreenResolver<C>,
        base_source: impl Fn(&str) -> Option<String> + 'static,
        bundled_document: impl Fn(&str) -> Option<C::Doc> + 'static,
        now: impl Fn() -> Date + 'static,
    ) -> Self {
        Self {
            resolver,
            base_source: Box::new(base_source),
            bundled_document: Box::new(bundled_document),
            now: Rc::new(now),
        }
    }

    fn folder(&self) -> Folder {
        Folder {
            now: Some(self.now.clone()),
            versioning: self.resolver.versioning.clone().filter(|_| self.resolver.tracks_versions()),
            ..self.resolver.folder.clone()
        }
    }

    pub fn override_ids(&self) -> Vec<String> {
        self.folder().override_ids()
    }

    pub fn needs_work(&self, id: &str) -> bool {
        self.folder().needs_work(id)
    }

    pub fn stale_ids(&self, ids: Option<&BTreeSet<String>>) -> Vec<String> {
        self.override_ids()
            .into_iter()
            .filter(|id| ids.is_none_or(|ids| ids.contains(id)) && self.needs_work(id))
            .collect()
    }

    pub fn reconcile_all(&self, ids: Option<&BTreeSet<String>>) -> BTreeMap<String, Outcome> {
        self.override_ids()
            .into_iter()
            .filter(|id| ids.is_none_or(|ids| ids.contains(id)))
            .map(|id| {
                let outcome = self.reconcile(&id);
                (id, outcome)
            })
            .collect()
    }

    pub fn reconcile(&self, id: &str) -> Outcome {
        let (folder, new_base, bundled) = (self.folder(), (self.base_source)(id), (self.bundled_document)(id));
        let has_screen = bundled.is_some() || self.resolver.is_module(id);
        let candidate = match folder.follow(id, new_base.as_deref(), has_screen) {
            Step::Done(outcome) => return outcome,
            Step::Check(candidate) => candidate,
        };
        let problem = match &bundled {
            Some(bundled) => self.resolver.validate(id, &candidate, bundled),
            None => self.resolver.validate_module(id, &candidate),
        };
        folder.settle(id, &candidate, &new_base.unwrap_or_default(), problem.as_deref())
    }

    pub fn records(&self) -> Vec<OverrideRecord> {
        self.folder().records()
    }

    pub fn pending(&self) -> Vec<OverrideRecord> {
        self.records().into_iter().filter(|record| record.state == State::Pending).collect()
    }

    pub fn previous_source(&self, id: &str) -> Option<String> {
        self.folder().previous_source(id)
    }

    pub fn mark_redo_requested(&self, id: &str) {
        self.folder().mark_redo_requested(id);
    }

    pub fn mark_failed(&self, id: &str, reason: &str) -> Result<(), OverrideError> {
        self.folder().mark_failed(id, reason)
    }

    pub fn retry(&self, id: &str) -> Result<(), OverrideError> {
        self.folder().retry(id)
    }
}
