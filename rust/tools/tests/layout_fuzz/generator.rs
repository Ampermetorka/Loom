pub(super) const WORDS: [&str; 9] = [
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

use crate::dice::Dice;

impl Dice {
    fn pick<T: Copy>(&mut self, values: &[T]) -> T {
        values[self.next(values.len())]
    }
}

fn block(head: &str, children: &[String], modifiers: &str) -> String {
    format!("{head} {{\n{}\n}}{modifiers}", children.join("\n"))
}

fn arguments(values: &[&str]) -> String {
    values
        .iter()
        .copied()
        .filter(|value| !value.is_empty())
        .collect::<Vec<_>>()
        .join(", ")
}

struct Source {
    dice: Dice,
    wide: bool,
    nodes: usize,
}

impl Source {
    fn number(&mut self) -> String {
        if self.dice.next(3) == 0 {
            self.dice.pick(&[0, 4, 8, 12, 30, 60, 120]).to_string()
        } else {
            format!("n{}", self.dice.next(6))
        }
    }

    fn flag(&mut self) -> String {
        format!("b{}", self.dice.next(4))
    }

    fn modifiers(&mut self, text: bool) -> String {
        let mut seen = 0u32;
        let mut out = String::new();
        for _ in 0..self.dice.next(4) {
            let roll = self.dice.next(if self.wide { 30 } else { 17 });
            let group = match roll {
                1 | 12 => 0,
                14 => 2,
                13 => 4,
                _ => roll,
            };
            if seen & (1 << group) != 0 {
                continue;
            }
            seen |= 1 << group;
            let modifier = match roll {
                0 => format!(".padding({})", self.number()),
                1 => format!(".padding(h: {}, v: {})", self.number(), self.number()),
                2 => format!(".frame(width: {})", self.number()),
                3 => format!(".frame(height: {})", self.number()),
                4 => format!(
                    ".frame(maxWidth: {} ? .infinity : {})",
                    self.flag(),
                    self.number()
                ),
                5 => format!(
                    ".frame(maxHeight: {} ? .infinity : {})",
                    self.flag(),
                    self.number()
                ),
                6 => format!(".frame(minWidth: {})", self.number()),
                7 => format!(".font(size: {} ? 18 : 12)", self.flag()),
                8 => format!(".grow({} ? 1 : 0)", self.flag()),
                9 => format!(".priority({})", self.number()),
                10 => format!(".hidden({})", self.flag()),
                11 => format!(
                    ".alignSelf({})",
                    self.dice
                        .pick(&[".leading", ".trailing", ".center", ".topLeading"])
                ),
                12 if text => format!(".lineLimit({})", self.dice.next(3)),
                12 => ".padding(2)".into(),
                13 => ".frame(maxWidth: .infinity)".into(),
                14 => format!(
                    ".frame(width: {} ? \"50%\" : {})",
                    self.flag(),
                    self.number()
                ),
                15 => format!(".margin({})", self.number()),
                16 => format!(".background({} ? .red : .blue)", self.flag()),
                17 => format!(".frame(minHeight: {})", self.number()),
                18 => format!(".aspect({} ? 1 : 2.5)", self.flag()),
                19 => format!(
                    ".frame(height: {} ? \"50%\" : {})",
                    self.flag(),
                    self.number()
                ),
                20 => format!(".margin(top: {}, leading: -4)", self.number()),
                21 => format!(".alignsOverflow({})", self.flag()),
                22 => format!(
                    ".justify({} ? {:?} : {:?})",
                    self.flag(),
                    self.dice.pick(&["center", "end"]),
                    self.dice.pick(&["spaceBetween", "start"])
                ),
                23 => format!(
                    ".pixelCenter({})",
                    self.dice.pick(&["", "\"round\"", "\"shares\""])
                ),
                24 => ".ceilShares()".into(),
                25 => format!(".grow({})", self.number()),
                26 => format!(".spacing({})", self.number()),
                27 => ".pixelSnap(false)".into(),
                28 => format!(".frame(maxWidth: {})", self.number()),
                29 => ".fillHeight()".into(),
                _ => unreachable!(),
            };
            out.push_str(&modifier);
        }
        out
    }

    fn text(&mut self) -> String {
        let value = match self.dice.next(4) {
            0 => format!("{:?}", self.dice.pick(&WORDS)),
            1 => format!(r#""\(s{}) end""#, self.dice.next(5)),
            _ => format!("s{}", self.dice.next(5)),
        };
        format!("Text({value}){}", self.modifiers(true))
    }

    fn leaf(&mut self) -> String {
        self.nodes += 1;
        let head = match self.dice.next(if self.wide { 14 } else { 9 }) {
            0 if self.dice.next(3) == 0 => {
                return format!("Spacer().frame(height: {})", self.number());
            }
            0 => return "Spacer()".into(),
            1 => "Circle()",
            2 => return "Divider()".into(),
            3 => "Rect()",
            9 => "Toggle(isOn: $b0)",
            10 => r#"Image("icon")"#,
            11 => "Progress(0.5)",
            _ => return self.text(),
        };
        format!("{head}{}", self.modifiers(false))
    }

    fn children(&mut self, depth: usize) -> Vec<String> {
        (0..=self.dice.next(4))
            .map(|_| self.node(depth + 1))
            .collect()
    }

    fn node(&mut self, depth: usize) -> String {
        if depth >= 6 || self.nodes >= 70 || self.dice.next(10) < 3 {
            return self.leaf();
        }
        self.nodes += 1;
        let spacing = if self.dice.next(2) == 0 {
            String::new()
        } else {
            format!("spacing: {}", self.number())
        };
        let roll = self.dice.next(if self.wide { 19 } else { 12 });
        let head = match roll {
            0..=2 => {
                let align = self.dice.pick(&["", "align: .leading", "align: .trailing"]);
                format!("VStack({})", arguments(&[&spacing, align]))
            }
            3..=5 => {
                let align = if self.wide && self.dice.next(3) > 0 {
                    "align: .firstBaseline"
                } else {
                    self.dice.pick(&[
                        "",
                        "",
                        "align: .firstBaseline",
                        "align: .top",
                        "align: .bottom",
                    ])
                };
                format!("HStack({})", arguments(&[&spacing, align]))
            }
            6..=7 => format!(
                "ZStack({})",
                self.dice
                    .pick(&["", "align: .topLeading", "align: .bottomTrailing"])
            ),
            8 => "ViewThatFits".into(),
            9 => {
                let head = format!("if {}", self.flag());
                return block(&head, &self.children(depth), "")
                    + &block(" else", &self.children(depth), "");
            }
            10 => {
                let head = format!("for i in range(c{})", self.dice.next(2));
                return block(&head, &self.children(depth), "");
            }
            11 if depth < 3 => {
                return block(
                    "ScrollView",
                    &[self.node(depth + 1)],
                    &self.modifiers(false),
                );
            }
            12..=13 => {
                let columns = self.dice.pick(&["1", "2", "3", "c0 + 1", "b1 ? 2 : 3"]);
                format!("Grid({})", arguments(&[columns, &spacing]))
            }
            14..=15 => format!("Wrap({spacing})"),
            16 => return block("Group", &self.children(depth), ""),
            17 if depth < 3 => {
                let modifiers = self.modifiers(false);
                return block(
                    "ScrollView(.horizontal)",
                    &[self.node(depth + 1)],
                    &modifiers,
                );
            }
            18 => "Button".into(),
            _ => return self.leaf(),
        };
        if matches!(roll, 12..=15 | 18) {
            let modifiers = self.modifiers(false);
            block(&head, &self.children(depth), &modifiers)
        } else {
            block(&head, &self.children(depth), &self.modifiers(false))
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum Shape {
    Normal,
    Wide,
    Work,
}

pub(super) fn source(seed: usize, shape: Shape) -> String {
    let dice = Dice(
        0x00f0_22e5_7a11_0000_u64.wrapping_add((seed as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)),
    );
    let mut source = Source {
        dice,
        wide: matches!(shape, Shape::Wide),
        nodes: 0,
    };
    let mut body = block("VStack", &[source.node(0)], "");
    if matches!(shape, Shape::Work) {
        let row = block("VStack(spacing: 2)", &[body], ".padding(4)");
        let rows = block("for k in range(24)", &[row], "");
        let column = block("VStack(spacing: 6)", &["Text(s0)".into(), rows], "");
        body = block("ScrollView", &[column], "");
    }
    let state = r#"state s0 = "a"
state s1 = "two words"
state s2 = "longwordwithoutanyspaces"
state s3 = "a"
state s4 = "two words"
state n0 = 4.0
state n1 = 10.0
state n2 = 37.5
state n3 = 80.0
state n4 = 150.0
state n5 = 0.0
state b0 = false
state b1 = true
state b2 = false
state b3 = true
state c0 = 1
state c1 = 2
"#;
    format!("{state}{body}\n")
}
