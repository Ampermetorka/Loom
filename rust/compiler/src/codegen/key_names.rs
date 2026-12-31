use super::{Codegen, Scope};
use crate::Value;
use crate::syntax::{Expr, Handler, Location};
use std::collections::HashSet;

fn arriving_name(written: &str) -> Option<&'static str> {
    Some(match written {
        "enter" | "Enter" | "Return" => "return",
        "backspace" | "Backspace" | "Delete" => "delete",
        "esc" | "Esc" | "Escape" => "escape",
        "pageup" | "PageUp" => "pageUp",
        "pagedown" | "PageDown" => "pageDown",
        "ArrowUp" | "arrowUp" | "arrowup" => "up",
        "ArrowDown" | "arrowDown" | "arrowdown" => "down",
        "ArrowLeft" | "arrowLeft" | "arrowleft" => "left",
        "ArrowRight" | "arrowRight" | "arrowright" => "right",
        "Space" | "spacebar" => "space",
        "Tab" => "tab",
        "Home" => "home",
        "End" => "end",
        _ => return None,
    })
}

#[derive(Default)]
pub(super) struct KeyNames {
    handler: Option<(String, String)>,
    compared: HashSet<String>,
    suspects: Vec<(String, &'static str, Location)>,
    waiting: Vec<(String, String, Location)>,
    pub(super) emitted: HashSet<String>,
}

impl Codegen<'_> {
    pub(super) fn enter_key_handler(&mut self, handler: &Handler) {
        let listens = self.lints && matches!(handler.name.as_str(), "key" | "keyUp" | "fieldKey");
        self.key_names.handler =
            handler.params.first().filter(|_| listens).map(|param| (handler.name.clone(), param.clone()));
    }

    pub(super) fn lint_key_name(&mut self, a: &Expr, b: &Expr, scope: &Scope) {
        let Some((_, param)) = &self.key_names.handler else { return };
        for (value, other) in [(a, b), (b, a)] {
            let (Expr::Ident(name, loc), Expr::Literal(Value::String(written))) = (value, other) else { continue };
            if name != param || scope.lookup_local(name) != Some(0) {
                continue;
            }
            self.key_names.compared.insert(written.to_string());
            if let Some(arrives) = arriving_name(written) {
                self.key_names.suspects.push((written.to_string(), arrives, *loc));
            }
        }
    }

    pub(super) fn leave_key_handler(&mut self) {
        let Some((handler, _)) = self.key_names.handler.take() else { return };
        for (written, arrives, loc) in std::mem::take(&mut self.key_names.suspects) {
            if !self.key_names.compared.contains(arrives) {
                let message = format!("on {handler} never receives \"{written}\"; that key arrives as \"{arrives}\"");
                self.key_names.waiting.push((handler.clone(), message, loc));
            }
        }
        self.key_names.compared.clear();
    }

    pub(super) fn report_key_names(&mut self) {
        for (handler, message, loc) in std::mem::take(&mut self.key_names.waiting) {
            if !self.key_names.emitted.contains(&handler) {
                self.report_input(message, loc, &Scope::root(0), false);
            }
        }
    }
}
