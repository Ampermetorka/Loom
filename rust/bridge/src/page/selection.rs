use super::{LivePage, Measurements, frame::Writer, input::*, interaction::{scalar, shown_word}};
use crate::find_text;
use loom_runtime::{
    controls::{Point, batch::{Input as Control, TimedInput}, keyboard::{COMMAND, CONTROL, SHIFT}, shown_text},
    identity::InstanceId,
    display::contains_right_to_left,
    layout::page::{ShownLetter, TextSpot},
    model::{Frame, Value},
    page::Snapshot,
    session::Input,
};
use std::ops::Range;

const GLYPHS: u32 = 10;
const SELECTABLE: u16 = 56;
const BEHIND: u32 = 0xaaaa_aaff;

const CHARACTER: u8 = 0;
const WORD: u8 = 1;
const PARAGRAPH: u8 = 2;

pub(crate) fn union<T: Ord>(a: Range<T>, b: Range<T>) -> Range<T> {
    a.start.min(b.start)..a.end.max(b.end)
}

pub(crate) fn hit(x: f64, y: f64, width: f64, height: f64) -> bool {
    x >= 0. && y >= 0. && x <= width && y <= height
}

fn hit_line(line: &Line, p: Point, top: f64, height: f64) -> bool {
    hit(p.x - line.left, p.y - top, line.width, height)
}

#[derive(PartialEq)]
struct Glyph {
    bytes: Range<usize>,
    left: f64,
    right: f64,
    backwards: bool,
}

#[derive(PartialEq)]
struct Line {
    start: usize,
    end: usize,
    end_x: f64,
    left: f64,
    width: f64,
    middle: f64,
    y: f64,
    height: f64,
    glyphs: Range<usize>,
}

impl Line {
    fn offset(&self, glyphs: &[Glyph], x: f64, under: bool) -> usize {
        let x = x - self.left;
        let distance = |g: &Glyph| (g.left - x).max(x - g.right);
        let Some(g) = glyphs[self.glyphs.clone()].iter().min_by(|a, b| distance(a).total_cmp(&distance(b))) else {
            return self.start;
        };
        if under || (x * 2. < g.left + g.right) != g.backwards {
            g.bytes.start
        } else {
            g.bytes.end
        }
    }
}

pub(super) struct Selection {
    spot: TextSpot,
    direct: bool,
    source: String,
    links: Vec<Range<usize>>,
    pub(super) identity: InstanceId,
    resources: u64,
    cached: Vec<u8>,
    lines: Vec<Line>,
    glyphs: Vec<Glyph>,
    unit: u8,
    anchor: Range<usize>,
    range: Range<usize>,
    press: Option<Point>,
    dragged: bool,
}

fn selectable(s: &Snapshot<'_, '_>, instance: u32) -> Option<(InstanceId, bool)> {
    let item = s.session.instances().get(instance as usize)?;
    let props = item.properties.slice(s.session.properties())?;
    let value = props.iter().rev().find(|p| p.key == SELECTABLE && p.action.is_none())?.value;
    let values = s.session.values();
    values.truth(value).ok()?.then(|| (item.identity, matches!(value, Value::String(id) if values.string(id).ok() == Some("all"))))
}

impl Selection {
    fn new(mut spot: TextSpot, unit: u8, direct: bool, snap: &Snapshot<'_, '_>, metrics: &Measurements) -> Option<Self> {
        let identity = snap.session.instances().get(spot.instance as usize)?.identity;
        let (source, mut links) = (spot.text.clone(), Vec::new());
        if direct && let Some((text, ranges)) = shown_words(snap, metrics, spot.instance) {
            (spot.text, links) = (text, ranges);
        }
        Some(Self {
            spot, direct, source, links, identity, resources: snap.resources, cached: Vec::new(), lines: Vec::new(), glyphs: Vec::new(),
            unit, anchor: 0..0, range: 0..0, press: None, dragged: false,
        })
    }

    fn link_range(&self, snap: &Snapshot<'_, '_>, at: usize) -> Option<Range<usize>> {
        if self.direct { self.links.iter().find(|link| link.contains(&at)).cloned() } else { self.spot.link_range(snap.session.values(), at) }
    }

    fn place(&mut self, snap: &Snapshot<'_, '_>, metrics: &Measurements) -> Option<(f64, f64)> {
        if self.direct {
            let spot = &self.spot;
            let measured = super::interaction::measured_rows(snap, metrics, spot.instance, spot.inner, &spot.text)?;
            let top = measured.rows.first()?.y;
            let last = measured.rows.last()?;
            let height = last.y + last.height - top;
            self.glyphs.clear();
            self.lines.clear();
            self.cached.clear();
            let mut characters = loom_strings::characters(&spot.text);
            let (mut byte, mut unit) = (0, 0);
            for row in measured.rows {
                while unit < row.units.start {
                    let ch = characters.next()?;
                    byte += ch.len();
                    unit += ch.encode_utf16().count();
                }
                let first = self.glyphs.len();
                let start = byte;
                let mut end_x = row.places.place(unit)?.x;
                let (mut left, mut right) = (end_x, end_x);
                while unit < row.units.end {
                    let ch = characters.next()?;
                    let from = end_x;
                    unit += ch.encode_utf16().count();
                    end_x = row.places.place(unit)?.x;
                    left = left.min(end_x);
                    right = right.max(end_x);
                    self.glyphs.push(Glyph { bytes: byte..byte + ch.len(), left: from.min(end_x), right: from.max(end_x), backwards: from > end_x });
                    byte += ch.len();
                }
                for g in &mut self.glyphs[first..] { g.left -= left; g.right -= left; }
                let [y, height] = row.band.unwrap_or([row.y, row.height]);
                self.lines.push(Line {
                    start, end: byte, end_x: end_x - left, left, width: right - left,
                    middle: row.y + row.height / 2., y, height, glyphs: first..self.glyphs.len(),
                });
            }
            return Some((top, height));
        }
        if let Some(spots) = metrics.hosted.as_ref()?.own_spots() {
            let shown = (spots.shown)(metrics.hosted.as_ref()?, self.spot.clone(), snap.session)?;
            return self.follow(&shown.letters);
        }
        let mut query = self.spot.instance.to_le_bytes().to_vec();
        metrics.hosted.as_ref()?.asker.ask_with(GLYPHS, &mut query, |answer| {
            packet(answer, |value| self.read(value))
        })
    }

    fn follow(&mut self, letters: &[ShownLetter]) -> Option<(f64, f64)> {
        self.glyphs.clear();
        self.lines.clear();
        self.cached.clear();
        let mut ends = loom_strings::characters(&self.spot.text).scan((0, 0), |(unit, byte), character| {
            *unit += character.encode_utf16().count();
            *byte += character.len();
            Some((*unit, *byte - character.len()..*byte))
        });
        for row in letters.chunk_by(|a, b| a.line == b.line) {
            let left = row.iter().map(|letter| letter.frame.x).fold(f64::INFINITY, f64::min);
            let right = row.iter().map(|letter| letter.frame.x + letter.frame.width).fold(left, f64::max);
            let first = self.glyphs.len();
            for letter in row {
                let (_, bytes) = ends.find(|(end, _)| *end == letter.units.end)?;
                let backwards = contains_right_to_left(self.spot.text.get(bytes.clone())?);
                let from = letter.frame.x - left;
                self.glyphs.push(Glyph { bytes, left: from, right: from + letter.frame.width, backwards });
            }
            let (start, last) = (self.glyphs.get(first)?.bytes.start, self.glyphs.last()?);
            let Frame { y, height, .. } = row.first()?.frame;
            self.lines.push(Line {
                start, end: last.bytes.end, end_x: if last.backwards { last.left } else { last.right }, left, width: right - left,
                middle: y + height / 2., y, height, glyphs: first..self.glyphs.len(),
            });
        }
        let (first, last) = (self.lines.first()?, self.lines.last()?);
        Some((first.y, last.y + last.height - first.y))
    }

    fn read(&mut self, value: Input<'_>) -> Option<(f64, f64)> {
        let spot = &self.spot;
        let &[height, line_height, rows] = list(value)? else { return None };
        let height = scalar(height)?;
        let top = spot.inner.y + ((spot.inner.height - height) / 2.).round().max(0.);
        let line_height = scalar(line_height)?;
        let mut lines = Vec::new();
        let mut glyphs = Vec::new();
        for &row in list(rows)? {
            let &[start, end, lead, width, mid, baseline, descent, end_x, parts] = list(row)? else { return None };
            let (start, end) = (integer(start)?, integer(end)?);
            spot.text.get(start..end)?;
            let first = glyphs.len();
            let mut next = start;
            for &part in list(parts)? {
                let &[a, b, left, right, Input::Bool(backwards)] = list(part)? else { return None };
                let bytes = integer(a)?..integer(b)?;
                if bytes.start != next || bytes.is_empty() || bytes.end > end || !spot.text.is_char_boundary(bytes.end) {
                    return None;
                }
                next = bytes.end;
                glyphs.push(Glyph { bytes, left: scalar(left)?, right: scalar(right)?, backwards });
            }
            let band = find_text::selection_band(scalar(baseline)?, line_height, scalar(descent)?, 0.);
            lines.push(Line {
                start, end, end_x: scalar(end_x)?, left: spot.inner.x + scalar(lead)?, width: scalar(width)?,
                middle: top + scalar(mid)?, y: top + band.y, height: band.height, glyphs: first..glyphs.len(),
            });
        }
        if self.lines != lines || self.glyphs != glyphs {
            self.lines = lines;
            self.glyphs = glyphs;
            self.cached.clear();
        }
        Some((top, height))
    }

    fn refresh(&mut self, snap: &Snapshot<'_, '_>, metrics: &Measurements) -> Option<()> {
        let instance = snap.layout.mounted_instance(self.identity)?;
        selectable(snap, instance)?;
        if self.direct && loom_runtime::controls::field_capture::protected_ancestor(snap.session, instance as usize) { return None }
        let mut spot = snap.layout.text_spot(snap.session, instance, Point::default()).ok()??;
        if spot.text != self.source { return None }
        spot.text.clone_from(&self.spot.text);
        if instance != self.spot.instance { self.cached.clear(); }
        if spot.inner != self.spot.inner || spot.layout != self.spot.layout || snap.resources != self.resources {
            self.spot = spot;
            self.resources = snap.resources;
            self.place(snap, metrics)?;
        }
        Some(())
    }

    fn line(&self, p: Point) -> Option<&Line> {
        let index = self.lines.windows(2).rposition(|pair| pair[0].middle + pair[1].middle <= 2. * p.y);
        self.lines.get(index.map_or(0, |i| i + 1))
    }

    fn span(&self, at: usize) -> Range<usize> {
        match self.unit {
            CHARACTER => at..at,
            WORD => shown_word(&self.spot.text, at, false).unwrap_or(at..at),
            PARAGRAPH => shown_text::paragraph(&self.spot.text, at, false),
            _ => 0..self.spot.text.len(),
        }
    }

    fn extend(&mut self, p: Point, shift: bool) {
        let Some(line) = self.line(p) else { return };
        let (anchor, reached) = if shift {
            if p.x >= line.left + line.width { return; }
            let at = line.offset(&self.glyphs, p.x, false);
            (&self.range, at..at)
        } else {
            (&self.anchor, self.span(line.offset(&self.glyphs, p.x, self.unit != CHARACTER)))
        };
        let range = union(anchor.clone(), reached);
        if self.range != range {
            self.range = range;
            self.cached.clear();
        }
    }

    fn encode(&self) -> Option<Vec<u8>> {
        let mut w = Writer(Vec::new());
        w.u32(self.spot.instance)?;
        let text = self.spot.text.get(self.range.clone())?;
        let start = self.spot.text[..self.range.start].encode_utf16().count();
        w.count(start)?;
        w.count(start + text.encode_utf16().count())?;
        w.string(text)?;
        if self.range.is_empty() {
            w.count(0)?;
            return Some(w.0);
        }
        let rects = self.rects();
        w.count(rects.len())?;
        for rect in rects { w.floats(&rect)?; }
        Some(w.0)
    }

    fn rects(&self) -> Vec<[f64; 4]> {
        let mut rects = Vec::new();
        for (i, line) in self.lines.iter().enumerate() {
            let mut spans: Vec<_> = self.glyphs[line.glyphs.clone()].iter()
                .filter(|g| self.range.contains(&g.bytes.start))
                .map(|g| g.left..g.right).collect();
            if spans.is_empty() && self.range.contains(&line.end)
                && self.lines.get(i + 1).is_some_and(|next| next.start > line.end)
            {
                spans.push(line.end_x..line.end_x);
            }
            spans.sort_by(|a, b| a.start.total_cmp(&b.start));
            spans.dedup_by(|next, last| {
                let joins = next.start - last.end < 0.01;
                if joins { last.end = last.end.max(next.end); }
                joins
            });
            for part in spans {
                rects.push([line.left + part.start, line.y, part.end - part.start, line.height]);
            }
        }
        rects
    }
}

fn shown_words(snap: &Snapshot<'_, '_>, metrics: &Measurements, instance: u32) -> Option<(String, Vec<Range<usize>>)> {
    if loom_runtime::controls::field_capture::protected_ancestor(snap.session, instance as usize) { return None }
    let mut request = Vec::new();
    super::host::append_text_measure(snap.session, instance, &mut request)?;
    let (_, text, links) = metrics.hosted.as_ref()?.asker.ask_with(super::host::SHOWN_TEXT, &mut request, |reply| packet(reply, |value| super::shown_text(list(value)?)))?;
    let byte = |unit: usize| {
        let mut units = 0;
        text.char_indices().find(|(_, c)| { units += c.len_utf16(); units > unit }).map_or(text.len(), |(at, _)| at)
    };
    let links = links.iter().map(|(units, _)| byte(units.start)..byte(units.end)).collect();
    Some((text, links))
}

pub(super) fn check(selection: &mut Option<Selection>, snap: &Snapshot<'_, '_>, metrics: &Measurements) {
    if let Some(selected) = selection && selected.refresh(snap, metrics).is_none() {
        *selection = None;
    }
}

impl LivePage {
    pub(super) fn selection_menu(&mut self) -> Option<Vec<u8>> {
        use loom_runtime::controls::edit_menu::EditCommand;
        let offered = if let Some(actions) = self.page.offered_edits().ok()? {
            actions
        } else {
            self.selected()?;
            EditCommand::EDITING.map(|item| item == EditCommand::Copy)
        };
        let mut w = Writer(Vec::new());
        w.count(offered.iter().filter(|&&allow| allow).count())?;
        let selectors = ["undo:", "redo:", "cut:", "copy:", "paste:", "delete:", "selectAll:"];
        for ((command, selector), allowed) in EditCommand::EDITING.into_iter().zip(selectors).zip(offered) {
            if !allowed { continue }
            w.byte(command.opens_group().into())?;
            w.string(&command.title(|_| None))?;
            w.string(selector)?;
        }
        Some(w.0)
    }

    pub(super) fn text_menu(&mut self, point: Point) -> Option<Vec<u8>> {
        use loom_compiler::PropKey::{OnLink, OnMenu};
        let (Some(hit), _) = self.page.menu_hits(point, None).ok()? else { return None };
        let snap = self.page.snapshot().ok()?;
        let instances = snap.session.instances();
        let acts = |at: u32, key: loom_compiler::PropKey| {
            let props = instances.get(at as usize).and_then(|item| item.properties.slice(snap.session.properties()));
            props.is_some_and(|props| props.iter().any(|p| p.key == key as u16 && p.action.is_some()))
        };
        let above = |at: &u32| instances.get(*at as usize)?.parent;
        let spot = snap.layout.text_spot(snap.session, hit.instance, hit.point).ok()??;
        let identity = instances.get(hit.instance as usize)?.identity;
        let is_selectable = selectable(&snap, hit.instance).is_some();
        let target = match self.metrics.text_hit(&spot, snap.session)?.press {
            Some(super::TextPress::Link(target)) => Some(target),
            Some(_) => return None,
            None => None,
        };
        let mut place = Selection::new(spot, WORD, true, &snap, &self.metrics)?;
        let is_anywhere = acts(hit.instance, OnLink)
            || !place.links.is_empty() && std::iter::successors(above(&hit.instance), above).any(|at| acts(at, OnLink));
        if acts(hit.instance, OnMenu) || !is_anywhere && !is_selectable { return None }
        let (top, height) = place.place(&snap, &self.metrics)?;
        let p = place.spot.point;
        let line = place.line(p)?;
        let is_inside = hit_line(line, p, top, height);
        let at = line.offset(&place.glyphs, p.x, true);
        let link = target.as_ref().and_then(|_| place.link_range(&snap, at));
        let word = if is_inside { shown_word(&place.spot.text, at, false) } else { None };
        let text = place.spot.text.clone();
        let units = |range: &Range<usize>| -> Option<[Input<'static>; 2]> {
            Some([text.get(..range.start)?, text.get(range.clone())?].map(|part| Input::Int(part.encode_utf16().count() as i64)))
        };
        let held = self.selected().filter(|(held, _)| held.identity == identity).and_then(|(held, _)| units(&held.range));
        if !is_anywhere && target.is_none() && held.is_none() { return None }
        let [chosen, linked] = [&word, &link].map(|range| range.as_ref().and_then(units));
        fn list<'a>(range: &'a Option<[Input<'static>; 2]>) -> Input<'a> { range.as_ref().map_or(Input::Null, |range| Input::List(range)) }
        let parts = [list(&linked), Input::Null];
        let reply = super::text_menu::menu(&[
            Input::Text(&text), Input::Bool(is_anywhere), list(&held), if target.is_some() { Input::List(&parts) } else { Input::Null }, list(&chosen),
            Input::Bool(false), Input::Bool(false), Input::Bool(false), Input::Bool(is_selectable),
        ])?;
        if is_selectable && held.is_none() && let Some(range) = if target.is_some() { link } else { word } {
            (place.anchor, place.range) = (range.clone(), range);
            self.selection = Some(place);
        }
        let mut w = Writer(Vec::new());
        w.u32(self.page.snapshot().ok()?.layout.mounted_instance(identity)?)?;
        w.byte(target.is_some().into())?;
        w.string(target.as_deref().unwrap_or(""))?;
        w.put(&reply)?;
        Some(w.0)
    }

    fn press_text(&mut self, index: usize, point: Point, clicks: u32, shift: bool) -> Option<Selection> {
        let spot = if self.display_link {
            self.page.selectable_text_at(point).ok().flatten().and_then(|target| {
                let snap = self.page.snapshot().ok()?;
                snap.layout.text_spot(snap.session, target.instance, target.local).ok()?
            })
        } else {
            self.metrics.presses.get_mut(index).and_then(Option::take)
        };
        if shift && let Some(mut selection) = self.selection.take()
            && (!selection.range.is_empty() || spot.as_ref().is_some_and(|h| h.instance == selection.spot.instance))
        {
            if let Some(local) = self.page.text_point(point, selection.spot.instance) {
                selection.extend(local, true);
            }
            selection.press = None;
            return Some(selection);
        }
        let spot = spot?;
        let snap = self.page.snapshot().ok()?;
        let (_, whole) = selectable(&snap, spot.instance)?;
        let unit = find_text::unit(clicks as isize, whole);
        let p = spot.point;
        let mut selection = Selection { press: Some(point), ..Selection::new(spot, unit, self.display_link, &snap, &self.metrics)? };
        let (top, height) = selection.place(&snap, &self.metrics)?;
        let line = selection.line(p)?;
        if !hit_line(line, p, top, height) { return None }
        let at = line.offset(&selection.glyphs, p.x, unit != CHARACTER);
        let link = if unit == WORD {
            selection.link_range(&snap, at)
        } else { None };
        selection.anchor = link.unwrap_or_else(|| selection.span(at));
        selection.range = selection.anchor.clone();
        Some(selection)
    }

    pub(super) fn mark_selection(&mut self) -> Option<()> {
        use loom_runtime::layout::page::MarkedText;
        check(&mut self.selection, &self.page.snapshot().ok()?, &self.metrics);
        let s = self.selection.as_ref().filter(|s| !s.range.is_empty())?;
        let from = s.spot.text[..s.range.start].encode_utf16().count() as u32;
        let to = from + s.spot.text[s.range.clone()].encode_utf16().count() as u32;
        let rects = s.rects().into_iter().map(|[x, y, width, height]| Frame { x, y, width, height }).collect();
        let color = if self.surface.behind { BEHIND } else { 0 };
        self.page.mark_text(Some((s.identity, MarkedText { from, to, color, stamp: 0 })), rects);
        Some(())
    }

    fn selected(&mut self) -> Option<(&Selection, Snapshot<'_, '_>)> {
        self.selection.as_ref()?;
        let snap = self.page.snapshot().ok()?;
        check(&mut self.selection, &snap, &self.metrics);
        Some((self.selection.as_ref().filter(|s| !s.range.is_empty())?, snap))
    }

    pub(super) fn selected_string(&mut self) -> Option<String> {
        let (selection, _) = self.selected()?;
        selection.spot.text.get(selection.range.clone()).map(str::to_owned)
    }

    pub(super) fn selection_copy(&mut self, args: &[Input<'_>]) -> Option<Vec<u8>> {
        let (s, snap) = self.selected()?;
        let mut w = Writer(Vec::new());
        if !args.is_empty() {
            let at = s.spot.instance;
            let name = snap.layout.id(snap.session, snap.layout.element(at as usize)?);
            if name.is_empty() || snap.layout.unique_instance(snap.session, &name, None).ok()? != [Some(at), None] { return None }
            match args {
                [Input::Bool(true)] => {
                    w.string(&name)?;
                    w.count(s.spot.text.get(..s.range.start)?.encode_utf16().count())?;
                }
                [Input::Text(id), Input::Bool(true)] if *id == name => {
                    self.selection = None;
                    self.page.mark_text(None, Vec::new());
                    return Some(vec![1]);
                }
                _ => return None,
            }
        }
        w.string(s.spot.text.get(s.range.clone())?)?;
        if args.is_empty() {
            w.u32(s.spot.instance)?;
            w.count(s.spot.text.get(..s.range.start)?.encode_utf16().count())?;
        }
        Some(w.0)
    }

    pub(super) fn update_selection(&mut self, events: &[TimedInput<'_>], modifiers: u32) -> Option<String> {
        let mut copy = String::new();
        let mut index = 0;
        for input in events {
            match input.event {
                Control::ClickPress { point, clicks } => {
                    self.selection = self.press_text(index, point, clicks, modifiers & SHIFT != 0);
                    index += 1;
                }
                Control::MovePress { point, .. } => {
                    if let Some(s) = &mut self.selection && let Some(start) = s.press
                        && (s.dragged || (point.x - start.x).hypot(point.y - start.y) > 2.)
                        && let Some(local) = self.page.text_point(point, s.spot.instance)
                    {
                        s.dragged = true;
                        s.extend(local, false);
                    }
                }
                Control::Release { .. } | Control::CancelPress => {
                    if let Some(s) = &mut self.selection { s.press = None; }
                }
                Control::Key("c") if modifiers & (CONTROL | COMMAND) != 0 => {
                    if let Some(s) = &self.selection { copy = s.spot.text.get(s.range.clone())?.to_owned(); }
                }
                _ => {}
            }
        }
        self.metrics.presses.clear();
        Some(copy)
    }

    pub(super) fn select_text(&mut self, events: &[TimedInput<'_>], modifiers: u32, w: &mut Writer) -> Option<()> {
        let copy = self.update_selection(events, modifiers)?;
        if let Some(s) = &mut self.selection {
            if s.cached.is_empty() { s.cached = s.encode()?; }
            w.put(b"LPT1")?;
            w.string(&copy)?;
            w.put(&s.cached)?;
        }
        Some(())
    }
}

#[test]
fn selection_copy_scopes_utf16_and_clear_to_the_owning_text() {
    use super::{queries::query, stage::{Reply, Stage}};
    use Input::{Bool, Text};
    let stage = Stage::ready(r#"VStack {
        Text("🦆a🌱b").selectable().id("one")
        Text("🦆a🌱b").selectable().id("two")
        Text("🦆a🌱b").selectable().id("private").preventsCapture()
    }"#);
    let select = |name: &str| stage.page(|live| {
        live.display_link = true;
        let at = live.page.named_instance(name).unwrap();
        let snap = live.page.snapshot().unwrap();
        let spot = snap.layout.text_spot(snap.session, at, Point::default()).unwrap().unwrap();
        let identity = selectable(&snap, at).unwrap().0;
        live.selection = Some(Selection {
            source: spot.text.clone(), links: Vec::new(), spot, identity, resources: snap.resources, direct: true, cached: Vec::new(), lines: Vec::new(), glyphs: Vec::new(),
            unit: 1, anchor: 5..9, range: 5..9, press: None, dragged: false,
        });
    });
    let copy = Text("selectionCopy");
    select("private");
    assert!(query(stage.id, &[copy, Bool(true)]).is_none());
    assert!(query(stage.id, &[copy]).is_none());
    select("one");
    assert!(query(stage.id, &[copy, Text("two"), Bool(true)]).is_none());
    let bytes = query(stage.id, &[copy, Bool(true)]).unwrap();
    let mut reply = Reply(&bytes);
    assert_eq!((reply.text(), reply.count(), reply.text()), ("one".into(), 3, "🌱".into()));
    assert!(reply.0.is_empty());
    assert_eq!(Reply(&query(stage.id, &[copy]).unwrap()).text(), "🌱");
    assert_eq!(query(stage.id, &[copy, Text("one"), Bool(true)]), Some(vec![1]));
    assert!(query(stage.id, &[copy]).is_none());
}
