use std::ops::Range;

use crate::data::{ChartData, Series};
use crate::number::{max, positive, prefix_end};
use crate::spread::{BLOCK, Spread, extrema, gain_of_finite_products, position};
use crate::types::Error;

const CHUNK: usize = 512;
const HIDDEN: f64 = 0.001;
const SHARE_ERROR: f64 = 1e-14;

pub(crate) fn weight_of(weights: &[f64], index: usize) -> f64 {
    weights.get(index).copied().unwrap_or(1.0)
}

pub(crate) fn check_length(data: &ChartData, weights: &[f64], hidden: f64, end: usize) -> Result<(), Error> {
    let short = |(index, series): (usize, &Series)| weight_of(weights, index) > hidden && series.values().len() < end;
    if data.series().iter().enumerate().any(short) { Err(Error::ShortSeries) } else { Ok(()) }
}

#[derive(Clone, Copy)]
pub(crate) struct Columns {
    lower: f64,
    scale: f64,
    count: usize,
}

impl Columns {
    pub fn new(lower: f64, upper: f64, count: usize) -> Option<Self> {
        let span = upper - lower;
        (count > 0 && span > 0.0 && span.is_finite()).then(|| Self { lower, scale: count as f64 / span, count })
    }

    fn of(&self, x: f64) -> i64 {
        let offset = (x - self.lower) * self.scale;
        if offset >= self.count as f64 {
            self.count as i64
        } else if offset >= 0.0 {
            offset as i64
        } else {
            -1
        }
    }

    pub fn runs(&self, data: &ChartData, window: Range<usize>, runs: &mut Vec<usize>) {
        runs.clear();
        runs.push(window.start);
        self.visit(data.x(), data.is_ascending(), window, |run| runs.push(run.end));
    }

    fn visit(&self, x: &[f64], ascending: bool, window: Range<usize>, mut emit: impl FnMut(Range<usize>)) {
        let Range { mut start, end } = window;
        let mut length = 1;
        while start < end {
            let column = self.of(x[start]);
            let same = |index: usize| self.of(x[index]) == column;
            let next = if ascending {
                gallop(start + 1, end, start + length, same)
            } else {
                (start + 1..end).find(|index| !same(*index)).unwrap_or(end)
            };
            length = next - start;
            emit(start..next);
            start = next;
        }
    }
}

fn gallop(mut low: usize, mut high: usize, guess: usize, holds: impl Fn(usize) -> bool) -> usize {
    let mut step = 1;
    if guess < high && holds(guess) {
        low = guess + 1;
        while low + step <= high {
            if !holds(low + step - 1) {
                high = low + step - 1;
                break;
            }
            low += step;
            step *= 2;
        }
    } else {
        high = high.min(guess);
        while low < high {
            let probe = high.saturating_sub(step).max(low);
            if holds(probe) {
                low = probe + 1;
                break;
            }
            high = probe;
            step *= 2;
        }
    }
    prefix_end(low, high, holds)
}

pub fn column_runs(
    data: Option<&ChartData>,
    x: &[f64],
    window: Range<usize>,
    lower: f64,
    upper: f64,
    columns: usize,
    emit: impl FnMut(Range<usize>),
) {
    let x = data.map_or(x, ChartData::x);
    if window.end <= x.len()
        && window.len() > columns
        && let Some(plan) = Columns::new(lower, upper, columns)
    {
        plan.visit(x, data.is_some_and(ChartData::is_ascending), window, emit);
    }
}

pub(crate) fn samples<'a>(series: &Series, runs: &[usize], endpoints: bool, room: &'a mut Vec<usize>) -> &'a [usize] {
    room.resize(room.len().max(runs.len() * if endpoints { 4 } else { 2 }), 0);
    let count = sample_runs(Some(series), &[], runs.windows(2).map(|p| p[0]..p[1]), endpoints, room);
    room.truncate(count);
    room
}

pub fn sample_runs(
    series: Option<&Series>,
    y: &[f64],
    mut runs: impl ExactSizeIterator<Item = Range<usize>>,
    endpoints: bool,
    room: &mut [usize],
) -> usize {
    let y = series.map_or(y, Series::values);
    let needed = runs.len().saturating_mul(if endpoints { 4 } else { 2 }).saturating_add(2);
    let Some(first) = runs.next() else { return 0 };
    if room.len() < needed {
        return 0;
    }
    let mut end = first.end;
    room[0] = first.start;
    let (mut count, mut last) = (1, first.start);
    let mut push = |index: usize| {
        room[count] = index;
        count += usize::from(index != last);
        last = index;
    };
    for run in std::iter::once(first).chain(runs) {
        if run.is_empty() || run.end > y.len() {
            return 0;
        }
        end = run.end;
        if run.len() == 1 {
            push(run.start);
            continue;
        }
        if endpoints {
            push(run.start);
        }
        let (low, high) = extrema(series, y, run);
        push(low.min(high));
        push(low.max(high));
        if endpoints {
            push(end - 1);
        }
    }
    push(end - 1);
    count
}

pub fn column_samples(
    data: &ChartData,
    series: usize,
    window: Range<usize>,
    lower_x: f64,
    upper_x: f64,
    columns: usize,
    endpoints: bool,
) -> Vec<usize> {
    let Some(series) = data.series().get(series) else { return Vec::new() };
    let window = window.start..window.end.min(data.len()).min(series.values().len());
    match Columns::new(lower_x, upper_x, columns) {
        Some(plan) if window.len() > columns => {
            let (mut runs, mut room) = (Vec::new(), Vec::new());
            plan.runs(data, window, &mut runs);
            samples(series, &runs, endpoints, &mut room);
            room
        }
        _ => window.collect(),
    }
}

fn has_part(data: &ChartData, &(layer, weight): &(usize, f64), range: &Range<usize>) -> bool {
    !weight.is_finite() || data.series()[layer].has_positive(range)
}

fn add_layers(sums: &mut [f64], data: &ChartData, layers: &[(usize, f64)], start: usize, mut is_first: bool) {
    let range = start..start + sums.len();
    let mut layers = layers.iter().copied().filter(|layer| has_part(data, layer, &range));
    loop {
        let mut group = [(0, 0.0); 4];
        let count = group.iter_mut().zip(&mut layers).map(|(place, layer)| *place = layer).count();
        let group = &group[..count];
        if count == 0 {
            if is_first {
                sums.fill(0.0);
            }
            return;
        }
        let is_plain = group.iter().all(|&(layer, weight)| weight == 1.0 && data.series()[layer].is_positive(&range));
        let layer = |&(layer, weight): &(usize, f64)| (&data.series()[layer].values()[range.clone()], weight);
        if is_plain {
            add_group(sums, group.iter().map(layer), is_first, |value, _| value);
        } else {
            add_group(sums, group.iter().map(layer), is_first, |value, weight| positive(value) * weight);
        }
        is_first = false;
    }
}

fn add_group<'a>(
    sums: &mut [f64],
    mut layers: impl ExactSizeIterator<Item = (&'a [f64], f64)>,
    mut is_first: bool,
    term: impl Fn(f64, f64) -> f64,
) {
    if layers.len() == 4
        && let (Some(a), Some(b), Some(c), Some(d)) = (layers.next(), layers.next(), layers.next(), layers.next())
    {
        for ((((sum, w), x), y), z) in sums.iter_mut().zip(a.0).zip(b.0).zip(c.0).zip(d.0) {
            *sum = if is_first { 0.0 } else { *sum } + term(*w, a.1) + term(*x, b.1) + term(*y, c.1) + term(*z, d.1);
        }
        return;
    }
    for (values, weight) in layers {
        for (sum, value) in sums.iter_mut().zip(values) {
            *sum = if is_first { 0.0 } else { *sum } + term(*value, weight);
        }
        is_first = false;
    }
}

struct Extrema {
    spread: Spread,
    low: Range<usize>,
    high: Range<usize>,
}

impl Extrema {
    fn add(&mut self, values: &[f64], part: Range<usize>) {
        let Spread { low, high } = Spread::of(values);
        if low < self.spread.low || low == self.spread.low && part.start < self.low.start {
            (self.spread.low, self.low) = (low, part.clone());
        }
        if high > self.spread.high || high == self.spread.high && part.start < self.high.start {
            (self.spread.high, self.high) = (high, part);
        }
    }
}

fn position_by(bounds: &[Spread], wins: impl Fn(&Spread, &Spread) -> bool) -> usize {
    (1..bounds.len()).fold(0, |best, index| if wins(&bounds[index], &bounds[best]) { index } else { best })
}

#[derive(Default)]
pub(crate) struct Totals {
    layers: Vec<(usize, f64)>,
    sums: Vec<f64>,
    start: usize,
    count: usize,
    end: usize,
    bounds: Vec<Spread>,
    shares: Vec<f64>,
    heights: Vec<f64>,
    row: Vec<f64>,
    widest: Vec<f64>,
    spreads: Vec<Option<Spread>>,
    active: Vec<(usize, f64, bool)>,
    prefix: Vec<f64>,
}

impl Totals {
    pub fn reset(&mut self, data: &ChartData, weight: impl Fn(usize) -> f64, end: usize) {
        self.layers.clear();
        let layers = (0..data.series().len()).map(|index| (index, weight(index)));
        self.layers.extend(layers.filter(|(_, weight)| *weight > HIDDEN));
        (self.start, self.count, self.end) = (0, 0, end);
    }

    #[inline]
    fn sums(&mut self, data: &ChartData, range: Range<usize>, ahead: usize) -> &[f64] {
        if range.start < self.start || range.end > self.start + self.count {
            self.add_up(data, range.clone(), ahead);
        }
        &self.sums[range.start - self.start..range.end - self.start]
    }

    #[inline(never)]
    fn add_up(&mut self, data: &ChartData, range: Range<usize>, ahead: usize) {
        self.start = range.start;
        self.count = range.len().max(ahead.min(self.end - self.start));
        self.sums.resize(self.sums.len().max(self.count), 0.0);
        add_layers(&mut self.sums[..self.count], data, &self.layers, self.start, true);
    }

    pub fn highest(&mut self, data: &ChartData, range: Range<usize>) -> f64 {
        self.extrema(data, range, false).spread.high
    }

    pub fn bounds_of(&self, data: &ChartData, block: usize) -> Spread {
        let part = |value: f64, weight: f64| if value > 0.0 { value * weight } else { 0.0 };
        let mut bounds = Spread { low: 0.0, high: 0.0 };
        for &(layer, weight) in &self.layers {
            let summary = data.series()[layer].block(block);
            if !summary.has_gaps {
                bounds.low += part(summary.spread.low, weight);
            }
            bounds.high += part(summary.spread.high, weight);
        }
        bounds
    }

    fn extrema(&mut self, data: &ChartData, range: Range<usize>, needs_low: bool) -> Extrema {
        let nothing = range.start..range.start;
        let mut found = Extrema { spread: Spread::EMPTY, low: nothing.clone(), high: nothing };
        if range.len() <= 2 * BLOCK {
            found.add(self.sums(data, range.clone(), CHUNK), range);
            return found;
        }
        let blocks = range.start / BLOCK..range.end.div_ceil(BLOCK);
        let part = |block: usize| range.start.max(block * BLOCK)..range.end.min((block + 1) * BLOCK);
        let mut bounds = std::mem::take(&mut self.bounds);
        bounds.clear();
        bounds.extend(blocks.clone().map(|block| self.bounds_of(data, block)));
        let highest = position_by(&bounds, |a, b| a.high > b.high);
        let lowest = if needs_low { position_by(&bounds, |a, b| a.low < b.low) } else { highest };
        let at_once = (self.layers.len() / 16).clamp(1, CHUNK / BLOCK);
        for place in [highest, lowest].into_iter().chain(0..bounds.len()) {
            let part = part(blocks.start + place);
            let can_win = |Spread { low, high }: Spread| {
                let is_higher = high > found.spread.high || high == found.spread.high && part.start < found.high.start;
                let is_lower = low < found.spread.low || low == found.spread.low && part.start < found.low.start;
                is_higher || needs_low && is_lower
            };
            if can_win(bounds[place]) {
                let next = &bounds[place + 1..bounds.len().min(place + at_once)];
                let ahead = next.iter().take_while(|bounds| can_win(**bounds)).count();
                found.add(self.sums(data, part.clone(), part.len() + ahead * BLOCK), part);
                bounds[place] = Spread::EMPTY;
            }
        }
        self.bounds = bounds;
        found
    }

    fn first_highest(&mut self, data: &ChartData, range: Range<usize>) -> usize {
        if range.len() > BLOCK / 4 {
            let Extrema { spread, high, .. } = self.extrema(data, range, false);
            return self.place(data, high, spread.high);
        }
        let (mut highest, mut place) = (f64::NEG_INFINITY, range.start);
        for (&sum, index) in self.sums(data, range.clone(), CHUNK).iter().zip(range) {
            let wins = sum > highest;
            highest = if wins { sum } else { highest };
            place = if wins { index } else { place };
        }
        place
    }

    fn widest_pair(&mut self, data: &ChartData, range: Range<usize>) -> (Spread, usize, usize) {
        if range.len() > BLOCK / 4 {
            let Extrema { spread, low, high } = self.extrema(data, range, true);
            return (spread, self.place(data, low, spread.low), self.place(data, high, spread.high));
        }
        let (mut spread, mut low, mut high) = (Spread::EMPTY, range.start, range.start);
        for (index, &sum) in range.clone().zip(self.sums(data, range, CHUNK)) {
            if sum < spread.low {
                (spread.low, low) = (sum, index);
            }
            if sum > spread.high {
                (spread.high, high) = (sum, index);
            }
        }
        (spread, low, high)
    }

    fn place(&mut self, data: &ChartData, part: Range<usize>, value: f64) -> usize {
        part.start + position(self.sums(data, part, 0), value)
    }

    fn sum_at(&self, data: &ChartData, index: usize) -> f64 {
        let mut sum = 0.0;
        for &(layer, weight) in &self.layers {
            sum += positive(data.series()[layer].values()[index]) * weight;
        }
        sum
    }

    fn find_widest(&mut self, data: &ChartData, edges: &[usize], normalized: bool) {
        let range = edges[0]..edges[edges.len() - 1];
        let len = range.len();
        self.active.clear();
        for &(layer, weight) in &self.layers {
            if has_part(data, &(layer, weight), &range) {
                let plain = weight == 1.0 && data.series()[layer].is_positive(&range);
                self.active.push((layer, weight, plain));
            }
        }
        let count = self.active.len();
        if normalized
            && count > 0
            && count <= 64
            && self.active.iter().all(|&(_, weight, _)| weight.is_finite())
        {
            self.find_widest_prefix(data, edges, &range);
            return;
        }
        self.shares.clear();
        let mut has_bounds = normalized;
        if normalized {
            self.sums(data, range.clone(), 0);
            let share = |total: &f64| if *total > 0.0 { 1.0 / total } else { 0.0 };
            let totals = &self.sums[range.start - self.start..range.end - self.start];
            self.shares.extend(totals.iter().map(share));
            let is_finite = |values: &[f64]| values.iter().fold(true, |finite, value| finite & value.is_finite());
            has_bounds = is_finite(totals) && is_finite(&self.shares);
        }
        self.heights.clear();
        self.heights.resize(len, 0.0);
        self.row.resize(len, 0.0);
        self.widest.resize(len, 0.0);
        self.spreads.clear();
        self.spreads.resize(edges.len() - 1, None);
        for order in 0..count {
            let (layer, weight, plain) = self.active[order];
            let values = &data.series()[layer].values()[range.clone()];
            if plain {
                for (height, value) in self.heights.iter_mut().zip(values) {
                    *height += *value;
                }
            } else {
                for (height, value) in self.heights.iter_mut().zip(values) {
                    *height += positive(*value) * weight;
                }
            }
            let is_last = order + 1 == count;
            for (widest, edge) in self.spreads.iter_mut().zip(edges.windows(2)) {
                let part = edge[0] - range.start..edge[1] - range.start;
                let gain = widest.map_or(f64::NEG_INFINITY, |widest: Spread| widest.gain());
                if has_bounds
                    && gain_of_finite_products(&self.heights[part.clone()], &self.shares[part.clone()]) + SHARE_ERROR
                        < gain
                {
                    continue;
                }
                let row = &mut self.row[part.clone()];
                row.copy_from_slice(&self.heights[part.clone()]);
                if normalized {
                    for (share, total) in row.iter_mut().zip(&self.sums[edge[0] - self.start..edge[1] - self.start]) {
                        *share = if *total > 0.0 { *share / total } else { 0.0 };
                    }
                }
                let next = Spread::of(row);
                if next.gain() > gain || is_last && !(widest.is_some() && gain > next.gain()) {
                    self.widest[part].copy_from_slice(row);
                    *widest = Some(next);
                }
            }
        }
    }

    fn find_widest_prefix(&mut self, data: &ChartData, edges: &[usize], range: &Range<usize>) {
        let len = range.len();
        let count = self.active.len();
        let needed = count * len;
        if self.prefix.len() < needed {
            self.prefix.resize(needed, 0.0);
        }
        let (layer0, weight0, plain0) = self.active[0];
        let values0 = &data.series()[layer0].values()[range.clone()];
        if plain0 {
            self.prefix[..len].copy_from_slice(values0);
        } else {
            for (dst, &value) in self.prefix[..len].iter_mut().zip(values0) {
                *dst = positive(value) * weight0;
            }
        }
        for order in 1..count {
            let (layer, weight, plain) = self.active[order];
            let values = &data.series()[layer].values()[range.clone()];
            let (prev_all, curr_all) = self.prefix.split_at_mut(order * len);
            let prev = &prev_all[(order - 1) * len..];
            let curr = &mut curr_all[..len];
            if plain {
                for ((dst, &before), &value) in curr.iter_mut().zip(prev).zip(values) {
                    *dst = before + value;
                }
            } else {
                for ((dst, &before), &value) in curr.iter_mut().zip(prev).zip(values) {
                    *dst = before + positive(value) * weight;
                }
            }
        }
        let totals = &self.prefix[(count - 1) * len..needed];
        self.start = range.start;
        self.count = len;
        self.sums.resize(self.sums.len().max(len), 0.0);
        self.sums[..len].copy_from_slice(totals);
        self.shares.resize(len, 0.0);
        let mut safe_shares = true;
        let mut has_any_zero = false;
        for (share, &total) in self.shares.iter_mut().zip(totals) {
            let inv = if total > 0.0 { 1.0 / total } else { 0.0 };
            *share = inv;
            has_any_zero |= total == 0.0;
            safe_shares &= total.is_finite() && inv.is_finite() && (total == 0.0 || inv.is_normal());
        }
        self.row.resize(len, 0.0);
        self.widest.resize(len, 0.0);
        self.spreads.clear();
        self.spreads.resize(edges.len() - 1, None);
        if !safe_shares {
            for order in 0..count {
                let heights = &self.prefix[order * len..(order + 1) * len];
                let is_last = order + 1 == count;
                for (widest, edge) in self.spreads.iter_mut().zip(edges.windows(2)) {
                    let part = edge[0] - range.start..edge[1] - range.start;
                    let gain = widest.map_or(f64::NEG_INFINITY, |widest: Spread| widest.gain());
                    let row = &mut self.row[part.clone()];
                    row.copy_from_slice(&heights[part.clone()]);
                    for (share, &total) in row.iter_mut().zip(&totals[part.clone()]) {
                        *share = if total > 0.0 { *share / total } else { 0.0 };
                    }
                    let next = Spread::of(row);
                    if next.gain() > gain || is_last && !(widest.is_some() && gain > next.gain()) {
                        self.widest[part].copy_from_slice(row);
                        *widest = Some(next);
                    }
                }
            }
            return;
        }
        let limit = if !has_any_zero && count > 1 { count - 1 } else { count };
        for (edge_index, edge) in edges.windows(2).enumerate() {
            let part = edge[0] - range.start..edge[1] - range.start;
            let sh = &self.shares[part.clone()];
            let mut best_approx = f64::NEG_INFINITY;
            let mut runner_up = f64::NEG_INFINITY;
            let mut best_order = 0usize;
            for order in 0..limit {
                let offset = order * len;
                let h = &self.prefix[offset + part.start..offset + part.end];
                let gain = gain_of_finite_products(h, sh);
                if !gain.is_finite() {
                    best_approx = f64::NAN;
                    break;
                }
                if gain > best_approx {
                    runner_up = best_approx;
                    best_approx = gain;
                    best_order = order;
                } else if gain > runner_up {
                    if order > 0 {
                        let prev_offset = (order - 1) * len;
                        if h == &self.prefix[prev_offset + part.start..prev_offset + part.end] {
                            continue;
                        }
                    }
                    runner_up = gain;
                }
            }
            let second = if limit < count { runner_up.max(0.0) } else { runner_up };
            if best_approx.is_finite() && best_approx - second > 2.0 * SHARE_ERROR {
                let src = &self.prefix[best_order * len + part.start..best_order * len + part.end];
                let row = &mut self.widest[part.clone()];
                for ((dst, &height), &total) in row.iter_mut().zip(src).zip(&totals[part]) {
                    *dst = if total > 0.0 { height / total } else { 0.0 };
                }
                self.spreads[edge_index] = Some(Spread::of(row));
            } else {
                let widest = &mut self.spreads[edge_index];
                for order in 0..count {
                    let offset = order * len;
                    let heights = &self.prefix[offset + part.start..offset + part.end];
                    let gain = widest.map_or(f64::NEG_INFINITY, |widest: Spread| widest.gain());
                    if gain_of_finite_products(heights, sh) + SHARE_ERROR < gain {
                        continue;
                    }
                    let row = &mut self.row[part.clone()];
                    for ((dst, &height), &total) in row.iter_mut().zip(heights).zip(&totals[part.clone()]) {
                        *dst = if total > 0.0 { height / total } else { 0.0 };
                    }
                    let next = Spread::of(row);
                    let is_last = order + 1 == count;
                    if next.gain() > gain || is_last && !(widest.is_some() && gain > next.gain()) {
                        self.widest[part.clone()].copy_from_slice(row);
                        *widest = Some(next);
                    }
                }
            }
        }
    }
}

#[derive(Default)]
pub(crate) struct Stack {
    totals: Totals,
    window: Range<usize>,
    edges: Vec<usize>,
    pub indices: Vec<usize>,
    pub heights: Vec<f64>,
    scale: Vec<f64>,
    normalized: bool,
}

impl Stack {
    pub fn begin(
        &mut self,
        data: &ChartData,
        weights: &[f64],
        window: Range<usize>,
        budget: usize,
        normalized: bool,
    ) -> Result<(), Error> {
        self.window = window.start..window.end.min(data.len());
        self.normalized = false;
        self.indices.clear();
        self.heights.clear();
        if self.window.is_empty() || data.series().is_empty() {
            return Ok(());
        }
        check_length(data, weights, HIDDEN, self.window.end)?;
        self.choose(data, weights, budget.max(16), normalized);
        self.heights.resize(self.indices.len(), 0.0);
        if normalized {
            self.scale.iter_mut().for_each(|total| *total = if *total > 0.0 { 100.0 / *total } else { 0.0 });
            self.normalized = true;
        }
        Ok(())
    }

    pub fn add(&mut self, series: &Series, weight: f64) {
        let whole = self.indices.len() == self.window.len();
        let heights = self.heights.iter_mut();
        let values = series.values();
        if weight > HIDDEN {
            match (self.normalized, whole) {
                (false, true) => {
                    for (height, value) in heights.zip(&values[self.window.clone()]) {
                        *height += positive(*value) * weight;
                    }
                }
                (false, false) => {
                    for (height, index) in heights.zip(&self.indices) {
                        *height += positive(values[*index]) * weight;
                    }
                }
                (true, true) => {
                    for ((height, value), scale) in heights.zip(&values[self.window.clone()]).zip(&self.scale) {
                        *height += positive(*value) * weight * scale;
                    }
                }
                (true, false) => {
                    for ((height, index), scale) in heights.zip(&self.indices).zip(&self.scale) {
                        *height += positive(values[*index]) * weight * scale;
                    }
                }
            }
        }
    }

    fn choose(&mut self, data: &ChartData, weights: &[f64], budget: usize, normalized: bool) {
        let window = self.window.clone();
        self.totals.reset(data, |index| weight_of(weights, index), window.end);
        self.scale.clear();
        if window.len() <= budget {
            self.indices.extend(window.clone());
            if normalized {
                self.scale.extend_from_slice(self.totals.sums(data, window, 0));
            }
            return;
        }
        let pairs = (budget - 2) / 2;
        let interior = window.len() - 2 - budget % 2;
        let edge = |pair: usize| window.start + 1 + interior / pairs * pair + pair.min(interior % pairs);
        self.indices.push(window.start);
        let mut pair = 0;
        while pair < pairs {
            let is_short = edge(pair + 1) - edge(pair) <= 2;
            self.edges.clear();
            self.edges.push(edge(pair));
            pair += 1;
            self.edges.push(edge(pair));
            if normalized {
                while pair < pairs && edge(pair + 1) - self.edges[0] <= CHUNK {
                    pair += 1;
                    self.edges.push(edge(pair));
                }
                if is_short {
                    let end = if pair == pairs { window.end } else { edge(pair) };
                    let start = self.indices.get(self.scale.len()).map_or(self.edges[0], |index| *index);
                    self.totals.sums(data, start..end, 0);
                }
            } else if !is_short {
                let range = self.edges[0]..self.edges[1];
                let (spread, low, high) = self.totals.widest_pair(data, range.clone());
                if spread.high != spread.low {
                    self.indices.extend(ordered(range, spread, low, high));
                    continue;
                }
            }
            if is_short {
                self.indices.extend(self.edges.windows(2).flat_map(|edge| [edge[0], edge[1] - 1]));
            } else {
                self.totals.find_widest(data, &self.edges, normalized);
                for (spread, edge) in self.totals.spreads.iter().zip(self.edges.windows(2)) {
                    let spread = spread.unwrap_or(Spread::EMPTY);
                    let part = &self.totals.widest[edge[0] - self.edges[0]..edge[1] - self.edges[0]];
                    let (low, high) = (edge[0] + position(part, spread.low), edge[0] + position(part, spread.high));
                    self.indices.extend(ordered(edge[0]..edge[1], spread, low, high));
                }
            }
            if normalized {
                self.keep_totals(data);
            }
        }
        self.indices.extend(edge(pairs)..window.end);
        if normalized {
            self.keep_totals(data);
        }
    }

    fn keep_totals(&mut self, data: &ChartData) {
        for &index in &self.indices[self.scale.len()..] {
            let Totals { sums, start, count, .. } = &self.totals;
            let sum = if index >= *start && index < *start + *count {
                sums[index - start]
            } else {
                self.totals.sum_at(data, index)
            };
            self.scale.push(sum);
        }
    }
}

fn ordered(range: Range<usize>, spread: Spread, low: usize, high: usize) -> [usize; 2] {
    if spread.high > spread.low { [low.min(high), low.max(high)] } else { [range.start, range.end - 1] }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct StackedBands {
    pub xs: Vec<f64>,
    heights: Vec<f64>,
}

impl StackedBands {
    pub fn bands(&self) -> impl Iterator<Item = &[f64]> {
        self.heights.chunks(self.xs.len().max(1))
    }
}

pub fn decimate_stacked(
    data: &ChartData,
    weights: &[f64],
    window: Range<usize>,
    max_buckets: usize,
    normalized: bool,
) -> Result<StackedBands, Error> {
    let mut stack = Stack::default();
    stack.begin(data, weights, window, max_buckets, normalized)?;
    let mut bands =
        StackedBands { xs: stack.indices.iter().map(|index| data.x()[*index]).collect(), heights: Vec::new() };
    if !bands.xs.is_empty() {
        for (index, series) in data.series().iter().enumerate() {
            stack.add(series, weight_of(weights, index));
            bands.heights.extend_from_slice(&stack.heights);
        }
    }
    Ok(bands)
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct BarSlot {
    pub index: usize,
    pub x: f64,
    pub width: f64,
}

#[derive(Default)]
pub(crate) struct BarSlots {
    totals: Totals,
    pub slots: Vec<BarSlot>,
}

impl BarSlots {
    pub fn fill(
        &mut self,
        data: &ChartData,
        weights: &[f64],
        window: Range<usize>,
        max_buckets: usize,
        step_interval: f64,
    ) -> Result<(), Error> {
        self.slots.clear();
        let window = window.start..window.end.min(data.len());
        if window.is_empty() || data.series().is_empty() {
            return Ok(());
        }
        let x = data.x();
        let buckets = max_buckets.max(8);
        if window.len() <= buckets {
            self.slots.extend(window.map(|index| {
                let interval = if index > 0 { x[index] - x[index - 1] } else { step_interval };
                BarSlot { index, x: x[index], width: max(1e-9, interval) }
            }));
            return Ok(());
        }
        check_length(data, weights, HIDDEN, window.end)?;
        self.totals.reset(data, |index| weight_of(weights, index), window.end);
        let stride = window.len() as f64 / buckets as f64;
        self.slots.reserve(buckets);
        let mut next = window.start;
        for bucket in 1..=buckets {
            let start = next;
            next = if bucket == buckets { window.end } else { window.start + (bucket as f64 * stride) as usize };
            let end = next;
            if start >= end {
                continue;
            }
            let right = x[end - 1];
            let left = if start > 0 { x[start - 1] } else { x[start] - step_interval };
            let index = self.totals.first_highest(data, start..end);
            self.slots.push(BarSlot { index, x: right, width: max(1e-9, right - left) });
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct BarBucket {
    pub x: f64,
    pub width: f64,
    pub index: usize,
    pub values: Vec<f64>,
}

pub fn decimate_bars(
    data: &ChartData,
    weights: &[f64],
    window: Range<usize>,
    max_buckets: usize,
    step_interval: f64,
) -> Result<Vec<BarBucket>, Error> {
    let mut bars = BarSlots::default();
    bars.fill(data, weights, window.clone(), max_buckets, step_interval)?;
    if !bars.slots.is_empty() {
        check_length(data, weights, HIDDEN, window.end.min(data.len()))?;
    }
    let value = |slot: &BarSlot, (index, series): (usize, &Series)| {
        let weight = weight_of(weights, index);
        if weight > HIDDEN { positive(series.values()[slot.index]) * weight } else { 0.0 }
    };
    Ok(bars
        .slots
        .iter()
        .map(|slot| BarBucket {
            x: slot.x,
            width: slot.width,
            index: slot.index,
            values: data.series().iter().enumerate().map(|item| value(slot, item)).collect(),
        })
        .collect())
}
