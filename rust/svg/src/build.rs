use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use crate::attributes::{Attributes, Name, Text};
use crate::filters::Filter;
use crate::geometry::{Rect, Transform};
use crate::style::{Paint as SvgPaint, Style};
use crate::stylesheet::{self, Sheet};
use crate::transform::aspect;
use crate::vector::{Content, Limits, Node};
use crate::walk::{Group, Stack, Task};
use crate::xml::{self, Element};
use crate::{Error, WORK_LIMIT, error, numbers, text};

pub struct Compiled {
    pub vector: Content,
    pub warnings: Vec<String>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct PaintKey {
    pub element: usize,
    pub width: u64,
    pub height: u64,
    pub font_size: u64,
}

pub(crate) struct Builder<'a> {
    pub tree: Vec<Element<'a>>,
    pub source: &'a str,
    pub c: Content,
    pub warnings: Vec<String>,
    pub limits: Limits,
    pub ids: HashMap<String, usize>,
    pub gradient_index: HashMap<PaintKey, i32>,
    pub clip_index: HashMap<PaintKey, i32>,
    pub outer_clips: HashMap<i32, Vec<i32>>,
    pub inner_clips: Vec<(Text<'a>, Transform)>,
    pub expanding: HashSet<usize>,
    pub use_depth: usize,
    pub clip_depth: usize,
    pub marker_context: Option<Node>,
    pub context_paints: Option<(SvgPaint, SvgPaint)>,
    pub box_clip_depth: usize,
    pub missing_size: bool,
    pub masked: Option<usize>,
    pub pattern_windows: Vec<bool>,
    pub filtered: Option<usize>,
    pub read_filters: HashMap<usize, Option<Filter>>,
    pub expands_paints: bool,
    pub has_expanded_paints: bool,
    pub copied_points: usize,
    pub losses: usize,
    pub viewport: (f64, f64),
    pub font_size: f64,
    pub root_font_size: f64,
    pub budget: i64,
    pub visit_limit: i64,
    pub visit_budget: i64,
    pub steps: usize,
    pub work: Stack<Task>,
    pub groups: Stack<Group>,
}

impl<'a> Builder<'a> {
    fn new(tree: Vec<Element<'a>>, source: &'a str, limits: Limits, expands_paints: bool) -> Self {
        let visit_limit = (limits.max_nodes.min(i64::MAX as usize / 4 - 16) * 4 + 64) as i64;
        Self {
            tree,
            source,
            c: Content::default(),
            warnings: Vec::new(),
            limits,
            ids: HashMap::new(),
            gradient_index: HashMap::new(),
            clip_index: HashMap::new(),
            outer_clips: HashMap::new(),
            inner_clips: Vec::new(),
            expanding: HashSet::new(),
            use_depth: 0,
            clip_depth: 0,
            marker_context: None,
            context_paints: None,
            box_clip_depth: 0,
            missing_size: false,
            masked: None,
            pattern_windows: Vec::new(),
            filtered: None,
            read_filters: HashMap::new(),
            expands_paints,
            has_expanded_paints: false,
            copied_points: 0,
            losses: 0,
            viewport: (300.0, 150.0),
            font_size: 16.0,
            root_font_size: 16.0,
            budget: limits.max_nodes as i64,
            visit_limit,
            visit_budget: visit_limit,
            steps: 0,
            work: Stack::work(),
            groups: Stack::groups(),
        }
    }

    pub fn warn(&mut self, message: impl AsRef<str>) {
        self.losses += 1;
        self.note(message.as_ref());
    }

    pub fn note(&mut self, message: &str) {
        if self.warnings.len() < 32 && !self.warnings.iter().any(|w| w == message) {
            self.warnings.push(message.to_string());
        }
    }

    pub fn spend(&mut self) -> Result<(), Error> {
        self.budget -= 1;
        if self.budget >= 0 {
            Ok(())
        } else {
            error(format!(
                "more than {} drawn elements",
                self.limits.max_nodes
            ))
        }
    }

    pub fn spend_visit(&mut self, count: usize) -> Result<(), Error> {
        self.visit_budget -= count as i64;
        self.steps += count;
        if self.visit_budget < 0 {
            return error(format!("more than {} expanded elements", self.visit_limit));
        }
        self.check_steps()
    }

    pub fn check_steps(&self) -> Result<(), Error> {
        if self.steps <= WORK_LIMIT {
            Ok(())
        } else {
            error(format!(
                "more than {WORK_LIMIT} steps to read the attributes"
            ))
        }
    }

    fn work(&self) -> usize {
        self.steps + self.c.points.len() + self.c.nodes.len()
    }

    fn collect_ids(&mut self, e: usize) {
        if let Some(id) = self.tree[e].attrs.get(Name::Id)
            && !self.ids.contains_key(id)
        {
            self.ids.insert(id.to_string(), e);
        }
        for at in 0..self.tree[e].children.len() {
            self.collect_ids(self.tree[e].children[at]);
        }
    }

    fn read_sheets(&self, e: usize, sheet: &mut Sheet) {
        if self.tree[e].name == "style" {
            sheet.add(&self.tree[e]);
        }
        for &child in &self.tree[e].children {
            self.read_sheets(child, sheet);
        }
    }

    fn apply_style_sheets(&mut self, root: usize) -> Result<(), Error> {
        let mut sheet = Sheet::new(self.limits.max_nodes.saturating_mul(64));
        self.read_sheets(root, &mut sheet);
        for message in std::mem::take(&mut sheet.warnings) {
            self.warn(message);
        }
        sheet.apply(&mut self.tree, root, self.source)?;
        self.steps += sheet.steps + (sheet.copied >> 2);
        Ok(())
    }

    fn build(&mut self, root: usize, has_ids: bool, has_styles: bool) -> Result<(), Error> {
        if has_ids {
            self.collect_ids(root);
        }
        if has_styles {
            self.apply_style_sheets(root)?;
        } else {
            stylesheet::resolve_root_defaults(&mut self.tree, root);
        }
        let own = self.props(root);
        if let Some(size) = own
            .get(Name::FontSize)
            .and_then(|raw| crate::style::resolve_font_size(raw, self.font_size, 16.0))
        {
            (self.font_size, self.root_font_size) = (size, size);
        }
        let attrs = self.tree[root].attrs.clone();
        let view = numbers::list(attrs.get(Name::ViewBox).unwrap_or(""));
        let w = self.root_length(&attrs, &own, Name::Width);
        let h = self.root_length(&attrs, &own, Name::Height);
        let vb = if view.len() == 4 && view[2] > 0.0 && view[3] > 0.0 {
            [view[0], view[1], view[2], view[3]]
        } else {
            if attrs.get(Name::ViewBox).is_some() {
                self.warn("viewBox ignored: it needs four numbers with a positive size");
            }
            [0.0, 0.0, w.unwrap_or(300.0), h.unwrap_or(150.0)]
        };
        let mut width = w.unwrap_or_else(|| h.map_or(vb[2], |h| h * vb[2] / vb[3]));
        let mut height = h.unwrap_or_else(|| w.map_or(vb[3], |w| w * vb[3] / vb[2]));
        if width <= 0.0 || height <= 0.0 {
            (width, height) = (vb[2], vb[3]);
        }
        self.c.view_box = vb.map(|v| v as f32);
        self.c.width = crate::geometry::min(width, 100_000.0) as f32;
        self.c.height = crate::geometry::min(height, 100_000.0) as f32;
        (self.c.align, self.c.slice) = aspect(attrs.get(Name::PreserveAspectRatio));
        self.viewport = (vb[2], vb[3]);
        self.element(
            root,
            true,
            &Style::default(),
            Transform::IDENTITY,
            Transform::IDENTITY,
        )?;
        self.missing_size = view.len() != 4 && (w.is_none() || h.is_none());
        Ok(())
    }

    fn warn_about_missing_size(&mut self) {
        let (width, height) = (self.c.view_box[2], self.c.view_box[3]);
        if self.missing_size
            && self.reaches_outside(
                Rect::new(0.0, 0.0, f64::from(width), f64::from(height)),
                0,
                Transform::IDENTITY,
            )
        {
            self.warn(format!(
                "without a viewBox the size is {} x {}, and the drawing reaches outside",
                width as i64, height as i64
            ));
        }
    }

    fn root_length(&self, root: &Attributes, own: &Attributes, name: Name) -> Option<f64> {
        let length = |raw| crate::style::absolute_length(raw, self.font_size, self.root_font_size);
        own.get(name)
            .and_then(length)
            .or_else(|| root.get(name).and_then(length))
    }

    pub fn props(&mut self, e: usize) -> Rc<Attributes<'a>> {
        let element = &self.tree[e];
        let extra = match element.raw_d {
            Some((from, to)) if element.attrs.get(Name::D).is_none() => 1 + to - from,
            _ => 0,
        };
        self.steps += element.attrs.steps(extra);
        let attrs = element.attrs.clone();
        if attrs.get(Name::Style).is_none_or(str::is_empty) {
            return attrs;
        }
        let mut out = (*attrs).clone();
        let mut pending = Vec::new();
        if let Some(style) = attrs.text(Name::Style) {
            stylesheet::apply_inline_style(style, &mut out, &mut pending);
        }
        for message in pending {
            self.warn(message);
        }
        Rc::new(out)
    }

    pub fn warn_about_style(&mut self, p: &Attributes, root: bool) {
        for (name, value) in p.others.iter() {
            match name.as_ref() {
                "mix-blend-mode" => {
                    let keyword = text::lowercased(text::trimmed(value));
                    if !["normal", "inherit", "initial"].contains(&keyword.as_str())
                        && self.c.nodes.iter().any(|n| !n.group)
                    {
                        self.warn("mix-blend-mode is not supported and is ignored");
                    }
                }
                "background-color" | "background"
                    if root
                        && crate::color::color(value, Some(0xff))
                            .is_some_and(|color| color & 0xff > 0) =>
                {
                    self.warn("background-color is not supported and is ignored");
                }
                _ => {}
            }
        }
    }

    pub fn scan_unsafe(&mut self, attrs: &Attributes) {
        for key in attrs.others.keys() {
            if text::starts_with(&text::lowercased(key), "on") {
                self.warn("event attributes are ignored");
            }
        }
    }
}

fn build<'a>(
    source: &'a str,
    limits: Limits,
    expands_paints: bool,
    steps: &mut usize,
) -> Result<Builder<'a>, Error> {
    let document = xml::parse(
        source,
        limits.max_nodes * 4 + 64,
        limits.max_depth + 16,
        limits.max_source_bytes,
    )?;
    let root = document.root;
    let name = &document.elements[root].name;
    if name != "svg" {
        return error(format!("the root element is <{name}>, not <svg>"));
    }
    let expanded = document.expanded_bytes;
    let mut builder = Builder::new(document.elements, source, limits, expands_paints);
    let built = builder
        .build(root, document.has_id, document.has_style)
        .and_then(|()| {
            builder.check_steps()?;
            match builder.c.validate(&limits) {
                Ok(()) => Ok(()),
                Err(problem) => error(problem),
            }
        });
    if let Err(failure) = built {
        if !(builder.has_expanded_paints && builder.steps <= WORK_LIMIT) {
            return Err(failure);
        }
        *steps += builder.work() + ((expanded + source.len()) >> 2);
        drop(builder);
        return self::build(source, limits, false, steps);
    }
    *steps += builder.work() + (expanded >> 2);
    builder.warn_about_missing_size();
    Ok(builder)
}

pub fn compile(source: &str, limits: &Limits) -> Result<Compiled, Error> {
    compile_counting(source, limits, &mut 0)
}

pub fn compile_counting(
    source: &str,
    limits: &Limits,
    steps: &mut usize,
) -> Result<Compiled, Error> {
    if source.len() > limits.max_source_bytes {
        return error(format!(
            "document is larger than {} bytes",
            limits.max_source_bytes
        ));
    }
    let builder = build(source, *limits, true, steps)?;
    Ok(Compiled {
        vector: builder.c,
        warnings: builder.warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn built(source: &str) -> Builder<'_> {
        build(source, Limits::APP, true, &mut 0).unwrap()
    }

    #[test]
    fn the_choice_of_a_switch_and_its_language_are_read_once() {
        let source = r##"<svg viewBox="0 0 9 9"><switch id="s"><g systemLanguage="en"/></switch><use href="#s"/></svg>"##;
        let builder = built(source);
        let switch = builder.tree.iter().find(|e| e.name == "switch").unwrap();
        let group = &builder.tree[switch.children[0]];
        assert_eq!(switch.choice.get(), Some(Some(switch.children[0])));
        assert_eq!(group.english.get(), Some(true));
    }
}
