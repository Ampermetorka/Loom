use super::{Affine, Effect, Frame, Kind, NIL, PageLayout, Pen, Scene, Scope, Shell, Shift, Step, Traversal, is_even_affine};
use crate::display::motion::FRAME;
use crate::display::theme::Rgba;
use crate::layout::style::flag;
use crate::page::row_drag::{RowCanvas, Slide, slot};
use crate::display::{LoopPart, finite::Tracks};

impl Slide {
    fn play(self, pen: &mut Pen<'_>) {
        let mut tracks = Tracks::default();
        for (path, offset) in [(5, self.from.x), (6, self.from.y)] {
            if offset != 0. {
                tracks.scalar(path, self.start, self.curve.duration, 1., |t| offset * (1. - self.curve.progress(t)));
            }
        }
        pen.play(tracks.play(LoopPart::Turn), [0.; 2]);
        pen.open(Effect::Transform(Affine::moved(0., 0.)));
    }

    fn cut(self, frame: Frame, pen: &mut Pen<'_>) {
        let cut = Tracks::cut(self.start, self.curve.duration, |t| {
            let left = 1. - self.curve.progress(t);
            [frame.x + self.from.x * left, frame.y + self.from.y * left, frame.width, frame.height]
        });
        pen.play(cut, [0.; 2]);
    }
}

struct Plate {
    color: Rgba,
    gap: Option<(u32, Rgba)>,
}

fn square(frame: Frame) -> Effect {
    Effect::Clip(Shell { frame, radii: [0.; 4], smooth: false })
}

fn moved(frame: Frame, [x, y]: [f64; 2]) -> Frame {
    Frame { x: frame.x + x, y: frame.y + y, ..frame }
}

impl PageLayout {
    fn shown_background(&self, mut e: u32) -> Option<(u32, Rgba)> {
        while e != NIL {
            if let Some(ink) = self.paints[e as usize].background.shown() {
                return Some((e, self.theme.rgba(ink)));
            }
            e = self.layout.tree.n(e).parent;
        }
        None
    }

    fn plate(&self, container: u32) -> Plate {
        let background = self.theme.token("background");
        match self.shown_background(container) {
            None => Plate { color: background, gap: None },
            Some((card, color)) => {
                let below = self.shown_background(self.layout.tree.n(card).parent);
                Plate { color, gap: Some((card, below.map_or(background, |(_, color)| color))) }
            }
        }
    }

    fn rounded_card(&self, container: u32) -> Option<Shell> {
        let tree = &self.layout.tree;
        let mut card = container;
        let mut turn = Affine::moved(0., 0.);
        loop {
            let paint = self.paints.get(card as usize)?;
            let node = tree.n(card);
            if !node.kind.transparent() {
                let offset = tree.offset(card);
                turn = turn.then(Affine::moved(-offset.x, -offset.y));
                let frame = Frame { x: 0., y: 0., ..node.frame };
                let radii = self.shell_radii(card, node.kind, paint, self.effects.get(&card).map(|e| &**e), None, frame);
                if paint.clips && radii.values.iter().any(|&radius| radius > 0.) {
                    let frame = turn.inverse()?.bounds(frame);
                    return Some(Shell { frame, radii: radii.values, smooth: radii.smooth });
                }
                turn = turn.then(Affine::moved(node.frame.x, node.frame.y));
                if let Some(pose) = self.posed(card, node.frame) {
                    turn = turn.then(pose);
                }
            }
            card = node.parent;
        }
    }
}

impl Traversal<'_> {
    pub(super) fn begin_rows(&mut self, e: u32, scope: &Scope<'_>, into: &mut Scene) -> bool {
        let Some((row, &drag)) = self.row_drag.as_deref().and_then(|row| Some((row, row.shown()?))) else { return false };
        if e == drag.container
            && drag.has_plate
            && let Some((_, color)) = self.plate(e).gap
        {
            let [x, y] = scope.origin;
            let frame = moved(drag.slot, [x + drag.gap.x, y + drag.gap.y]);
            let mut pen = Pen { element: e, instance: self.instance_of(e), unseen: false, into };
            let level = pen.level();
            if let Some(card) = self.rounded_card(e) {
                pen.open(Effect::Clip(Shell { frame: moved(card.frame, scope.origin), ..card }));
            }
            if row.hosted && let Some(slide) = row.gap.filter(|s| s.moves(drag.time())) { slide.play(&mut pen); }
            pen.put(Step::Fill { shell: Shell { frame, radii: [0.; 4], smooth: false }, color });
            pen.close(level);
        }
        e == drag.list
    }

    pub(super) fn slide_row(&mut self, row: u32, scope: &Scope<'_>, into: &mut Scene) {
        let Some(drag) = self.row_drag.as_deref() else { return };
        let Some(shown) = drag.shown() else { return };
        if row == shown.row {
            let mut canvas = RowCanvas { origin: scope.origin, ink: scope.ink, turn: Affine::moved(0., 0.), viewport: None, opacity: 1. };
            for &group in &into.open {
                let command = into.commands[group as usize];
                match command.step {
                    Step::Group { effect: Effect::Viewport(shell) | Effect::Clip(shell), .. }
                        if matches!(self.layout.tree.n(command.element).kind, Kind::Scroll | Kind::HScroll) =>
                    {
                        canvas.viewport = Some((command.element, shell, canvas.turn));
                    }
                    Step::Group { effect: Effect::Transform(turn), .. } => canvas.turn = turn.then(canvas.turn),
                    Step::Group { effect: Effect::Opacity(opacity), .. } => canvas.opacity *= opacity,
                    _ => {}
                }
            }
            if let Self::Layout(page) = self && let Some(drag) = &mut page.row_drag {
                drag.canvas = Some(canvas);
            }
            return;
        }
        let by = drag.slide(self.identity(row), shown.time());
        if by.x == 0. && by.y == 0. {
            return self.follow(row, scope, into);
        }
        let turn = Affine::moved(by.x, by.y);
        let Shift { t, is_uneven } = *scope.shift().unwrap_or(&Shift::NONE);
        let whole = turn.then(t);
        let shift = Shift { t: whole, is_uneven: is_uneven && is_even_affine(whole) };
        let mut pen = Pen { element: row, instance: self.instance_of(row), unseen: false, into };
        let level = pen.level();
        pen.open(Effect::Transform(turn));
        let rare = super::ScopeRare { shift: Some(&shift), ..scope.rare_or_empty() };
        let scope = Scope { clip: moved(scope.clip, [-by.x, -by.y]), rare: Some(&rare), ..*scope };
        self.follow(row, &scope, pen.into);
        pen.close(level);
    }

    pub(super) fn show_carried_plate(&self, row: u32, scope: &Scope<'_>, into: &mut Scene) {
        if self.row_drag.as_deref().and_then(|drag| drag.shown()).is_some_and(|drag| drag.row == row) {
            return;
        }
        let (Some(&carried), Some(container)) = (self.carried_plate(row), self.layout.tree.host(row)) else { return };
        let now = self.entrances.time;
        let slot = moved(slot(&self.layout.tree, row), scope.origin);
        let mut pen = Pen { element: row, instance: self.instance_of(row), unseen: false, into };
        let level = pen.level();
        carried.way.play(&mut pen);
        pen.open(square(slot));
        if let Some(card) = self.rounded_card(container) {
            let frame = moved(card.frame, scope.origin);
            if let Some(slide) = carried.corners.filter(|s| s.moves(now)) { slide.cut(frame, &mut pen); }
            pen.open(Effect::Clip(Shell { frame, ..card }));
        }
        pen.put(Step::Fill { shell: Shell { frame: slot, radii: [0.; 4], smooth: false }, color: self.plate(container).color });
        pen.close(level);
    }

    pub(super) fn show_dragged_row(&mut self, scope: &Scope<'_>, into: &mut Scene) {
        let Some(row) = self.row_drag.as_deref() else { return };
        let Some((&drag, RowCanvas { origin, ink, turn, viewport, opacity })) = row.shown().zip(row.canvas) else { return };
        let turn = Affine::moved(drag.at.x - drag.slot.x, drag.at.y - drag.slot.y).then(turn);
        let shift = Shift { t: turn, is_uneven: false };
        let slot = moved(drag.slot, origin);
        let plate = drag.has_plate.then(|| self.plate(drag.container));
        let card = plate.as_ref().and_then(|_| self.rounded_card(drag.container));
        let mut pen = Pen { element: drag.container, instance: self.instance_of(drag.container), unseen: false, into };
        let level = pen.level();
        if drag.moves {
            pen.again(FRAME);
        }
        if opacity != 1. {
            pen.open(Effect::Opacity(opacity));
        }
        let mut local = turn;
        if let Some((scroll, shell, outer)) = viewport && let Some(back) = outer.inverse() {
            let mut parent = Pen { element: scroll, instance: self.instance_of(scroll), unseen: false, into: pen.into };
            if outer != Affine::moved(0., 0.) {
                parent.open(Effect::Transform(outer));
                local = turn.then(back);
            }
            parent.open(Effect::Viewport(shell));
        }
        pen.open(Effect::Transform(local));
        if row.hosted && let Some(slide) = row.settling.filter(|s| s.moves(drag.time())) { slide.play(&mut pen); }
        pen.open(square(slot));
        if let Some(card) = card {
            let frame = moved(card.frame, [origin[0] + drag.corners.x, origin[1] + drag.corners.y]);
            if row.hosted && let Some(slide) = row.corners.filter(|s| s.moves(drag.time())) { slide.cut(frame, &mut pen); }
            pen.open(Effect::Clip(Shell { frame, ..card }));
        }
        if let Some(Plate { color, .. }) = plate {
            pen.put(Step::Fill { shell: Shell { frame: slot, radii: [0.; 4], smooth: false }, color });
        }
        let first = pen.into.commands.len();
        let rare = super::ScopeRare { shift: Some(&shift), ..scope.rare_or_empty() };
        let inner = Scope { clip: slot, ink, origin, rare: Some(&rare), ..*scope };
        for at in 0..self.layout.tree.children(drag.row).len() {
            let child = self.layout.tree.children(drag.row)[at];
            if !self.layout.tree.style(child).has(flag::HIDDEN) && !self.paints[child as usize].masks {
                self.follow(child, &inner, pen.into);
            }
        }
        for command in &mut pen.into.commands[first..] {
            if self.layout.tree.n(command.element).kind == Kind::Divider
                && let Step::Content(super::Op::Fill { color, .. }) | Step::Fill { color, .. } = &mut command.step
            {
                color[3] = 0.;
            }
        }
        pen.close(level);
    }
}
