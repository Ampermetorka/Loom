use loom_pixels::{
    Area, Canvas, Cap, Element, Gradient, Image, Ink, Join, Look, Outline, Pen, Place, Round, Spread, round_coverage,
};

mod program;

pub struct Log<'a>(pub &'a [f64]);

impl Log<'_> {
    fn take<const COUNT: usize>(&mut self) -> [f64; COUNT] {
        let (taken, rest) = self.0.split_first_chunk().expect("log");
        self.0 = rest;
        *taken
    }

    fn number(&mut self) -> f64 {
        self.take::<1>()[0]
    }

    fn flag(&mut self) -> bool {
        self.number() == 1.0
    }

    fn color(&mut self) -> [f32; 4] {
        self.take().map(|part: f64| part as f32)
    }

    fn area(&mut self) -> Area {
        let [left, right, top, bottom] = self.take().map(|edge: f64| edge as i64);
        Area { columns: left..right, rows: top..bottom }
    }

    fn place(&mut self) -> Place {
        let [a, b, c, d, tx, ty] = self.take();
        Place { a, b, c, d, tx, ty }
    }

    fn round(&mut self) -> Round {
        let [x, y, width, height, radius, corners, unit] = self.take();
        let corners = std::array::from_fn(|bit| corners as usize >> bit & 1 == 1);
        Round { middle: [x, y], size: [width, height], radius, corners, unit, continuous: false }
    }

    fn path(&mut self) -> Vec<Element> {
        (0..self.number() as usize)
            .map(|_| match self.number() {
                0.0 => Element::Move(self.take()),
                1.0 => Element::Line(self.take()),
                2.0 => Element::Curve(self.take(), self.take(), self.take()),
                _ => Element::Close,
            })
            .collect()
    }

    fn pen(&mut self) -> Pen {
        let [cap, join, width, miter_limit] = self.take();
        let cap = [Cap::Butt, Cap::Round, Cap::Square][cap as usize];
        Pen { width, cap, join: [Join::Miter, Join::Round, Join::Bevel][join as usize], miter_limit }
    }
}

pub fn layers(log: &mut Log, images: &[Image], canvas: Canvas) -> Vec<Canvas> {
    let mut stack = vec![canvas];
    while !log.0.is_empty() {
        let command = log.number() as usize;
        let group = if let 2..=4 = command { stack.pop() } else { None };
        let top = stack.last_mut().expect("stack");
        match (command, group) {
            (1, _) => {
                let group = top.empty();
                stack.push(group);
            }
            (2, Some(group)) => top.composite(&group, log.number() as f32),
            (3, Some(old)) => top.cross(&old, log.number() as f32),
            (4, Some(stencil)) => {
                log.number();
                top.keep_alpha(&stencil);
            }
            (5, _) => {
                let (inverse, round) = (log.place(), log.round());
                top.keep(&round_coverage(top.whole(), &inverse, &round, None));
            }
            (6, _) => {
                let (has_hole, color, area, inverse) = (log.flag(), log.color(), log.area(), log.place());
                let (outer, inner) = (log.round(), has_hole.then(|| log.round()));
                top.fill(color, &round_coverage(&area, &inverse, &outer, inner.as_ref()));
            }
            (7, _) => {
                let (is_nearest, has_tint, has_clip) = (log.flag(), log.flag(), log.flag());
                let (tint, [left, upper, _, _], area) = (log.color(), log.take(), log.area());
                let (inverse, frame, clip) = (log.place(), log.round(), has_clip.then(|| log.round()));
                let look = Look {
                    image: images[log.number() as usize],
                    corner: [left, upper],
                    size: frame.size,
                    is_nearest,
                    tint: has_tint.then_some(tint),
                };
                top.draw_image(&look, &area, &inverse, &frame, clip.as_ref());
            }
            (8, _) => {
                let spread = [Spread::Axial, Spread::Radial, Spread::Conic][log.number() as usize];
                let (size, start, end) = (log.take(), log.take(), log.take());
                let colors: Vec<[f32; 4]> = (0..log.number() as usize).map(|_| log.color()).collect();
                let places: Vec<f64> = (0..log.number() as usize).map(|_| log.number()).collect();
                let gradient = Gradient {
                    spread,
                    size,
                    start,
                    end,
                    colors: &colors,
                    places: (!places.is_empty()).then_some(&places),
                };
                let (area, inverse, round) = (log.area(), log.place(), log.round());
                top.draw_gradient(&gradient, &area, &inverse, &round);
            }
            (9, _) => {
                let (even_odd, has_fill, has_stroke, [from, to]) = (log.flag(), log.flag(), log.flag(), log.take());
                let (fill, stroke, pen, place) = (log.color(), log.color(), log.pen(), log.place());
                let (unit, path) = (log.number(), log.path());
                if has_fill {
                    top.fill_path(&path, fill, even_odd, &place, unit);
                }
                if has_stroke {
                    top.stroke_path(&path, stroke, &pen, from..to, &[], &place, unit);
                }
            }
            (command, _) => panic!("command {command}"),
        }
    }
    stack
}

pub fn ink(log: &mut Log, images: &[Image], canvas: Canvas) -> Ink {
    let [left, top, right, bottom] = log.take().map(|edge: f64| edge as i64);
    let mut ink = Ink::new(canvas, &Area { columns: left..right, rows: top..bottom });
    while !log.0.is_empty() {
        match log.number() as usize {
            10 => ink.save(),
            11 => ink.restore(),
            12 => {
                let (is_clip, color) = (log.flag(), log.color());
                let edges = log.flag().then(|| log.take());
                let (place, unit, path) = (log.place(), log.number(), log.path());
                let shape = edges.map_or(Outline::Path { elements: &path, place, unit }, Outline::Rect);
                if is_clip {
                    ink.clip(&shape);
                } else {
                    ink.fill(&shape, color);
                }
            }
            13 => {
                let (pen, color) = (log.pen(), log.color());
                let dash: Vec<f64> = (0..log.number() as usize).map(|_| log.number()).collect();
                let (place, unit, path) = (log.place(), log.number(), log.path());
                ink.stroke(&path, color, &pen, &dash, &place, unit);
            }
            14 => {
                let (frame, [left, _, _, bottom]) = (log.take(), log.take());
                let (inverse, edge) = (log.place(), log.round());
                ink.clip_mask(&images[log.number() as usize], frame, [left, bottom], &edge, &inverse);
            }
            15 => {
                let [left, top] = log.take().map(|edge: f64| edge as i64);
                ink.composite(&images[log.number() as usize], left, top);
            }
            16 => {
                let (frame, [left, upper, _, _]) = (log.take(), log.take());
                let (inverse, edge) = (log.place(), log.round());
                let image = images[log.number() as usize];
                let look = Look { image, corner: [left, upper], size: edge.size, is_nearest: false, tint: None };
                ink.draw_image(&look, frame, &inverse, &edge);
            }
            command => panic!("command {command}"),
        }
    }
    ink
}
