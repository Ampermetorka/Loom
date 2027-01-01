use super::exprs::{condition_text, location_of};
use super::{
    Codegen, PRELUDE_BASE, Scope, branches::visit_children, error, lint::edit_distance, modifiers::COLOR_MODIFIERS,
};
use crate::syntax::{ArgValue, Expr, Location, LoomType, Modifier};
use crate::{BinaryOp, PropKey, TimerKind, UnaryOp, Value, parse_double};

#[derive(Clone, Copy)]
enum Usage {
    Animation,
    Curve,
    Keyframe,
    Weight,
    SymbolWeight,
    Alignment,
    Cursor,
    Blend,
    Truncation,
    Design,
    Transition,
    Justify,
    ContentMode,
    Direction,
}

const CONTENT_MODES: &[&str] = &["fit", "fill", "stretch", "center"];
const TIMINGS: &[&str] = &["linear", "easeIn", "easeOut", "easeInOut", "default"];
const CURVES: &[&str] =
    &["linear", "easeIn", "easeOut", "easeInOut", "default", "spring", "smooth", "bouncy", "snappy", "interactive"];
pub(crate) const WEIGHTS: &[&str] =
    &["ultraLight", "thin", "light", "regular", "medium", "semibold", "bold", "heavy", "black"];
pub(crate) const ALIGNMENTS: &[&str] = &["leading", "center", "trailing", "natural"];
const JUSTIFICATIONS: &[&str] = &["start", "center", "end", "spaceBetween"];
const DIRECTIONS: &[&str] = &["leftToRight", "rightToLeft", "automatic"];
pub(crate) const CURSORS: &[&str] = &[
    "arrow",
    "pointingHand",
    "iBeam",
    "iBeamVertical",
    "crosshair",
    "openHand",
    "closedHand",
    "resizeLeftRight",
    "resizeUpDown",
    "resizeLeft",
    "resizeRight",
    "resizeUp",
    "resizeDown",
    "operationNotAllowed",
    "dragCopy",
    "dragLink",
    "contextualMenu",
];
pub(crate) const BLEND_MODES: &[&str] = &[
    "multiply",
    "screen",
    "overlay",
    "darken",
    "lighten",
    "colorDodge",
    "colorBurn",
    "softLight",
    "hardLight",
    "difference",
    "exclusion",
    "hue",
    "saturation",
    "color",
    "luminosity",
    "linearBurn",
    "linearDodge",
    "plusL",
    "subtract",
    "divide",
    "sourceOut",
    "destinationOut",
    "copy",
];
pub(crate) const TRUNCATIONS: &[&str] = &["tail", "middle", "head", "balance", "clip"];
pub(crate) const FONT_DESIGNS: &[&str] = &["default", "rounded", "serif", "monospaced", "app"];

const CURVE_OPTIONS: &[&str] = &[
    "value",
    "duration",
    "curve",
    "delay",
    "spring",
    "response",
    "bounce",
    "mass",
    "stiffness",
    "damping",
    "springDuration",
];

const TRANSITIONS: &[&str] = &[
    "fade",
    "pop",
    "scale",
    "bounce",
    "slide",
    "slideLeading",
    "slideLeft",
    "slideRight",
    "slideTop",
    "slideBottom",
    "grow",
    "shrink",
    "springGrow",
    "springShrink",
    "softGrow",
    "softShrink",
    "none",
];

fn bezier(text: &str) -> bool {
    let Some((name, rest)) = text.split_once('(') else { return false };
    if !name.eq_ignore_ascii_case("cubicBezier") && !name.eq_ignore_ascii_case("cubic-bezier") {
        return false;
    }
    let Some(args) = rest.strip_suffix(')') else { return false };
    let mut numbers = args.split(',').filter(|s| !s.is_empty());
    (0..4).all(|_| numbers.next().and_then(|s| parse_double(s.trim())).is_some_and(f64::is_finite))
        && numbers.next().is_none()
}

pub(super) fn advice(text: &str, names: &[&str]) -> String {
    let alias = match text {
        "left" => Some("leading"),
        "right" => Some("trailing"),
        "300" => Some("light"),
        "400" => Some("regular"),
        "500" => Some("medium"),
        "600" => Some("semibold"),
        "700" => Some("bold"),
        "800" => Some("heavy"),
        "900" => Some("black"),
        _ => None,
    };
    if let Some(other) = alias.filter(|s| names.contains(s)) {
        return format!(" (did you mean {other}?)");
    }
    let lower = text.to_lowercase();
    let count = lower.chars().count();
    if count <= 32
        && let Some((distance, name)) =
            names.iter().map(|n| (edit_distance(&lower, &n.to_lowercase()), n)).min_by_key(|x| x.0)
        && distance <= 2.max(count / 3)
        && distance < name.len()
    {
        return format!(" (did you mean {name}?)");
    }
    format!("; it knows {}", names.join(", "))
}

impl Usage {
    fn unknown(self, text: &str) -> Option<String> {
        let (names, others, what): (_, &[&str], _) = match self {
            Self::Cursor => (
                CURSORS,
                &[
                    "pointer",
                    "hand",
                    "text",
                    "ibeam",
                    "ew",
                    "resizeHorizontal",
                    "resizeVertical",
                    "resizeNorthWestSouthEast",
                    "resizeNorthEastSouthWest",
                    "disappearingItem",
                    "default",
                    "none",
                ],
                ("cursor", "shows the arrow"),
            ),
            Self::Blend => (
                BLEND_MODES,
                &["plusD", "sourceAtop", "sourceIn", "sourceOver", "normal", "none"],
                ("blend mode", "draws without blending"),
            ),
            Self::Truncation => (TRUNCATIONS, &["start", "end"], ("truncation", "cuts the end of the line")),
            Self::Design => (FONT_DESIGNS, &["mono", "none"], ("font design", "keeps the inherited one")),
            _ => return None,
        };
        let known = |name: &str| names.contains(&name) || others.contains(&name);
        let filter = matches!(self, Self::Blend)
            && text.strip_suffix("BlendMode").is_some_and(|mode| {
                names.contains(&mode) && !matches!(mode, "plusL" | "sourceOut" | "destinationOut" | "copy")
            });
        if known(text) || filter || parse_double(text).is_some() {
            return None;
        }
        let (noun, effect) = what;
        Some(format!("doesn't know the {noun} \"{text}\" and {effect}{}", advice(text, names)))
    }

    fn unknown_transition(text: &str) -> Option<String> {
        let others = [
            "opacity",
            "softGrowHold",
            "nativeSoftGrow",
            "nativeSoftShrink",
            "slideLeftFade",
            "slideRightFade",
            "slideTopFade",
            "slideBottomFade",
        ];
        let name = text.split('|').map(|side| side.split(['+', '/', '@']).next().unwrap_or_default()).find(|name| {
            !(name.is_empty() || TRANSITIONS.contains(name) || others.contains(name) || parse_double(name).is_some())
        })?;
        Some(format!("doesn't know the name \"{name}\" and only fades{}", advice(name, TRANSITIONS)))
    }

    fn problem(self, text: &str) -> Option<String> {
        if text.is_empty() {
            return None;
        }
        match self {
            Self::Weight | Self::SymbolWeight if WEIGHTS.contains(&text) => None,
            Self::SymbolWeight => Some(format!(
                "doesn't know the weight \"{text}\" and draws the regular weight{}",
                advice(text, WEIGHTS)
            )),
            Self::Weight if text == "italic" => Some(
                "doesn't know the weight \"italic\" and shows regular text; write Text { Span(text).italic() }".into(),
            ),
            Self::Weight => {
                Some(format!("doesn't know the weight \"{text}\" and shows regular text{}", advice(text, WEIGHTS)))
            }
            Self::Alignment
                if matches!(
                    text,
                    "natural"
                        | "leading"
                        | "top"
                        | "start"
                        | "center"
                        | "middle"
                        | "trailing"
                        | "bottom"
                        | "end"
                        | "stretch"
                        | "fill"
                ) =>
            {
                None
            }
            Self::Alignment => Some(format!(
                "doesn't know the alignment \"{text}\" and aligns to the leading edge{}",
                advice(text, ALIGNMENTS)
            )),
            Self::Animation if text == "none" => None,
            Self::Animation | Self::Curve if CURVES.contains(&text) || parse_double(text).is_some() || bezier(text) => {
                None
            }
            Self::Animation => {
                Some(format!("doesn't know the curve \"{text}\", so nothing animates{}", advice(text, CURVES)))
            }
            Self::Curve => {
                Some(format!("doesn't know the curve \"{text}\" and runs with \"default\"{}", advice(text, CURVES)))
            }
            Self::Keyframe if TIMINGS.contains(&text) || bezier(text) => None,
            Self::Keyframe => {
                Some(format!("doesn't know the curve \"{text}\" and runs with \"linear\"{}", advice(text, TIMINGS)))
            }
            Self::Justify
                if matches!(
                    text,
                    "start" | "center" | "end" | "spaceBetween" | "top" | "leading" | "middle" | "bottom" | "trailing"
                ) =>
            {
                None
            }
            Self::Justify => Some(format!(
                "doesn't know the justification \"{text}\" and centres the content{}",
                advice(text, JUSTIFICATIONS)
            )),
            Self::Direction if matches!(text, "leftToRight" | "ltr" | "rightToLeft" | "rtl" | "automatic") => None,
            Self::Direction => Some(format!(
                "doesn't know the direction \"{text}\" and takes it as automatic{}",
                advice(text, DIRECTIONS)
            )),
            Self::Cursor | Self::Blend | Self::Truncation | Self::Design => self.unknown(text),
            Self::Transition => Self::unknown_transition(text),
            Self::ContentMode
                if matches!(text, "fit" | "aspect" | "fill" | "aspectFill" | "stretch" | "resize" | "center" | "original")
                    || ["slice", "nine", "viewport"].iter().any(|prefix| text.starts_with(prefix)) =>
            {
                None
            }
            Self::ContentMode => {
                let hint = match text {
                    "cover" => " (did you mean fill?)".into(),
                    "contain" => " (did you mean fit?)".into(),
                    _ => advice(text, CONTENT_MODES),
                };
                Some(format!("doesn't know the mode \"{text}\" and fits the content, as \"fit\" does{hint}"))
            }
        }
    }
}

fn leaves(expr: &Expr, visitor: &mut impl FnMut(&Expr)) {
    match expr {
        Expr::Ternary(_, a, b) | Expr::Binary(BinaryOp::Coalesce, a, b) => {
            leaves(a, visitor);
            leaves(b, visitor);
        }
        Expr::EnumCase(_) | Expr::Literal(_) | Expr::List(_) | Expr::Record(_) => visitor(expr),
        _ => {}
    }
}

impl Codegen<'_> {
    pub(super) fn lint_repeated_condition<'a>(&mut self, first: &Expr, rest: impl Iterator<Item = &'a Expr>, scope: &Scope) {
        let Some(wanted) = condition_text(first) else {
            return;
        };
        for later in rest {
            if condition_text(later).as_ref() == Some(&wanted) {
                if let Some(at) = location_of(later) {
                    let message = "an if above already has this condition, so this branch never runs; change the condition or remove the branch".to_owned();
                    self.push_input(message, at, scope, false, Some("bad-constant"));
                }
                return;
            }
        }
    }

    pub(super) fn push_input(&mut self, message: String, loc: Location, scope: &Scope, strict: bool, lint: Option<&'static str>) {
        if !self.lints {
            return;
        }
        let imported = self.imported_file(scope);
        if loc.offset >= PRELUDE_BASE && imported.is_none() {
            return;
        }
        if self.linted_input.insert((scope.module(), loc.offset, message.clone())) {
            let mut warning = error(message, Some(loc));
            warning.file = imported;
            warning.strict = strict;
            self.warnings.push(if let Some(lint) = lint { warning.linted(lint) } else { warning });
        }
    }

    pub(super) fn lint_repeated<'a>(
        &mut self,
        call: impl std::fmt::Display,
        sets: &mut Vec<(PropKey, Option<&'a str>)>,
        key: PropKey,
        label: Option<&'a str>,
        scope: &Scope,
        loc: Location,
    ) {
        let earlier = sets.iter().find(|(set, _)| *set == key).map(|&(_, earlier)| earlier);
        if self.lints
            && let Some(written) = earlier.and_then(|earlier| label.or(earlier))
        {
            let message = format!("{call} sets {written} twice, so only one of the two arguments takes effect");
            self.report_input(message, loc, scope, true);
        }
        sets.push((key, label));
    }

    pub(super) fn report_input(&mut self, message: String, loc: Location, scope: &Scope, strict: bool) {
        self.push_input(message, loc, scope, strict, None);
    }

    fn lint_constant(
        &mut self,
        usage: Usage,
        expr: &Expr,
        subject: impl std::fmt::Display + Copy,
        scope: &Scope,
        loc: Location,
    ) {
        leaves(expr, &mut |leaf| {
            let problem = match leaf {
                Expr::EnumCase(s) => usage.problem(s),
                Expr::Literal(Value::String(s)) => usage.problem(s),
                Expr::Literal(Value::Int(n)) => usage.problem(&n.to_string()),
                _ => None,
            };
            if let Some(problem) = problem {
                self.push_input(format!("{subject} {problem}"), loc, scope, false, Some("bad-constant"));
            }
        });
    }

    pub(super) fn lint_curve(
        &mut self,
        key: PropKey,
        label: &str,
        expr: &Expr,
        name: &str,
        scope: &Scope,
        loc: Location,
    ) {
        let usage = match key {
            PropKey::Animation | PropKey::ColorAnimation if matches!(label, "curve" | "value") => Usage::Curve,
            PropKey::Keyframes if label == "curve" || label.ends_with("Curve") && label != "maskCurve" => {
                Usage::Keyframe
            }
            _ => return,
        };
        if matches!(usage, Usage::Curve) {
            leaves(expr, &mut |leaf| self.lint_curve_options(leaf, scope, loc));
        }
        self.lint_constant(usage, expr, format_args!(".{name}"), scope, loc);
    }

    pub(super) fn lint_opacity(&mut self, m: &Modifier, scope: &Scope) {
        let colored = matches!(m.name.as_str(), "shadow" | "gradient") || COLOR_MODIFIERS.contains(&m.name.as_str());
        let mut found = Vec::new();
        for (i, a) in m.args.iter().enumerate() {
            let ArgValue::Expr(e) = &a.value else { continue };
            let opacity = match a.label.as_deref() {
                Some("opacity" | "alpha" | "shadowOpacity") => true,
                None | Some("value") => i == 0 && matches!(m.name.as_str(), "opacity" | "pressOpacity"),
                _ => false,
            };
            large_opacities(e, opacity, colored, &mut found);
        }
        for n in found {
            let percent = (10. ..=100.).contains(&n) && n.fract() == 0.;
            let hint = if percent { format!("; write {}", n / 100.) } else { String::new() };
            let message = format!(".{} takes an opacity from 0 to 1, so {n} counts as 1, which is fully opaque{hint}", m.name);
            self.push_input(message, m.loc, scope, false, Some("bad-constant"));
        }
    }

    pub(super) fn lint_value(
        &mut self,
        key: PropKey,
        expr: &Expr,
        subject: impl std::fmt::Display + Copy,
        scope: &Scope,
        loc: Location,
    ) {
        if !self.lints {
            return;
        }
        let usage = match key {
            PropKey::FontWeight => Some(Usage::Weight),
            PropKey::Symbol => Some(Usage::SymbolWeight),
            PropKey::TextAlign => Some(Usage::Alignment),
            PropKey::Animation | PropKey::ColorAnimation => Some(Usage::Animation),
            PropKey::Cursor => Some(Usage::Cursor),
            PropKey::Blend => Some(Usage::Blend),
            PropKey::Truncation => Some(Usage::Truncation),
            PropKey::FontDesign => Some(Usage::Design),
            PropKey::Transition => Some(Usage::Transition),
            PropKey::Justify => Some(Usage::Justify),
            PropKey::ContentMode => Some(Usage::ContentMode),
            PropKey::LayoutDirection => Some(Usage::Direction),
            _ => None,
        };
        if let Some(usage) = usage {
            self.lint_constant(usage, expr, subject, scope, loc);
        }
        if matches!(key, PropKey::Animation | PropKey::ColorAnimation) {
            leaves(expr, &mut |leaf| self.lint_curve_options(leaf, scope, loc));
        }
        leaves(expr, &mut |leaf| {
            if let Some(problem) = value_problem(key, leaf, subject) {
                self.report_input(problem, loc, scope, true);
            }
        });
    }

    pub(super) fn lint_empty_range(&mut self, args: &[Expr], scope: &Scope, loc: Location) {
        let whole = |expr: &Expr| match expr {
            Expr::Literal(Value::Int(n)) => Some(*n),
            Expr::Unary(UnaryOp::Neg, operand) => match &**operand {
                Expr::Literal(Value::Int(n)) => n.checked_neg(),
                _ => None,
            },
            _ => None,
        };
        let written = match args {
            [end] => whole(end).filter(|&end| end < 0).map(|end| format!("range({end})")),
            [start, end] => whole(start).zip(whole(end)).filter(|(start, end)| start > end).map(|(start, end)| format!("range({start}, {end})")),
            _ => None,
        };
        if let Some(written) = written {
            let message = format!("{written} is always empty, because a range counts up and stops before its end");
            self.push_input(message, loc, scope, false, Some("bad-constant"));
        }
    }

    fn lint_curve_options(&mut self, curve: &Expr, scope: &Scope, loc: Location) {
        let Expr::Record(fields) = curve else { return };
        let Some((_, Expr::Literal(crate::Value::String(case)))) = fields.iter().find(|(key, _)| key == "case") else {
            return;
        };
        if !CURVES.contains(&&**case) {
            return;
        }
        for (label, _) in fields.iter().filter(|(key, _)| key != "case" && !key.starts_with('_')) {
            self.check_option(label, &format!(".{case}"), CURVE_OPTIONS, "animation", loc, scope);
        }
    }

    pub(super) fn is_loose(&self, expr: &Expr, scope: &Scope) -> bool {
        let mut found = match expr {
            Expr::Ident(name, _) | Expr::Binding(name, _) => scope.is_loose(name),
            Expr::Call(name, ..) => crate::ops::method_owner(name).is_some_and(|owner| scope.is_loose(owner)),
            _ => false,
        };
        visit_children(expr, |child| found = found || self.is_loose(child, scope));
        found
    }

    pub(super) fn lint_timer(
        &mut self,
        kind: TimerKind,
        key: Option<&Expr>,
        delay: &Expr,
        scope: &Scope,
        loc: Location,
    ) {
        if !self.lints {
            return;
        }
        let name = match kind {
            TimerKind::After => "after",
            TimerKind::Every => "every",
            TimerKind::Debounce => "debounce",
            TimerKind::Throttle => "throttle",
        };
        let number = |expr: &Expr| match expr {
            Expr::Literal(Value::Int(n)) => Some(*n as f64),
            Expr::Literal(Value::Double(n)) => Some(*n),
            _ => None,
        };
        let seconds = match delay {
            Expr::Unary(UnaryOp::Neg, operand) => number(operand).map(|n| -n),
            _ => number(delay),
        };
        let limit = if self.trust == crate::Trust::App { 3600.0 } else { 300.0 };
        if let Some(n) = seconds.filter(|n| !(0.0..=limit).contains(n)) {
            let problem = format!("{name} takes 0 to {limit} seconds, so with {n} its block never runs");
            self.report_input(problem, loc, scope, true);
        }
        leaves(delay, &mut |leaf| {
            let shown = match leaf {
                Expr::EnumCase(case) => format!(".{case}"),
                Expr::Literal(Value::String(s)) if !parse_double(s).is_some_and(f64::is_finite) => format!("\"{s}\""),
                Expr::List(_) | Expr::Record(_) => "this value".to_owned(),
                _ => return,
            };
            let problem = format!("{name} needs a number of seconds, so with {shown} its block never runs");
            self.report_input(problem, loc, scope, true);
        });
        let Some(key) = key.filter(|key| matches!(key, Expr::Literal(_)) || !scope.has_params() && !self.is_loose(key, scope)) else { return };
        let ty = self.type_of(key, scope, 0);
        let is_text = match ty.unwrapped() {
            LoomType::Named(name) => !matches!(name.as_str(), "int" | "double" | "number" | "bool" | "record"),
            LoomType::List(_) | LoomType::Dictionary(..) => false,
            _ => true,
        };
        if !is_text {
            let problem = format!("{name} needs a text key, so with a key of type {ty} its block never runs");
            self.report_input(problem, loc, scope, true);
        }
    }
}

fn large_opacities(e: &Expr, opacity: bool, colored: bool, found: &mut Vec<f64>) {
    let number = |e: &Expr| match e {
        Expr::Literal(Value::Int(n)) => Some(*n as f64),
        Expr::Literal(Value::Double(n)) => Some(*n),
        _ => None,
    };
    if opacity && let Some(n) = number(e).filter(|n| *n > 1.) {
        found.push(n);
    }
    match e {
        Expr::Literal(Value::String(s)) if colored && crate::color::ColorRef::parse(s).is_some() => {
            let above = |tail: &str| {
                let tail = tail.strip_prefix('=').unwrap_or(tail);
                parse_double(tail.split(['|', '+', '*', '~', ',', ')']).next()?).filter(|n| *n > 1.)
            };
            found.extend(s.split('@').skip(1).filter_map(above));
        }
        Expr::Ternary(_, a, b) | Expr::Binary(BinaryOp::Coalesce, a, b) => {
            large_opacities(a, opacity, colored, found);
            large_opacities(b, opacity, colored, found);
        }
        Expr::List(items) => items.iter().for_each(|item| large_opacities(item, opacity, colored, found)),
        Expr::Call(name, args, _) if name == "color" => {
            for (i, a) in args.iter().enumerate() {
                large_opacities(a, i > 0, true, found);
            }
        }
        _ => {}
    }
}

fn value_problem(key: PropKey, expr: &Expr, subject: impl std::fmt::Display + Copy) -> Option<String> {
    use PropKey::*;
    let word = match expr {
        Expr::EnumCase(name) => Some(name.as_str()),
        Expr::Literal(crate::Value::String(s)) => Some(&**s),
        Expr::Record(_) | Expr::List(_) => None,
        _ => return None,
    };
    let shown = || match expr {
        Expr::EnumCase(name) => format!(".{name}"),
        Expr::Literal(crate::Value::String(s)) => format!("\"{s}\""),
        Expr::Record(fields)
            if let Some((_, Expr::Literal(crate::Value::String(s)))) = fields.iter().find(|(key, _)| key == "case") =>
        {
            format!(".{s}(…)")
        }
        _ => "this value".to_owned(),
    };
    match key {
        Font | Transition if word.is_none() => {
            let example = if key == Font {
                "a style such as .title, or size: and weight: as in .font(size: 14, weight: .bold)"
            } else {
                "a name such as .fade or .slide"
            };
            Some(format!("{subject} takes {example}, so {} has no effect", shown()))
        }
        Spacing | Padding | PaddingH | PaddingV | PaddingTop | PaddingBottom | PaddingLeading | PaddingTrailing
        | Margin | MarginH | MarginV | MarginTop | MarginBottom | MarginLeading | MarginTrailing | CornerRadius
        | BorderWidth | Opacity | Shadow | RowSpacing | MinCellWidth | CellHeight | OffsetX | OffsetY | Scale
        | ScaleX | ScaleY | Rotation | Aspect | Priority | PressScale | PressOpacity | Blur | ZIndex | LineHeight
        | LineHeightPoints | FirstLineIndent | Kerning | FontSize | LineLimit => {
            if word.and_then(parse_double).is_some_and(f64::is_finite) {
                return None;
            }
            let mut message = format!("{subject} needs a number, so {} has no effect", shown());
            if matches!(key, Padding | Margin)
                && let Some(side @ ("horizontal" | "vertical" | "top" | "bottom" | "leading" | "trailing")) = word
            {
                message += &format!("; write {subject}({side}: 16)");
            }
            Some(message)
        }
        Width | Height | MinWidth | MaxWidth | MinHeight | MaxHeight => {
            let percent = matches!(key, Width | Height);
            if word.is_some_and(|w| {
                matches!(w, "infinity" | "inf" | "fill") || parse_double(w).is_some() || percent && w.ends_with('%')
            }) {
                return None;
            }
            let hint = if percent { " or a percentage such as \"50%\"" } else { "" };
            Some(format!("{subject} needs a number or .infinity{hint}, so {} has no effect", shown()))
        }
        Align | AlignSelf => {
            let text = word?.to_lowercase();
            if text.is_empty()
                || [
                    "leading", "trailing", "top", "bottom", "center", "middle", "start", "end", "left", "right",
                    "stretch", "fill", "baseline",
                ]
                .iter()
                .any(|w| text.contains(w))
            {
                return None;
            }
            Some(format!(
                "{subject} needs an alignment such as .leading, .center or .topTrailing, so {} centres the content",
                shown()
            ))
        }
        _ => None,
    }
}
