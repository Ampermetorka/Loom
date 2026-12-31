use crate::{stacks::placed, view::*};
use loom_compiler::Value;
use loom_runtime::{layout::box_model::Size, layout::tree::Kind};

const WORDS: LetterKind = LetterKind { baseline: Some(|_| Some(14.)), breaks_words: true, ..PLAIN };
const TEXTS: [&str; 9] = [
    "",
    "a",
    "go",
    "short",
    "two words",
    "a few more words here",
    "one two three four five six seven eight nine ten",
    "longwordwithoutanyspaces",
    "mixed length words that wrap at narrow widths",
];
const SLOTS: [&str; 17] = ["s0", "s1", "s2", "s3", "s4", "n0", "n1", "n2", "n3", "n4", "n5", "b0", "b1", "b2", "b3", "c0", "c1"];

struct Random(u64);

impl Random {
    fn below(&mut self, bound: usize) -> usize {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as usize % bound
    }

    fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[self.below(items.len())]
    }

    fn value(&mut self, slot: &str) -> Value {
        match &slot[..1] {
            "s" => self.pick(&TEXTS).into(),
            "n" => match self.below(8) {
                0 => Value::Null,
                at => [0., 4., 10., 37.5, 80., 150., 300.][at - 1].into(),
            },
            "b" => (self.below(2) == 0).into(),
            _ => (self.below(4) as i64).into(),
        }
    }
}

struct Writer {
    random: Random,
    views: usize,
}

impl Writer {
    fn number(&mut self) -> String {
        if self.random.below(3) == 0 { self.random.pick(&["0", "4", "8", "12", "30", "60", "120"]).into() } else { format!("n{}", self.random.below(6)) }
    }

    fn flag(&mut self) -> String {
        format!("b{}", self.random.below(4))
    }

    fn modifiers(&mut self, is_text: bool) -> String {
        let (mut out, mut used) = (String::new(), vec![]);
        for _ in 0..self.random.below(4) {
            let roll = self.random.below(30);
            let kind = match roll {
                1 | 12 => 0,
                14 => 2,
                13 => 4,
                other => other,
            };
            if used.contains(&kind) {
                continue;
            }
            used.push(kind);
            let (flag, a, b) = (self.flag(), self.number(), self.number());
            out += &match roll {
                0 => format!(".padding({a})"),
                1 => format!(".padding(h: {a}, v: {b})"),
                2 => format!(".frame(width: {a})"),
                3 => format!(".frame(height: {a})"),
                4 => format!(".frame(maxWidth: {flag} ? .infinity : {a})"),
                5 => format!(".frame(maxHeight: {flag} ? .infinity : {a})"),
                6 => format!(".frame(minWidth: {a})"),
                7 => format!(".font(size: {flag} ? 18 : 12)"),
                8 => format!(".grow({flag} ? 1 : 0)"),
                9 => format!(".priority({a})"),
                10 => format!(".hidden({flag})"),
                11 => format!(".alignSelf({})", self.random.pick(&[".leading", ".trailing", ".center", ".topLeading"])),
                12 if is_text => format!(".lineLimit({})", self.random.below(3)),
                12 => ".padding(2)".into(),
                13 => ".frame(maxWidth: .infinity)".into(),
                14 => format!(".frame(width: {flag} ? \"50%\" : {a})"),
                15 => format!(".margin({a})"),
                17 => format!(".frame(minHeight: {a})"),
                18 => format!(".aspect({flag} ? 1 : 2.5)"),
                19 => format!(".frame(height: {flag} ? \"50%\" : {a})"),
                20 => format!(".margin(top: {a}, leading: -4)"),
                21 => format!(".alignsOverflow({flag})"),
                22 => format!(".justify({flag} ? \"{}\" : \"{}\")", self.random.pick(&["center", "end"]), self.random.pick(&["spaceBetween", "start"])),
                23 => format!(".pixelCenter({})", self.random.pick(&["", "\"round\"", "\"shares\""])),
                24 => ".ceilShares()".into(),
                25 => format!(".grow({a})"),
                26 => format!(".spacing({a})"),
                27 => ".pixelSnap(false)".into(),
                28 => format!(".frame(maxWidth: {a})"),
                29 => ".fillHeight()".into(),
                _ => format!(".background({flag} ? .red : .blue)"),
            };
        }
        out
    }

    fn leaf(&mut self) -> String {
        self.views += 1;
        let head: String = match self.random.below(14) {
            0 if self.random.below(3) == 0 => return format!("Spacer().frame(height: {})", self.number()),
            0 => return "Spacer()".into(),
            1 => "Circle()".into(),
            2 => return "Divider()".into(),
            3 => "Rect()".into(),
            9 => "Toggle(isOn: $b0)".into(),
            10 => "Image(\"icon\")".into(),
            11 => "Progress(0.5)".into(),
            _ => {
                let text = match self.random.below(4) {
                    0 => format!("\"{}\"", self.random.pick(&TEXTS)),
                    1 => format!("\"\\(s{}) end\"", self.random.below(5)),
                    _ => format!("s{}", self.random.below(5)),
                };
                return format!("Text({text}){}", self.modifiers(true));
            }
        };
        head + &self.modifiers(false)
    }

    fn children(&mut self, depth: usize) -> String {
        (0..=self.random.below(4)).map(|_| self.view(depth + 1) + "\n").collect()
    }

    fn view(&mut self, depth: usize) -> String {
        if depth >= 6 || self.views >= 70 || self.random.below(10) < 3 {
            return self.leaf();
        }
        self.views += 1;
        let spacing = if self.random.below(2) == 0 { String::new() } else { format!("spacing: {}", self.number()) };
        let joined = |first: &str, second: &str| [first, second].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(", ");
        let head = match self.random.below(19) {
            0..=2 => format!("VStack({})", joined(&spacing, self.random.pick(&["", "align: .leading", "align: .trailing"]))),
            3..=5 => {
                let aligned = self.random.pick(&["align: .firstBaseline", "align: .firstBaseline", "", "align: .top", "align: .bottom"]);
                format!("HStack({})", joined(&spacing, aligned))
            }
            6 | 7 => format!("ZStack({})", self.random.pick(&["", "align: .topLeading", "align: .bottomTrailing"])),
            8 => "ViewThatFits".into(),
            9 => return format!("if {} {{\n{}}} else {{\n{}}}", self.flag(), self.children(depth), self.children(depth)),
            10 => return format!("for i in range(c{}) {{\n{}}}", self.random.below(2), self.children(depth)),
            12 | 13 => format!("Grid({})", joined(self.random.pick(&["1", "2", "3", "c0 + 1", "b1 ? 2 : 3"]), &spacing)),
            14 | 15 => format!("Wrap({spacing})"),
            16 => return format!("Group {{\n{}}}", self.children(depth)),
            18 => "Button".into(),
            _ if depth >= 3 => return self.leaf(),
            roll => {
                let axis = if roll == 17 { "(.horizontal)" } else { "" };
                return format!("ScrollView{axis} {{\n{}\n}}{}", self.view(depth + 1), self.modifiers(false));
            }
        };
        format!("{head} {{\n{}}}{}", self.children(depth), self.modifiers(false))
    }
}

fn views(seed: u64) -> String {
    let start = 0x00f0_22e5_7a11_0000_u64.wrapping_add(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
    Writer { random: Random(start), views: 0 }.view(0)
}

fn source(body: &str) -> String {
    let texts: String = (0..5).map(|at| format!("state s{at} = \"{}\"\n", TEXTS[(at * 3 + 1) % 9])).collect();
    let numbers: String = [4., 10., 37.5, 80., 150., 0.].iter().enumerate().map(|(at, number)| format!("state n{at} = {number}\n")).collect();
    let flags: String = (0..4).map(|at| format!("state b{at} = {}\n", at % 2 == 1)).collect();
    format!("{texts}{numbers}{flags}state c0 = 1\nstate c1 = 2\n{body}\n")
}

const SCREEN: Opening = Opening { size: [390., 800.], letters: WORDS, ..CHAT };

#[test]
fn random_pages_changed_step_by_step_stand_as_new_pages() {
    for seed in 0..40 {
        let source = source(&format!("VStack {{\n{}\n}}", views(seed)));
        let mut random = Random(0x9a6e_0000_1234_5678_u64.wrapping_add(seed));
        let mut view = View::new(&source, &[], SCREEN);
        let mut state: Vec<(&str, Value)> = vec![];
        for step in 0..30 {
            if random.below(6) == 0 {
                view.size = [random.pick(&[90., 150., 233.5, 390.]), random.pick(&[260., 500., 800.])];
            }
            let name = random.pick(&SLOTS);
            let value = random.value(name);
            state.retain(|(known, _)| *known != name);
            state.push((name, value.clone()));
            view.change(name, value);
            assert!(placed(&view) == placed(&View::new(&source, &state, Opening { size: view.size, ..SCREEN })), "{seed} {step} {name}\n{source}");
        }
    }
}

#[test]
fn a_pass_may_measure_more_when_a_page_has_more_views_and_is_exact_after_a_short_one() {
    let (mut beyond, mut approximate) = (0, 0);
    for seed in 0..120 {
        let source = format!(
            "state extra = false\n{}",
            source(&format!("VStack {{\n{}\nText(extra ? \"some words\" : \"\").frame(width: 40, height: 20)\n}}", views(seed)))
        );
        let exact = View::new(&source, &[], SCREEN);
        let count = exact.session().instances().len();
        let view = View::new(&source, &[], Opening { pass_limit: Some([1, 64]), ..SCREEN });
        assert!(placed(&view) == placed(&exact), "{seed}");
        beyond += usize::from(view.measures() > count);
        let mut view = View::new(&source, &[], Opening { pass_limit: Some([count / 2, 0]), ..SCREEN });
        approximate += usize::from(placed(&view) != placed(&exact));
        view.pass_limit = Some([usize::MAX, 0]);
        let changes = seed % 2 == 0;
        view.size[0] = if changes { 390. } else { 391. };
        view.change("extra", changes);
        let expected = View::new(&source, &[("extra", changes.into())], Opening { size: view.size, ..SCREEN });
        assert!(placed(&view) == placed(&expected), "{seed}");
    }
    assert!(beyond > 10 && approximate > 10, "{beyond} {approximate}");
}

#[test]
fn a_page_that_waits_out_of_view_never_changes_the_page_in_view() {
    let mut saved = 0;
    for seed in 0..24_u64 {
        for is_natural in [false, true] {
            let page = |at: u64| views(seed * 3 + at);
            let pager = format!(
                "Pager(selection: page) {{\nVStack(spacing: 4) {{\nVStack {{\n{}\n}}\n}}\nScrollView {{\nVStack {{\n{}\n}}\n}}\nVStack(spacing: 4) {{\nVStack {{\n{}\n}}\n}}\n}}",
                page(0),
                page(1),
                page(2)
            );
            let body = if is_natural { format!("ScrollView {{\nVStack(spacing: 0) {{\nText(s0)\n{pager}\n}}\n}}") } else { format!("VStack(spacing: 0) {{\nText(s0)\n{pager}.grow()\n}}") };
            let source = format!("state page = 0\n{}", source(&body));
            let opening = Opening { size: [320., 500.], ..SCREEN };
            let mut random = Random(0x9a6e_0000_1234_5678_u64.wrapping_add(seed.wrapping_mul(0x2545_f491_4f6c_dd1d)));
            let mut held = View::new(&source, &[], Opening { holds_hidden_pages: true, ..opening });
            let mut eager = View::new(&source, &[], opening);
            let mut state: Vec<(&str, Value)> = vec![];
            for step in 0..24 {
                match random.below(12) {
                    0 | 1 => {
                        let size = [random.pick(&[90., 150., 233.5, 320., 500.]), random.pick(&[260., 500., 800.])];
                        (held.size, eager.size) = (size, size);
                    }
                    roll => {
                        let name = if roll < 5 { "page" } else { random.pick(&SLOTS) };
                        let value: Value = if roll < 5 { (random.below(3) as i64).into() } else { random.value(name) };
                        state.retain(|(known, _)| *known != name);
                        state.push((name, value.clone()));
                        held.set(name, value.clone());
                        eager.set(name, value);
                    }
                }
                held.layout();
                eager.layout();
                let new = View::new(&source, &state, Opening { size: held.size, ..opening });
                let shown = |view: &View| {
                    let pager = view.all(Kind::HScroll).into_iter().find(|&at| view.tree().is_pager(at)).unwrap();
                    let page = view.tree().selected_child(pager).unwrap();
                    (view.frame(pager), below(view, page))
                };
                assert!(shown(&held) == shown(&new) || shown(&eager) != shown(&new), "{seed} {is_natural} {step}\n{source}");
            }
            saved += eager.measures() as i64 - held.measures() as i64;
        }
    }
    assert!(saved > 0);
}

fn below(view: &View, element: u32) -> Vec<[f64; 4]> {
    let tree = view.tree();
    if tree.style(element).has(loom_runtime::layout::style::flag::HIDDEN) {
        return vec![];
    }
    [view.frame(element)].into_iter().chain(tree.children(element).iter().flat_map(|&child| below(view, child))).collect()
}

#[test]
fn a_panel_that_opens_and_closes_measures_only_itself() {
    let source = "state open = false
on toggle() { open = !open }
VStack(align: .leading) {
    VStack(spacing: 4) {
        for i in range(0, 20) {
            Text(\"Item \\(i)\").frame(maxWidth: .infinity)
        }
    }
    .padding(12)
    .frame(width: open ? 360 : 120, height: open ? 600 : 200)
}";
    let opening = Opening { size: [400., 800.], ..SCREEN };
    let mut view = View::new(source, &[], opening);
    view.letters.asked.clear();
    let before = view.measures();
    let mut texts = 0;
    for step in 0..20 {
        view.change("open", step % 2 == 0);
        texts += std::mem::take(&mut view.letters.asked).len();
    }
    assert_eq!((view.measures() - before, texts), (60, 40));
    for open in [true, false] {
        view.change("open", open);
        assert!(placed(&view) == placed(&View::new(source, &[("open", open.into())], opening)));
    }
}

#[test]
fn typing_in_a_long_page_measures_a_few_texts() {
    let fields: String = (0..500).map(|at| format!("state field{at} = \"seed\"\n")).collect();
    let rows: String = (0..500)
        .map(|at| {
            format!(
                "VStack(spacing: 2, align: .leading) {{
    Text(\"Label {at}\")
    VStack(align: .leading) {{
        Text(field{at}).fontSize(font).frame(maxWidth: .infinity)
        if details {{ Text(\"Details\") }}
    }}.padding(3)
}}.frame(maxWidth: .infinity)\n"
            )
        })
        .collect();
    let source = format!("{fields}state font = 13\nstate details = false\nScrollView {{ VStack(spacing: 4, align: .leading) {{\n{rows}}} }}");
    let mut view = View::new(&source, &[], Opening { size: [320., 640.], ..SCREEN });
    let names: Vec<_> = (0..500).map(|at| format!("field{at}")).collect();
    let mut state: Vec<(&str, Value)> = vec![];
    let mut random = Random(192);
    let mut texts = 0;
    for step in 0..400 {
        let name = names[random.below(500)].as_str();
        let value: Value = "word ".repeat(1 + random.below(32)).as_str().into();
        state.retain(|(known, _)| *known != name);
        state.push((name, value.clone()));
        view.letters.asked.clear();
        view.change(name, value);
        texts += view.letters.asked.len();
        if step % 10 == 9 {
            view.size[0] = if view.size[0] == 320. { 245. } else { 320. };
            view.layout();
        }
        if step % 100 == 99 {
            let is_large = step % 200 == 99;
            for (name, value) in [("font", Value::from(if is_large { 16 } else { 13 })), ("details", is_large.into())] {
                state.retain(|(known, _)| *known != name);
                state.push((name, value.clone()));
                view.set(name, value);
            }
            view.layout();
        }
        if step % 40 == 39 {
            assert!(placed(&view) == placed(&View::new(&source, &state, Opening { size: view.size, ..SCREEN })), "{step}");
        }
    }
    assert!((400..1_600).contains(&texts), "{texts}");
}

#[test]
fn a_text_is_asked_for_its_lines_only_when_its_width_is_its_own() {
    for modifier in ["", ".frame(width: 200)", ".frame(maxWidth: 200)", ".frame(maxWidth: .infinity)", ".frame(width: \"50%\")", ".margin(4)"] {
        let mut view = View::new(&format!("Text(\"short\"){modifier}"), &[], Opening { size: [0., 0.], ..SCREEN });
        view.page.invalidate_host_layout();
        view.letters.asked.clear();
        view.letters.breaks_asked = 0;
        for _ in 0..2 {
            view.page.host_element(&mut view.letters, None, Size { width: 400., height: 500. }, None, false).unwrap();
        }
        assert_eq!(view.letters.asked.len(), 1, "{modifier}");
        assert_eq!(view.letters.breaks_asked, usize::from(modifier.is_empty()), "{modifier}");
    }
}

#[test]
fn a_measured_page_forgets_only_what_changed() {
    let source = "state big = false\nstate words = \"one two three four\"\nVStack { Text(words).font(size: big ? 20 : 13) }";
    let opening = Opening { letters: LetterKind { baseline: None, ..WORDS }, ..SCREEN };
    let mut view = View::new(source, &[], opening);
    let (narrow, wide) = ([50., 900.], [300., 900.]);
    let at = |view: &mut View, size: [f64; 2]| {
        let before = view.measures();
        view.size = size;
        view.layout();
        view.measures() - before
    };
    at(&mut view, narrow);
    at(&mut view, wide);
    assert_eq!([at(&mut view, narrow), at(&mut view, wide)], [0, 0]);
    let mut state: Vec<(&str, Value)> = vec![];
    for (name, value) in [("big", Value::from(true)), ("words", "five six".into()), ("big", false.into())] {
        state.retain(|(known, _)| *known != name);
        state.push((name, value.clone()));
        view.set(name, value);
        for (turn, size) in [narrow, wide, narrow].into_iter().enumerate() {
            assert_eq!(at(&mut view, size) > 0, turn < 2, "{name} {turn}");
            assert!(placed(&view) == placed(&View::new(source, &state, Opening { size, ..opening })), "{name} {turn}");
        }
    }
    let mut view = View::new("state count = 0\nText(\"\\(count)\")", &[], SCREEN);
    for count in 1..=20 {
        view.letters.asked.clear();
        view.change("count", count);
        assert_eq!(view.letters.asked, [count.to_string()]);
    }
}
