use super::{Codegen, Result, Scope, error};
use crate::{
    Trust, Value,
    syntax::{Expr, Location},
};
use std::rc::Rc;

fn safe_name(text: &str) -> bool {
    !text.is_empty()
        && !text.starts_with('/')
        && !text.contains("..")
        && !text.contains(['\\', ':'])
        && crate::text::clusters(text).len() <= 256
}

impl Codegen<'_> {
    pub(super) fn vector(&mut self, expr: &Expr, scope: &Scope, loc: Location) -> Result<usize> {
        let Some(Value::String(text)) = self.constant(expr, scope)? else {
            return Err(error(r#"Svg needs a constant: a file name or inline """<svg …>""""#, Some(loc)));
        };
        let loaded;
        let source = if text.trim_start().starts_with('<') {
            &*text
        } else {
            if self.trust != Trust::App {
                return Err(error(format!("Svg requires inline data at {} trust", self.trust.name()), Some(loc)));
            }
            if !safe_name(&text) {
                return Err(error(format!("Svg file name {text} must be relative, without .."), Some(loc)));
            }
            loaded = self
                .resources
                .and_then(|resolve| resolve(&text))
                .ok_or_else(|| error(format!("Svg file {text} not found"), Some(loc)))?;
            &loaded
        };
        self.spend(source.len() >> 2, Some(loc))?;
        let limits = if self.trust == Trust::Untrusted { loom_svg::Limits::UNTRUSTED } else { loom_svg::Limits::APP };
        let mut steps = 0;
        let compiled =
            loom_svg::compile_counting(source, &limits, &mut steps).map_err(|e| error(e.to_string(), Some(loc)))?;
        self.spend(steps, None)?;
        if self.lints {
            for warning in compiled.warnings {
                let mut issue = error(format!("svg: {warning}"), Some(loc));
                issue.file = self.imported_file(scope);
                self.warnings.push(issue.linted("svg"));
            }
        }
        let data = compiled.vector.encoded();
        if let Some(&index) = self.vector_indices.get(data.as_slice()) {
            return Ok(index);
        }
        let index = self.vectors.len();
        if index >= 4096 {
            return Err(error("more than 4096 Svg drawings in one document", Some(loc)));
        }
        let vector: Rc<[u8]> = data.into();
        self.vector_indices.insert(vector.clone(), index);
        self.vectors.push(vector);
        Ok(index)
    }
}
