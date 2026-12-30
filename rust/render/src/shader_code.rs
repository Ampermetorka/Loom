use crate::{
    passes::{U8_NORM, par_strips, par_strips_with, par_workers},
    shade::Content,
    shader_fills::{Arguments, Color, round_channel},
    shader_texture::Texture,
};
use std::{array::from_fn, mem::take, sync::atomic::{AtomicU64, Ordering::Relaxed}};

const VERSION: u32 = 1;
const MAX_WORDS: usize = 1 << 20;
const MAX_REGISTERS: usize = 1 << 14;
const _: () = assert!(MAX_REGISTERS - 1 <= u16::MAX as usize);
const MAX_ANALYSIS_WORK: usize = 1 << 20;
const MAX_SCALARS: usize = 16;
const MAX_FUNCTIONS: usize = 128;
const MAX_DEPTH: usize = 80;
const MAX_LEVELS: usize = 256;
const MAX_ITERATIONS: u32 = 1024;
const INPUTS: usize = 44;
const ACROSS: usize = 8;
const LANES: usize = 16;
const ALL: u16 = u16::MAX;
const PARALLEL_WORK: u64 = 200_000;
const MAX_THREADS: usize = 12;

type Lane = [u32; LANES];

macro_rules! ops {
    ($($name:ident,)*) => {
        #[derive(Clone, Copy, Debug, PartialEq)]
        enum Op {
            $($name,)*
        }

        impl Op {
            const EVERY: &[Self] = &[$(Self::$name,)*];
        }
    };
}

ops! {
    Const, Copy, Put, Load, Store, Offset, Select, Branch, Loop, Call, Exit, Skip, Done, End, Sample,
    Negate, NegateInt, Not, BitNot, FloatToInt, FloatToUint, IntToFloat, UintToFloat, BoolToInt,
    Add, Subtract, Multiply, Divide, AddInt, SubtractInt, MultiplyInt, DivideInt, DivideUint, RemainderInt, RemainderUint,
    Less, LessEqual, Equal, NotEqual, LessInt, LessEqualInt, LessUint, LessEqualUint, BitEqual, BitNotEqual, And, Or,
    BitAnd, BitOr, BitXor, ShiftLeft, ShiftRightInt, ShiftRightUint,
    Min, Max, MinInt, MaxInt, MinUint, MaxUint, AbsInt, Abs, Sign, Floor, Ceil, Round, Trunc, Sqrt,
    Exp, Exp2, Log, Log2, Sin, Cos, Tan, Asin, Acos, Atan, Sinh, Cosh, Tanh, Pow, Atan2,
    Clamp, Mix, Fma, Dot, Dfdx, Dfdy, Smoothstep,
}

impl Op {
    fn new(code: u32) -> Option<Self> {
        Self::EVERY.get(code as usize).copied()
    }

    fn operands(self) -> usize {
        use Op::*;
        match self {
            Copy | Put | Negate | NegateInt | Not | BitNot | FloatToInt | FloatToUint | IntToFloat | UintToFloat | BoolToInt => 1,
            AbsInt | Abs | Sign | Floor | Ceil | Round | Trunc | Sqrt | Exp | Exp2 | Log | Log2 | Sin | Cos | Tan => 1,
            Asin | Acos | Atan | Sinh | Cosh | Tanh | Dfdx | Dfdy => 1,
            Select | Clamp | Mix | Fma | Smoothstep => 3,
            Const | Load | Store | Offset | Branch | Loop | Call | Exit | Skip | Done | End | Sample => 0,
            _ => 2,
        }
    }

    fn cost(self) -> u64 {
        use Op::*;
        match self {
            Exp | Exp2 | Log | Log2 | Sin | Cos | Tan | Asin | Acos | Atan | Sinh | Cosh | Tanh | Pow | Atan2 => 16,
            Sample => 24,
            DivideInt | DivideUint | RemainderInt | RemainderUint | Load | Store => 4,
            _ => 1,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Step {
    op: Op,
    strides: [usize; 3],
    count: usize,
    target: usize,
    from: [usize; 3],
}

#[derive(Debug)]
enum Part {
    Plain(Step),
    Branch { test: usize, yes: Vec<Part>, no: Vec<Part> },
    Loop { slot: usize, start: i32, count: u32, step: i32, body: Vec<Part>, once: u64 },
    Call(usize),
    Exit,
    Skip,
    Done,
}

struct Demand {
    cost: u64,
    levels: usize,
}

struct Reader<'a> {
    words: &'a [u32],
    registers: usize,
    demands: Vec<Demand>,
}

impl Reader<'_> {
    fn word(&mut self) -> Option<u32> {
        let (first, rest) = self.words.split_first()?;
        self.words = rest;
        Some(*first)
    }

    fn holds(&self, at: usize, count: usize) -> bool {
        count > 0 && at.checked_add(count).is_some_and(|end| end <= self.registers)
    }

    fn step(&mut self, op: Op, word: u32) -> Option<Step> {
        let count = (word >> 16) as usize;
        let strides = from_fn(|i| (word >> (8 + i) & 1) as usize);
        let target = self.word()? as usize;
        let from = [self.word()? as usize, self.word()? as usize, self.word()? as usize];
        let step = Step { op, strides, count, target, from };
        let span = |i: usize| if strides[i] == 1 { count } else { 1 };
        let fits = match op {
            Op::Const => count == 1 && self.holds(target, 1),
            Op::Load => self.holds(target, count) && self.holds(from[1], 1) && self.holds(from[0], count.checked_add(from[2])?),
            Op::Store => self.holds(target, count.checked_add(from[2])?) && self.holds(from[1], 1) && self.holds(from[0], count),
            Op::Offset => count == 1 && self.holds(target, 1) && self.holds(from[0], 1) && (1..=256).contains(&from[1]) && from[2] <= 16,
            Op::Sample => count == 4 && self.holds(target, 4) && self.holds(from[0], 2) && from[1] < 4 && (from[2] == 0 || from[1] > 1 && self.holds(from[2] - 1, 1)),
            Op::Dot => self.holds(target, 1) && self.holds(from[0], count) && self.holds(from[1], count),
            _ => op.operands() > 0 && self.holds(target, count) && (0..op.operands()).all(|i| self.holds(from[i], span(i))),
        };
        (fits && target >= INPUTS).then_some(step)
    }

    fn block(&mut self, depth: usize, loops: bool) -> Option<(Vec<Part>, Demand)> {
        let (mut parts, mut cost, mut inner) = (Vec::new(), 1_u64, 0);
        if depth > MAX_DEPTH {
            return None;
        }
        loop {
            let word = self.word()?;
            let part = match Op::new(word & 0xff)? {
                Op::End => return Some((parts, Demand { cost, levels: inner + 1 })),
                Op::Branch => {
                    let test = self.word()? as usize;
                    let ((yes, one), (no, other)) = (self.block(depth + 1, loops)?, self.block(depth + 1, loops)?);
                    cost = cost.saturating_add(one.cost).saturating_add(other.cost);
                    inner = inner.max(one.levels).max(other.levels);
                    self.holds(test, 1).then_some(Part::Branch { test, yes, no })?
                }
                Op::Loop => {
                    let (slot, start, count, step) = (self.word()? as usize, self.word()? as i32, self.word()?, self.word()? as i32);
                    let (body, once) = self.block(depth + 1, true)?;
                    cost = cost.saturating_add(once.cost.saturating_mul(u64::from(count)));
                    inner = inner.max(once.levels);
                    let fits = slot >= INPUTS && self.holds(slot, 1) && count <= MAX_ITERATIONS;
                    fits.then_some(Part::Loop { slot, start, count, step, body, once: once.cost })?
                }
                Op::Call => {
                    let index = self.word()? as usize;
                    let callee = self.demands.get(index)?;
                    cost = cost.saturating_add(callee.cost);
                    inner = inner.max(callee.levels + 1);
                    Part::Call(index)
                }
                Op::Exit => loops.then_some(Part::Exit)?,
                Op::Skip => loops.then_some(Part::Skip)?,
                Op::Done => Part::Done,
                op => {
                    let step = self.step(op, word)?;
                    cost = cost.saturating_add(op.cost() * step.count as u64);
                    Part::Plain(step)
                }
            };
            parts.push(part);
        }
    }
}

pub struct Frame {
    pub size: [f32; 2],
    pub time: f32,
    pub arguments: Arguments,
}

pub struct Grid {
    pub columns: usize,
    pub rows: usize,
    pub origin: [f32; 2],
    pub density: [f32; 2],
}

#[derive(Clone, Copy, Debug)]
struct ScalarStep {
    op: Op,
    uniform: bool,
    dst: u16,
    a: u16,
    b: u16,
    c: u16,
}

#[derive(Clone, Copy, Debug)]
enum StraightOp {
    Scalar(ScalarStep),
    Const { dst: u16, bits: u32 },
    Put { dst: u16, src: u16 },
}

#[derive(Debug)]
enum FlatPart {
    Run(Vec<StraightOp>),
    Wide(Step),
    Branch { test: u16, uniform: bool, yes: Vec<FlatPart>, no: Vec<FlatPart> },
    Loop { slot: u16, start: i32, count: u32, step: i32, body: Vec<FlatPart>, once: u64 },
    Call(usize),
    Exit,
    Skip,
    Done,
}

#[derive(Default)]
struct Analysis {
    work: usize,
}

impl Analysis {
    fn charge(&mut self, units: usize) -> Option<()> {
        if units >= MAX_ANALYSIS_WORK - self.work {
            return None;
        }
        self.work += units;
        Some(())
    }
}

fn block_has_div_control(parts: &[Part], varying: &[bool], in_div: bool, analysis: &mut Analysis) -> Option<bool> {
    for part in parts {
        analysis.charge(1)?;
        match part {
            Part::Exit | Part::Skip | Part::Done if in_div => return Some(true),
            Part::Branch { test, yes, no } => {
                analysis.charge(1)?;
                let d = in_div || varying[*test];
                if block_has_div_control(yes, varying, d, analysis)? || block_has_div_control(no, varying, d, analysis)? {
                    return Some(true);
                }
            }
            Part::Loop { body, .. } if block_has_div_control(body, varying, in_div, analysis)? => {
                return Some(true);
            }
            _ => {}
        }
    }
    Some(false)
}

fn mark_varying_block(
    parts: &[Part],
    functions: &[Vec<Part>],
    varying: &mut [bool],
    mut in_div: bool,
    changed: &mut bool,
    analysis: &mut Analysis,
) -> Option<bool> {
    let set_var = |r: usize, varying: &mut [bool], changed: &mut bool| {
        if !varying[r] {
            varying[r] = true;
            *changed = true;
        }
    };
    let mut exited_div = false;
    for part in parts {
        analysis.charge(1)?;
        match part {
            Part::Plain(step) => {
                let Step { op, count, target, from: [a, b, c], strides } = *step;
                analysis.charge(match op {
                    Op::Load | Op::Store => 1 + count * (c + 2),
                    _ => 4 * count,
                })?;
                match op {
                    Op::Const => {}
                    Op::Put => {
                        for i in 0..count {
                            if in_div || varying[a + i * strides[0]] {
                                set_var(target + i, varying, changed);
                            }
                        }
                    }
                    Op::Sample => {
                        for i in 0..4 {
                            set_var(target + i, varying, changed);
                        }
                    }
                    Op::Load => {
                        let idx_var = varying[b];
                        for i in 0..count {
                            let elem_var = idx_var || (0..=c).any(|off| varying[a + off + i]);
                            if elem_var {
                                set_var(target + i, varying, changed);
                            }
                        }
                    }
                    Op::Store => {
                        let idx_var = varying[b];
                        for i in 0..count {
                            if in_div || idx_var || varying[a + i] {
                                for off in 0..=c {
                                    set_var(target + off + i, varying, changed);
                                }
                            }
                        }
                    }
                    Op::Offset => {
                        if varying[a] {
                            set_var(target, varying, changed);
                        }
                    }
                    Op::Dot => {
                        if (0..count).any(|i| varying[a + i] || varying[b + i]) {
                            set_var(target, varying, changed);
                        }
                    }
                    Op::Dfdx | Op::Dfdy => {
                        for i in 0..count {
                            set_var(target + i, varying, changed);
                        }
                    }
                    _ => {
                        let ops = op.operands();
                        for i in 0..count {
                            let mut any_var = false;
                            for k in 0..ops {
                                if varying[step.from[k] + i * strides[k]] {
                                    any_var = true;
                                    break;
                                }
                            }
                            if any_var {
                                set_var(target + i, varying, changed);
                            }
                        }
                    }
                }
            }
            Part::Branch { test, yes, no } => {
                analysis.charge(1)?;
                let d = in_div || varying[*test];
                let y_div = mark_varying_block(yes, functions, varying, d, changed, analysis)?;
                let n_div = mark_varying_block(no, functions, varying, d, changed, analysis)?;
                if y_div || n_div {
                    in_div = true;
                    exited_div = true;
                }
            }
            Part::Loop { slot, body, .. } => {
                let d = in_div || block_has_div_control(body, varying, in_div, analysis)?;
                if d {
                    analysis.charge(1)?;
                    set_var(*slot, varying, changed);
                }
                if mark_varying_block(body, functions, varying, d, changed, analysis)? {
                    in_div = true;
                    exited_div = true;
                }
            }
            Part::Call(index) => {
                mark_varying_block(&functions[*index], functions, varying, in_div, changed, analysis)?;
            }
            Part::Exit | Part::Skip | Part::Done => {
                if in_div {
                    exited_div = true;
                }
            }
        }
    }
    Some(exited_div)
}

fn compute_varying(functions: &[Vec<Part>], varying: &mut [bool], analysis: &mut Analysis) -> Option<()> {
    analysis.charge(6)?;
    varying[..6].fill(true);
    let entry = functions.last()?;
    loop {
        let mut changed = false;
        mark_varying_block(entry, functions, varying, false, &mut changed, analysis)?;
        if !changed {
            return Some(());
        }
    }
}

fn count_writes_block(parts: &[FlatPart], writes: &mut [u32], inside_loop: bool, analysis: &mut Analysis) -> Option<()> {
    let add = if inside_loop { 2 } else { 1 };
    for part in parts {
        analysis.charge(1)?;
        match part {
            FlatPart::Run(ops) => {
                analysis.charge(2 * ops.len())?;
                for op in ops {
                    let dst = match *op {
                        StraightOp::Scalar(s) => s.dst as usize,
                        StraightOp::Const { dst, .. } | StraightOp::Put { dst, .. } => dst as usize,
                    };
                    writes[dst] = writes[dst].saturating_add(add);
                }
            }
            FlatPart::Wide(step) => {
                let end = match step.op {
                    Op::Store => step.target + step.count + step.from[2],
                    Op::Sample => step.target + 4,
                    Op::Dot | Op::Offset | Op::Const => step.target + 1,
                    _ => step.target + step.count,
                };
                analysis.charge(end - step.target)?;
                for value in &mut writes[step.target..end] {
                    *value = value.saturating_add(2);
                }
            }
            FlatPart::Branch { yes, no, .. } => {
                count_writes_block(yes, writes, inside_loop, analysis)?;
                count_writes_block(no, writes, inside_loop, analysis)?;
            }
            FlatPart::Loop { slot, body, .. } => {
                analysis.charge(1)?;
                writes[*slot as usize] = writes[*slot as usize].saturating_add(2);
                count_writes_block(body, writes, true, analysis)?;
            }
            FlatPart::Call(_) | FlatPart::Exit | FlatPart::Skip | FlatPart::Done => {}
        }
    }
    Some(())
}

fn lower_block(parts: &[Part], varying: Option<&[bool]>, analysis: &mut Analysis) -> Option<Vec<FlatPart>> {
    if varying.is_some() {
        analysis.charge(2 * parts.len())?;
    }
    let mut out = Vec::with_capacity(parts.len());
    let mut run = Vec::new();
    let flush = |out: &mut Vec<FlatPart>, run: &mut Vec<StraightOp>| {
        if !run.is_empty() {
            out.push(FlatPart::Run(take(run)));
        }
    };
    for part in parts {
        match part {
            Part::Plain(step) => {
                let Some(varying) = varying else {
                    out.push(FlatPart::Wide(*step));
                    continue;
                };
                let Step { op, count, target, from: [a, b, c], strides } = *step;
                match op {
                    Op::Const => run.push(StraightOp::Const { dst: target as u16, bits: a as u32 }),
                    Op::Put if count <= MAX_SCALARS => {
                        analysis.charge(3 * count)?;
                        for i in 0..count {
                            run.push(StraightOp::Put {
                                dst: (target + i) as u16,
                                src: (a + i * strides[0]) as u16,
                            });
                        }
                    }
                    Op::Load | Op::Store | Op::Offset | Op::Sample | Op::Dot | Op::Dfdx | Op::Dfdy | Op::Put => {
                        flush(&mut out, &mut run);
                        out.push(FlatPart::Wide(*step));
                    }
                    _ if count <= MAX_SCALARS => {
                        analysis.charge(5 * count)?;
                        let n_ops = op.operands();
                        for i in 0..count {
                            let ra = a + i * strides[0];
                            let rb = if n_ops >= 2 { b + i * strides[1] } else { 0 };
                            let rc = if n_ops >= 3 { c + i * strides[2] } else { 0 };
                            let uniform = match n_ops {
                                1 => !varying[ra],
                                2 => !varying[ra] && !varying[rb],
                                3 => !varying[ra] && !varying[rb] && !varying[rc],
                                _ => false,
                            };
                            run.push(StraightOp::Scalar(ScalarStep {
                                op,
                                uniform,
                                dst: (target + i) as u16,
                                a: ra as u16,
                                b: rb as u16,
                                c: rc as u16,
                            }));
                        }
                    }
                    _ => {
                        flush(&mut out, &mut run);
                        out.push(FlatPart::Wide(*step));
                    }
                }
            }
            Part::Branch { test, yes, no } => {
                flush(&mut out, &mut run);
                out.push(FlatPart::Branch {
                    test: *test as u16,
                    uniform: varying.is_some_and(|v| !v[*test]),
                    yes: lower_block(yes, varying, analysis)?,
                    no: lower_block(no, varying, analysis)?,
                });
            }
            Part::Loop { slot, start, count, step, body, once } => {
                flush(&mut out, &mut run);
                out.push(FlatPart::Loop {
                    slot: *slot as u16,
                    start: *start,
                    count: *count,
                    step: *step,
                    body: lower_block(body, varying, analysis)?,
                    once: *once,
                });
            }
            Part::Call(index) => {
                flush(&mut out, &mut run);
                out.push(FlatPart::Call(*index));
            }
            Part::Exit => {
                flush(&mut out, &mut run);
                out.push(FlatPart::Exit);
            }
            Part::Skip => {
                flush(&mut out, &mut run);
                out.push(FlatPart::Skip);
            }
            Part::Done => {
                flush(&mut out, &mut run);
                out.push(FlatPart::Done);
            }
        }
    }
    flush(&mut out, &mut run);
    Some(out)
}

pub struct Program {
    registers: usize,
    result: usize,
    width: usize,
    setup: Vec<FlatPart>,
    functions: Vec<Vec<FlatPart>>,
    pub cost: u64,
    spared: AtomicU64,
}

#[derive(Clone, Copy, Default)]
pub struct Pictures<'a> {
    pub content: Option<&'a Content<'a>>,
    pub source: Option<&'a Content<'a>>,
    pub inputs: [Option<&'a Texture>; 2],
}

struct Machine<'a> {
    program: &'a Program,
    pictures: Pictures<'a>,
    registers: Vec<Lane>,
    spared: u64,
}

#[derive(Default)]
struct Loops {
    left: u16,
    next: u16,
}

fn f(bits: u32) -> f32 {
    f32::from_bits(bits)
}

fn truth(yes: bool) -> u32 {
    if yes { 1_f32.to_bits() } else { 0 }
}

fn low(a: f32, b: f32) -> f32 {
    if b < a { b } else { a }
}

fn high(a: f32, b: f32) -> f32 {
    if b >= a { b } else { a }
}

impl Program {
    pub fn new(words: &[u32]) -> Option<Self> {
        Self::parse(words, &mut Analysis::default())
    }

    fn parse(words: &[u32], analysis: &mut Analysis) -> Option<Self> {
        let [version, registers, result, width, functions, rest @ ..] = words else { return None };
        let (registers, result, width) = (*registers as usize, *result as usize, *width as usize);
        let fits = *version == VERSION
            && words.len() <= MAX_WORDS
            && (INPUTS..=MAX_REGISTERS).contains(&registers)
            && (1..=MAX_FUNCTIONS).contains(&(*functions as usize))
            && matches!(width, 2 | 4);
        let mut reader = Reader { words: rest, registers, demands: Vec::new() };
        if !fits || !reader.holds(result, width) {
            return None;
        }
        let (setup, _) = reader.block(0, false)?;
        if !setup.iter().all(|part| matches!(part, Part::Plain(step) if step.op != Op::Sample)) {
            return None;
        }
        let mut made = Vec::new();
        for _ in 0..*functions {
            let (body, demand) = reader.block(0, false)?;
            if demand.levels > MAX_LEVELS {
                return None;
            }
            made.push(body);
            reader.demands.push(demand);
        }
        let cost = reader.demands.last()?.cost;
        if !reader.words.is_empty() {
            return None;
        }
        let (setup, functions) = match Self::optimize(&setup, &made, registers, analysis) {
            Some(flat) => flat,
            None => (
                lower_block(&setup, None, analysis)?,
                made.iter().map(|f| lower_block(f, None, analysis)).collect::<Option<_>>()?,
            ),
        };
        Some(Self {
            registers,
            result,
            width,
            setup,
            functions,
            cost,
            spared: AtomicU64::new(0),
        })
    }

    fn optimize(
        setup: &[Part],
        made: &[Vec<Part>],
        registers: usize,
        analysis: &mut Analysis,
    ) -> Option<(Vec<FlatPart>, Vec<Vec<FlatPart>>)> {
        analysis.charge(registers)?;
        let mut varying = vec![false; registers];
        let mut flat_setup = lower_block(setup, Some(&varying), analysis)?;
        compute_varying(made, &mut varying, analysis)?;
        let mut flat_functions = made.iter().map(|f| lower_block(f, Some(&varying), analysis)).collect::<Option<Vec<_>>>()?;
        analysis.charge(1)?;
        if !matches!(flat_functions.last()?.first(), Some(FlatPart::Run(_))) {
            return Some((flat_setup, flat_functions));
        }
        analysis.charge(registers)?;
        let mut writes = vec![0u32; registers];
        for f in &flat_functions {
            count_writes_block(f, &mut writes, false, analysis)?;
        }
        analysis.charge(3 * registers + 1)?;
        let mut frozen = vec![false; registers];
        for r in 6..registers {
            frozen[r] = writes[r] == 0;
        }
        let entry = flat_functions.last_mut()?;
        let parts = entry.len();
        if let Some(FlatPart::Run(ops)) = entry.first_mut() {
            let mut prefix = 0;
            for &op in ops.iter() {
                analysis.charge(6)?;
                let (dst, ready) = match op {
                    StraightOp::Const { dst, .. } => (dst, true),
                    StraightOp::Put { dst, src } => (dst, frozen[src as usize]),
                    StraightOp::Scalar(s) => {
                        let n = s.op.operands();
                        (s.dst, s.uniform && frozen[s.a as usize]
                            && (n < 2 || frozen[s.b as usize])
                            && (n < 3 || frozen[s.c as usize]))
                    }
                };
                if !ready || writes[dst as usize] != 1 {
                    break;
                }
                frozen[dst as usize] = true;
                prefix += 1;
            }
            if prefix > 0 {
                analysis.charge(1 + ops.len() + if prefix == ops.len() { parts } else { 0 })?;
                let hoisted = ops.drain(..prefix);
                match flat_setup.last_mut() {
                    Some(FlatPart::Run(setup_ops)) => setup_ops.extend(hoisted),
                    _ => flat_setup.push(FlatPart::Run(hoisted.collect())),
                }
                if ops.is_empty() {
                    entry.remove(0);
                }
            }
        }
        Some((flat_setup, flat_functions))
    }

    pub fn moves_pixels(&self) -> bool {
        self.width == 2
    }

    pub fn work_per_pixel(&self) -> f32 {
        self.cost as f32 / LANES as f32
    }

    pub fn work(&self, columns: usize, rows: usize) -> u64 {
        self.cost.saturating_mul((columns.div_ceil(ACROSS) * rows.div_ceil(LANES / ACROSS)) as u64)
    }

    pub fn work_done(&self, columns: usize, rows: usize) -> f32 {
        self.work(columns, rows).saturating_sub(self.spared.load(Relaxed)) as f32 / LANES as f32
    }

    fn machine<'a>(&'a self, frame: &Frame, grid: &Grid, pictures: Pictures<'a>) -> Machine<'a> {
        let mut machine = Machine { program: self, pictures, registers: vec![[0; LANES]; self.registers], spared: 0 };
        let target: [f32; 2] = from_fn(|i| (frame.size[i] * grid.density[i]).ceil());
        let steady = frame.size.into_iter().chain([frame.time, grid.density[0]]).chain(target).chain(frame.arguments.into_iter().flatten());
        for (register, value) in machine.registers[6..INPUTS].iter_mut().zip(steady) {
            *register = [value.to_bits(); LANES];
        }
        machine.block(&self.setup, ALL, &mut Loops::default());
        machine
    }

    pub fn draw(&self, frame: &Frame, grid: &Grid, pictures: Pictures<'_>, each: impl Fn(Color) -> [u8; 4] + Sync) -> Vec<u8> {
        let mut out = vec![0; grid.columns * grid.rows * 4];
        if out.is_empty() {
            return out;
        }
        self.spared.store(0, Relaxed);
        let pair = grid.columns * 2;
        let total_pairs = grid.rows.div_ceil(2);
        let work = self.work(grid.columns, grid.rows).min(usize::MAX as u64) as usize;
        let n_workers = if self.work(grid.columns, grid.rows) >= PARALLEL_WORK {
            par_workers(work, total_pairs, PARALLEL_WORK as usize, 80_000).min(MAX_THREADS)
        } else {
            1
        };
        let pairs_per_strip = if n_workers < 2 {
            total_pairs.max(1)
        } else {
            (total_pairs / (n_workers * 4)).clamp(2, 16)
        };
        let spared_total = AtomicU64::new(0);
        par_strips_with(
            out.as_chunks_mut::<4>().0.chunks_mut(pair * pairs_per_strip).enumerate(),
            n_workers,
            || self.machine(frame, grid, pictures),
            |machine, (si, chunk)| {
                let first_pair = si * pairs_per_strip;
                let before = machine.spared;
                for (i, rows) in chunk.chunks_mut(pair).enumerate() {
                    machine.rows(grid, (first_pair + i) * 2, rows, &each);
                }
                let delta = machine.spared - before;
                if delta > 0 {
                    spared_total.fetch_add(delta, Relaxed);
                }
            },
        );
        self.spared.store(spared_total.load(Relaxed), Relaxed);
        out
    }
}

pub fn in_parts(out: &mut [[u8; 4]], row: usize, is_large: bool, paint: impl Fn(usize, &mut [[u8; 4]]) + Sync) {
    let total_rows = out.len().div_ceil(row);
    let n_workers = if is_large && total_rows > 1 {
        std::thread::available_parallelism().map_or(1, usize::from).min(MAX_THREADS).min(total_rows)
    } else {
        1
    };
    let strip = if n_workers < 2 {
        total_rows.max(1)
    } else {
        (total_rows / (n_workers * 4)).clamp(2, 32)
    };
    par_strips(out.chunks_mut(row * strip).enumerate(), n_workers, |(i, part)| {
        paint(i * strip, part);
    });
}

impl Machine<'_> {
    fn rows(&mut self, grid: &Grid, top: usize, out: &mut [[u8; 4]], each: &impl Fn(Color) -> [u8; 4]) {
        let cols = grid.columns;
        let ox = grid.origin[0];
        let oy = grid.origin[1];
        let dx = grid.density[0];
        let dy = grid.density[1];
        let y0 = (top as f32 + 0.5 - oy) / dy;
        let y1 = ((top + 1) as f32 + 0.5 - oy) / dy;
        let y_bits0 = y0.to_bits();
        let y_bits1 = y1.to_bits();
        let y_lane: Lane = [
            y_bits0, y_bits0, y_bits0, y_bits0, y_bits0, y_bits0, y_bits0, y_bits0,
            y_bits1, y_bits1, y_bits1, y_bits1, y_bits1, y_bits1, y_bits1, y_bits1,
        ];
        let content_same = self.pictures.content.and_then(|content| {
            let skipped = content.origin[1] - oy;
            let same = content.columns == cols
                && content.density == grid.density
                && content.origin[0] == ox
                && skipped >= 0.
                && skipped.fract() == 0.;
            same.then_some((content, top + skipped as usize))
        });
        let entry = self.program.functions.len() - 1;
        let res_base = self.program.result;
        let res_w = self.program.width;
        for left in (0..cols).step_by(ACROSS) {
            let mut x_lane = [0u32; LANES];
            for k in 0..ACROSS {
                let xb = (((left + k) as f32 + 0.5 - ox) / dx).to_bits();
                x_lane[k] = xb;
                x_lane[k + ACROSS] = xb;
            }
            self.registers[0] = x_lane;
            self.registers[1] = y_lane;
            if let Some((content, sy0)) = content_same {
                let mut r_lane = [0u32; LANES];
                let mut g_lane = [0u32; LANES];
                let mut b_lane = [0u32; LANES];
                let mut a_lane = [0u32; LANES];
                let sy1 = sy0 + 1;
                let row0 = if sy0 < content.rows { &content.pixels[sy0 * cols..(sy0 + 1) * cols] } else { &[] };
                let row1 = if sy1 < content.rows { &content.pixels[sy1 * cols..(sy1 + 1) * cols] } else { &[] };
                let max_k = ACROSS.min(cols - left);
                if !row0.is_empty() {
                    for k in 0..max_k {
                        let [r, g, b, a] = row0[left + k];
                        r_lane[k] = U8_NORM[usize::from(r)].to_bits();
                        g_lane[k] = U8_NORM[usize::from(g)].to_bits();
                        b_lane[k] = U8_NORM[usize::from(b)].to_bits();
                        a_lane[k] = U8_NORM[usize::from(a)].to_bits();
                    }
                }
                if !row1.is_empty() {
                    for k in 0..max_k {
                        let [r, g, b, a] = row1[left + k];
                        r_lane[k + ACROSS] = U8_NORM[usize::from(r)].to_bits();
                        g_lane[k + ACROSS] = U8_NORM[usize::from(g)].to_bits();
                        b_lane[k + ACROSS] = U8_NORM[usize::from(b)].to_bits();
                        a_lane[k + ACROSS] = U8_NORM[usize::from(a)].to_bits();
                    }
                }
                self.registers[2] = r_lane;
                self.registers[3] = g_lane;
                self.registers[4] = b_lane;
                self.registers[5] = a_lane;
            } else if let Some(content) = self.pictures.content {
                let mut r_lane = [0u32; LANES];
                let mut g_lane = [0u32; LANES];
                let mut b_lane = [0u32; LANES];
                let mut a_lane = [0u32; LANES];
                for lane in 0..LANES {
                    let c = content.sample([f(x_lane[lane]), f(y_lane[lane])]);
                    r_lane[lane] = c[0].to_bits();
                    g_lane[lane] = c[1].to_bits();
                    b_lane[lane] = c[2].to_bits();
                    a_lane[lane] = c[3].to_bits();
                }
                self.registers[2] = r_lane;
                self.registers[3] = g_lane;
                self.registers[4] = b_lane;
                self.registers[5] = a_lane;
            }
            self.call(entry, ALL);
            let r0 = self.registers[res_base];
            let r1 = self.registers[res_base + 1];
            let r2 = if res_w > 2 { self.registers[res_base + 2] } else { [0; LANES] };
            let r3 = if res_w > 3 { self.registers[res_base + 3] } else { [0; LANES] };
            let max_k = ACROSS.min(cols - left);
            let row0_out = &mut out[left..left + max_k];
            for (k, pixel) in row0_out.iter_mut().enumerate() {
                *pixel = each([f(r0[k]), f(r1[k]), f(r2[k]), f(r3[k])]);
            }
            if out.len() > cols {
                let row1_out = &mut out[cols + left..cols + left + max_k];
                for (k, pixel) in row1_out.iter_mut().enumerate() {
                    let lane = k + ACROSS;
                    *pixel = each([f(r0[lane]), f(r1[lane]), f(r2[lane]), f(r3[lane])]);
                }
            }
        }
    }

    fn call(&mut self, index: usize, active: u16) {
        let program = self.program;
        self.block(&program.functions[index], active, &mut Loops::default());
    }

    fn mask(&self, register: usize) -> u16 {
        let reg = &self.registers[register];
        let mut m = 0u16;
        for (lane, &v) in reg.iter().enumerate() {
            m |= u16::from(f(v) != 0.) << lane;
        }
        m
    }

    #[inline(always)]
    fn put(&mut self, target: usize, value: Lane, active: u16) {
        let held = &mut self.registers[target];
        if active == ALL {
            *held = value;
        } else {
            for lane in 0..LANES {
                if (active >> lane) & 1 == 1 {
                    held[lane] = value[lane];
                }
            }
        }
    }

    fn block(&mut self, parts: &[FlatPart], mut active: u16, loops: &mut Loops) -> u16 {
        for part in parts {
            if active == 0 {
                return 0;
            }
            match part {
                FlatPart::Run(ops) => self.exec_run(ops, active),
                FlatPart::Wide(step) => self.step(step, active),
                FlatPart::Branch { test, uniform, yes, no } => {
                    if *uniform {
                        if f(self.registers[*test as usize][0]) != 0. {
                            active = self.block(yes, active, loops);
                        } else {
                            active = self.block(no, active, loops);
                        }
                    } else {
                        let chosen = self.mask(*test as usize) & active;
                        active = self.block(yes, chosen, loops) | self.block(no, active & !chosen, loops);
                    }
                }
                FlatPart::Loop { slot, start, count, step, body, once } => {
                    let mut own = Loops::default();
                    for i in 0..*count {
                        if active == 0 {
                            self.spared += u64::from(count - i) * once;
                            break;
                        }
                        self.put(*slot as usize, [start.wrapping_add((i as i32).wrapping_mul(*step)) as u32; LANES], active);
                        active = self.block(body, active, &mut own) | take(&mut own.next);
                    }
                    active |= own.left;
                }
                FlatPart::Call(index) => self.call(*index, active),
                FlatPart::Exit => {
                    loops.left |= active;
                    return 0;
                }
                FlatPart::Skip => {
                    loops.next |= active;
                    return 0;
                }
                FlatPart::Done => return 0,
            }
        }
        active
    }

    #[inline(never)]
    fn exec_run(&mut self, ops: &[StraightOp], active: u16) {
        for &inst in ops {
            match inst {
                StraightOp::Const { dst, bits } => {
                    self.registers[dst as usize] = [bits; LANES];
                }
                StraightOp::Put { dst, src } => {
                    let val = self.registers[src as usize];
                    self.put(dst as usize, val, active);
                }
                StraightOp::Scalar(step) => {
                    let dst = step.dst as usize;
                    let a = step.a as usize;
                    let b = step.b as usize;
                    let c = step.c as usize;
                    if step.uniform {
                        self.exec_uniform_scalar(step);
                        continue;
                    }
                    match step.op {
                        Op::Copy => self.registers[dst] = self.registers[a],
                        Op::Add => {
                            let ra = self.registers[a];
                            let rb = self.registers[b];
                            let out = &mut self.registers[dst];
                            for lane in 0..LANES {
                                out[lane] = (f(ra[lane]) + f(rb[lane])).to_bits();
                            }
                        }
                        Op::Subtract => {
                            let ra = self.registers[a];
                            let rb = self.registers[b];
                            let out = &mut self.registers[dst];
                            for lane in 0..LANES {
                                out[lane] = (f(ra[lane]) - f(rb[lane])).to_bits();
                            }
                        }
                        Op::Multiply => {
                            let ra = self.registers[a];
                            let rb = self.registers[b];
                            let out = &mut self.registers[dst];
                            for lane in 0..LANES {
                                out[lane] = (f(ra[lane]) * f(rb[lane])).to_bits();
                            }
                        }
                        Op::Divide => {
                            let ra = self.registers[a];
                            let rb = self.registers[b];
                            let out = &mut self.registers[dst];
                            for lane in 0..LANES {
                                out[lane] = (f(ra[lane]) / f(rb[lane])).to_bits();
                            }
                        }
                        Op::Fma => {
                            let ra = self.registers[a];
                            let rb = self.registers[b];
                            let rc = self.registers[c];
                            let out = &mut self.registers[dst];
                            for lane in 0..LANES {
                                out[lane] = (f(ra[lane]) * f(rb[lane]) + f(rc[lane])).to_bits();
                            }
                        }
                        Op::Mix => {
                            let ra = self.registers[a];
                            let rb = self.registers[b];
                            let rc = self.registers[c];
                            let out = &mut self.registers[dst];
                            for lane in 0..LANES {
                                let x = f(ra[lane]);
                                out[lane] = (x + (f(rb[lane]) - x) * f(rc[lane])).to_bits();
                            }
                        }
                        Op::Clamp => {
                            let ra = self.registers[a];
                            let rb = self.registers[b];
                            let rc = self.registers[c];
                            let out = &mut self.registers[dst];
                            for lane in 0..LANES {
                                out[lane] = low(high(f(ra[lane]), f(rb[lane])), f(rc[lane])).to_bits();
                            }
                        }
                        Op::Smoothstep => {
                            let ra = self.registers[a];
                            let rb = self.registers[b];
                            let rc = self.registers[c];
                            let out = &mut self.registers[dst];
                            for lane in 0..LANES {
                                let from = f(ra[lane]);
                                let t = low(high((f(rc[lane]) - from) / (f(rb[lane]) - from), 0.), 1.);
                                out[lane] = (t * t * (3. - 2. * t)).to_bits();
                            }
                        }
                        Op::Less => {
                            let ra = self.registers[a];
                            let rb = self.registers[b];
                            let out = &mut self.registers[dst];
                            for lane in 0..LANES {
                                out[lane] = truth(f(ra[lane]) < f(rb[lane]));
                            }
                        }
                        Op::Select => {
                            let ra = self.registers[a];
                            let rb = self.registers[b];
                            let rc = self.registers[c];
                            let out = &mut self.registers[dst];
                            for lane in 0..LANES {
                                out[lane] = if f(rc[lane]) != 0. { ra[lane] } else { rb[lane] };
                            }
                        }
                        Op::Sqrt => {
                            let ra = self.registers[a];
                            let out = &mut self.registers[dst];
                            for lane in 0..LANES {
                                out[lane] = f(ra[lane]).sqrt().to_bits();
                            }
                        }
                        _ => self.exec_cold_scalar(step),
                    }
                }
            }
        }
    }

    #[inline(never)]
    fn exec_uniform_scalar(&mut self, step: ScalarStep) {
        let dst = step.dst as usize;
        let va = self.registers[step.a as usize][0];
        let vb = self.registers[step.b as usize][0];
        let vc = self.registers[step.c as usize][0];
        let r = match step.op {
            Op::Copy => va,
            Op::Select => if f(vc) != 0. { va } else { vb },
            Op::Negate => (-f(va)).to_bits(),
            Op::NegateInt => va.wrapping_neg(),
            Op::Not => truth(f(va) == 0.),
            Op::BitNot => !va,
            Op::FloatToInt => f(va).min(2_147_483_520.) as i32 as u32 & if f(va).is_nan() { 0 } else { u32::MAX },
            Op::FloatToUint => f(va).min(4_294_967_040.) as u32 & if f(va).is_nan() { 0 } else { u32::MAX },
            Op::IntToFloat => (va as i32 as f32).to_bits(),
            Op::UintToFloat => (va as f32).to_bits(),
            Op::BoolToInt => u32::from(f(va) != 0.),
            Op::Add => (f(va) + f(vb)).to_bits(),
            Op::Subtract => (f(va) - f(vb)).to_bits(),
            Op::Multiply => (f(va) * f(vb)).to_bits(),
            Op::Divide => (f(va) / f(vb)).to_bits(),
            Op::AddInt => va.wrapping_add(vb),
            Op::SubtractInt => va.wrapping_sub(vb),
            Op::MultiplyInt => va.wrapping_mul(vb),
            Op::DivideInt => (va as i32).checked_div(vb as i32).map_or(va, |v| v as u32),
            Op::DivideUint => va.checked_div(vb).unwrap_or(va),
            Op::RemainderInt => (va as i32).checked_rem(vb as i32).unwrap_or(0) as u32,
            Op::RemainderUint => va.checked_rem(vb).unwrap_or(0),
            Op::Less => truth(f(va) < f(vb)),
            Op::LessEqual => truth(f(va) <= f(vb)),
            Op::Equal => truth(f(va) == f(vb)),
            Op::NotEqual => truth(f(va) != f(vb)),
            Op::LessInt => truth((va as i32) < vb as i32),
            Op::LessEqualInt => truth(va as i32 <= vb as i32),
            Op::LessUint => truth(va < vb),
            Op::LessEqualUint => truth(va <= vb),
            Op::BitEqual => truth(va == vb),
            Op::BitNotEqual => truth(va != vb),
            Op::And => truth(f(va) != 0. && f(vb) != 0.),
            Op::Or => truth(f(va) != 0. || f(vb) != 0.),
            Op::BitAnd => va & vb,
            Op::BitOr => va | vb,
            Op::BitXor => va ^ vb,
            Op::ShiftLeft => va.wrapping_shl(vb),
            Op::ShiftRightInt => (va as i32).wrapping_shr(vb) as u32,
            Op::ShiftRightUint => va.wrapping_shr(vb),
            Op::Min => low(f(va), f(vb)).to_bits(),
            Op::Max => high(f(va), f(vb)).to_bits(),
            Op::MinInt => (va as i32).min(vb as i32) as u32,
            Op::MaxInt => (va as i32).max(vb as i32) as u32,
            Op::MinUint => va.min(vb),
            Op::MaxUint => va.max(vb),
            Op::AbsInt => (va as i32).wrapping_abs() as u32,
            Op::Abs => f(va).abs().to_bits(),
            Op::Sign => {
                let x = f(va);
                (if x > 0. { 1.0_f32 } else if x < 0. { -1.0_f32 } else { 0.0_f32 }).to_bits()
            }
            Op::Floor => f(va).floor().to_bits(),
            Op::Ceil => f(va).ceil().to_bits(),
            Op::Round => f(va).round().to_bits(),
            Op::Trunc => f(va).trunc().to_bits(),
            Op::Sqrt => f(va).sqrt().to_bits(),
            Op::Exp => f(va).exp().to_bits(),
            Op::Exp2 => f(va).exp2().to_bits(),
            Op::Log => f(va).ln().to_bits(),
            Op::Log2 => f(va).log2().to_bits(),
            Op::Sin => f(va).sin().to_bits(),
            Op::Cos => f(va).cos().to_bits(),
            Op::Tan => f(va).tan().to_bits(),
            Op::Asin => f(va).asin().to_bits(),
            Op::Acos => f(va).acos().to_bits(),
            Op::Atan => f(va).atan().to_bits(),
            Op::Sinh => f(va).sinh().to_bits(),
            Op::Cosh => f(va).cosh().to_bits(),
            Op::Tanh => f(va).tanh().to_bits(),
            Op::Pow => f(va).powf(f(vb)).to_bits(),
            Op::Atan2 => f(va).atan2(f(vb)).to_bits(),
            Op::Clamp => low(high(f(va), f(vb)), f(vc)).to_bits(),
            Op::Mix => (f(va) + (f(vb) - f(va)) * f(vc)).to_bits(),
            Op::Fma => (f(va) * f(vb) + f(vc)).to_bits(),
            Op::Smoothstep => {
                let t = low(high((f(vc) - f(va)) / (f(vb) - f(va)), 0.), 1.);
                (t * t * (3. - 2. * t)).to_bits()
            }
            _ => return,
        };
        self.registers[dst] = [r; LANES];
    }

    #[inline(never)]
    fn exec_cold_scalar(&mut self, step: ScalarStep) {
        let dst = step.dst as usize;
        let a = step.a as usize;
        let b = step.b as usize;
        macro_rules! u1 {
            ($e:expr) => {{
                let ra = self.registers[a];
                let out = &mut self.registers[dst];
                for lane in 0..LANES {
                    out[lane] = ($e)(ra[lane]);
                }
            }};
        }
        macro_rules! f1 {
            ($e:expr) => {{
                let ra = self.registers[a];
                let out = &mut self.registers[dst];
                for lane in 0..LANES {
                    out[lane] = ($e)(f(ra[lane])).to_bits();
                }
            }};
        }
        macro_rules! u2 {
            ($e:expr) => {{
                let ra = self.registers[a];
                let rb = self.registers[b];
                let out = &mut self.registers[dst];
                for lane in 0..LANES {
                    out[lane] = ($e)(ra[lane], rb[lane]);
                }
            }};
        }
        macro_rules! f2 {
            ($e:expr) => {{
                let ra = self.registers[a];
                let rb = self.registers[b];
                let out = &mut self.registers[dst];
                for lane in 0..LANES {
                    out[lane] = ($e)(f(ra[lane]), f(rb[lane])).to_bits();
                }
            }};
        }
        match step.op {
            Op::Negate => f1!(|x: f32| -x),
            Op::NegateInt => u1!(u32::wrapping_neg),
            Op::Not => u1!(|x: u32| truth(f(x) == 0.)),
            Op::BitNot => u1!(|x: u32| !x),
            Op::FloatToInt => u1!(|x: u32| f(x).min(2_147_483_520.) as i32 as u32 & if f(x).is_nan() { 0 } else { u32::MAX }),
            Op::FloatToUint => u1!(|x: u32| f(x).min(4_294_967_040.) as u32 & if f(x).is_nan() { 0 } else { u32::MAX }),
            Op::IntToFloat => u1!(|x: u32| (x as i32 as f32).to_bits()),
            Op::UintToFloat => u1!(|x: u32| (x as f32).to_bits()),
            Op::BoolToInt => u1!(|x: u32| u32::from(f(x) != 0.)),
            Op::AddInt => u2!(u32::wrapping_add),
            Op::SubtractInt => u2!(u32::wrapping_sub),
            Op::MultiplyInt => u2!(u32::wrapping_mul),
            Op::DivideInt => u2!(|x: u32, y: u32| (x as i32).checked_div(y as i32).map_or(x, |v| v as u32)),
            Op::DivideUint => u2!(|x: u32, y: u32| x.checked_div(y).unwrap_or(x)),
            Op::RemainderInt => u2!(|x: u32, y: u32| (x as i32).checked_rem(y as i32).unwrap_or(0) as u32),
            Op::RemainderUint => u2!(|x: u32, y: u32| x.checked_rem(y).unwrap_or(0)),
            Op::LessEqual => u2!(|x: u32, y: u32| truth(f(x) <= f(y))),
            Op::Equal => u2!(|x: u32, y: u32| truth(f(x) == f(y))),
            Op::NotEqual => u2!(|x: u32, y: u32| truth(f(x) != f(y))),
            Op::LessInt => u2!(|x: u32, y: u32| truth((x as i32) < y as i32)),
            Op::LessEqualInt => u2!(|x: u32, y: u32| truth(x as i32 <= y as i32)),
            Op::LessUint => u2!(|x: u32, y: u32| truth(x < y)),
            Op::LessEqualUint => u2!(|x: u32, y: u32| truth(x <= y)),
            Op::BitEqual => u2!(|x: u32, y: u32| truth(x == y)),
            Op::BitNotEqual => u2!(|x: u32, y: u32| truth(x != y)),
            Op::And => u2!(|x: u32, y: u32| truth(f(x) != 0. && f(y) != 0.)),
            Op::Or => u2!(|x: u32, y: u32| truth(f(x) != 0. || f(y) != 0.)),
            Op::BitAnd => u2!(|x: u32, y: u32| x & y),
            Op::BitOr => u2!(|x: u32, y: u32| x | y),
            Op::BitXor => u2!(|x: u32, y: u32| x ^ y),
            Op::ShiftLeft => u2!(u32::wrapping_shl),
            Op::ShiftRightInt => u2!(|x: u32, y: u32| (x as i32).wrapping_shr(y) as u32),
            Op::ShiftRightUint => u2!(u32::wrapping_shr),
            Op::Min => f2!(low),
            Op::Max => f2!(high),
            Op::MinInt => u2!(|x: u32, y: u32| (x as i32).min(y as i32) as u32),
            Op::MaxInt => u2!(|x: u32, y: u32| (x as i32).max(y as i32) as u32),
            Op::MinUint => u2!(u32::min),
            Op::MaxUint => u2!(u32::max),
            Op::AbsInt => u1!(|x: u32| (x as i32).wrapping_abs() as u32),
            Op::Abs => f1!(f32::abs),
            Op::Sign => f1!(|x: f32| if x > 0. { 1.0_f32 } else if x < 0. { -1.0_f32 } else { 0.0_f32 }),
            Op::Floor => f1!(f32::floor),
            Op::Ceil => f1!(f32::ceil),
            Op::Round => f1!(f32::round),
            Op::Trunc => f1!(f32::trunc),
            Op::Exp => f1!(f32::exp),
            Op::Exp2 => f1!(f32::exp2),
            Op::Log => f1!(f32::ln),
            Op::Log2 => f1!(f32::log2),
            Op::Sin => f1!(f32::sin),
            Op::Cos => f1!(f32::cos),
            Op::Tan => f1!(f32::tan),
            Op::Asin => f1!(f32::asin),
            Op::Acos => f1!(f32::acos),
            Op::Atan => f1!(f32::atan),
            Op::Sinh => f1!(f32::sinh),
            Op::Cosh => f1!(f32::cosh),
            Op::Tanh => f1!(f32::tanh),
            Op::Pow => f2!(f32::powf),
            Op::Atan2 => f2!(f32::atan2),
            _ => {}
        }
    }

    fn one(&mut self, step: &Step, change: impl Fn(u32) -> u32) {
        for i in 0..step.count {
            let a = self.registers[step.from[0] + i * step.strides[0]];
            self.registers[step.target + i] = a.map(&change);
        }
    }

    fn two(&mut self, step: &Step, change: impl Fn(u32, u32) -> u32) {
        for i in 0..step.count {
            let [a, b]: [Lane; 2] = from_fn(|k| self.registers[step.from[k] + i * step.strides[k]]);
            self.registers[step.target + i] = from_fn(|lane| change(a[lane], b[lane]));
        }
    }

    fn three(&mut self, step: &Step, change: impl Fn(u32, u32, u32) -> u32) {
        for i in 0..step.count {
            let [a, b, c]: [Lane; 3] = from_fn(|k| self.registers[step.from[k] + i * step.strides[k]]);
            self.registers[step.target + i] = from_fn(|lane| change(a[lane], b[lane], c[lane]));
        }
    }

    fn float(&mut self, step: &Step, change: impl Fn(f32) -> f32) {
        self.one(step, |a| change(f(a)).to_bits());
    }

    fn floats(&mut self, step: &Step, change: impl Fn(f32, f32) -> f32) {
        self.two(step, |a, b| change(f(a), f(b)).to_bits());
    }

    #[inline(never)]
    fn step(&mut self, step: &Step, active: u16) {
        let Step { count, target, from: [a, b, c], .. } = *step;
        match step.op {
            Op::Const => self.registers[target] = [a as u32; LANES],
            Op::Copy => self.one(step, |a| a),
            Op::Put => {
                for i in 0..count {
                    self.put(target + i, self.registers[a + i * step.strides[0]], active);
                }
            }
            Op::Offset => {
                let (last, width, unsigned) = (b as u32 - 1, c as u32, step.strides[0] == 1);
                self.registers[target] = self.registers[a].map(|v| if unsigned { v.min(last) } else { (v as i32).clamp(0, last as i32) as u32 } * width);
            }
            Op::Load => {
                let places = self.registers[b].map(|v| (v as usize).min(c));
                for i in 0..count {
                    self.registers[target + i] = from_fn(|lane| self.registers[a + places[lane] + i][lane]);
                }
            }
            Op::Store => {
                let places = self.registers[b].map(|v| (v as usize).min(c));
                for i in 0..count {
                    let value = self.registers[a + i];
                    for lane in 0..LANES {
                        if active >> lane & 1 == 1 {
                            self.registers[target + places[lane] + i][lane] = value[lane];
                        }
                    }
                }
            }
            Op::Sample => {
                let x = self.registers[a];
                let y = self.registers[a + 1];
                let mut r0 = [0u32; LANES];
                let mut r1 = [0u32; LANES];
                let mut r2 = [0u32; LANES];
                let mut r3 = [0u32; LANES];
                match b {
                    0 | 1 => {
                        if let Some(src) = if b == 0 { self.pictures.content } else { self.pictures.source } {
                            for lane in 0..LANES {
                                if (active >> lane) & 1 == 1 {
                                    let col = src.sample([f(x[lane]), f(y[lane])]);
                                    r0[lane] = col[0].to_bits();
                                    r1[lane] = col[1].to_bits();
                                    r2[lane] = col[2].to_bits();
                                    r3[lane] = col[3].to_bits();
                                }
                            }
                        }
                    }
                    _ => {
                        if let Some(input) = self.pictures.inputs[b - 2] {
                            let reduced = input.is_reduced();
                            if !reduced {
                                for lane in 0..LANES {
                                    if (active >> lane) & 1 == 1 {
                                        let col = input.sample([f(x[lane]), f(y[lane])], 0.);
                                        r0[lane] = col[0].to_bits();
                                        r1[lane] = col[1].to_bits();
                                        r2[lane] = col[2].to_bits();
                                        r3[lane] = col[3].to_bits();
                                    }
                                }
                            } else if let Some(level_reg) = c.checked_sub(1) {
                                let lv = self.registers[level_reg];
                                for lane in 0..LANES {
                                    if (active >> lane) & 1 == 1 {
                                        let col = input.sample([f(x[lane]), f(y[lane])], f(lv[lane]));
                                        r0[lane] = col[0].to_bits();
                                        r1[lane] = col[1].to_bits();
                                        r2[lane] = col[2].to_bits();
                                        r3[lane] = col[3].to_bits();
                                    }
                                }
                            } else {
                                let xs: [f32; LANES] = from_fn(|l| f(x[l]));
                                let ys: [f32; LANES] = from_fn(|l| f(y[l]));
                                let [sw, sh] = input.sides();
                                let dx_sq: [f32; 8] = from_fn(|p| {
                                    let ux = (xs[p * 2 + 1] - xs[p * 2]) * sw;
                                    let uy = (ys[p * 2 + 1] - ys[p * 2]) * sh;
                                    ux * ux + uy * uy
                                });
                                let dy_sq: [f32; 8] = from_fn(|k| {
                                    let vx = (xs[k + ACROSS] - xs[k]) * sw;
                                    let vy = (ys[k + ACROSS] - ys[k]) * sh;
                                    vx * vx + vy * vy
                                });
                                for lane in 0..LANES {
                                    if (active >> lane) & 1 == 1 {
                                        let lvl = 0.5 * dx_sq[lane >> 1].max(dy_sq[lane & 7]).log2();
                                        let col = input.sample([xs[lane], ys[lane]], lvl);
                                        r0[lane] = col[0].to_bits();
                                        r1[lane] = col[1].to_bits();
                                        r2[lane] = col[2].to_bits();
                                        r3[lane] = col[3].to_bits();
                                    }
                                }
                            }
                        }
                    }
                }
                self.registers[target] = r0;
                self.registers[target + 1] = r1;
                self.registers[target + 2] = r2;
                self.registers[target + 3] = r3;
            }
            Op::Select => self.three(step, |a, b, test| if f(test) != 0. { a } else { b }),
            Op::Negate => self.float(step, |a| -a),
            Op::NegateInt => self.one(step, u32::wrapping_neg),
            Op::Not => self.one(step, |a| truth(f(a) == 0.)),
            Op::BitNot => self.one(step, |a| !a),
            Op::FloatToInt => self.one(step, |a| f(a).min(2_147_483_520.) as i32 as u32 & if f(a).is_nan() { 0 } else { u32::MAX }),
            Op::FloatToUint => self.one(step, |a| f(a).min(4_294_967_040.) as u32 & if f(a).is_nan() { 0 } else { u32::MAX }),
            Op::IntToFloat => self.one(step, |a| (a as i32 as f32).to_bits()),
            Op::UintToFloat => self.one(step, |a| (a as f32).to_bits()),
            Op::BoolToInt => self.one(step, |a| u32::from(f(a) != 0.)),
            Op::Add => self.floats(step, |a, b| a + b),
            Op::Subtract => self.floats(step, |a, b| a - b),
            Op::Multiply => self.floats(step, |a, b| a * b),
            Op::Divide => self.floats(step, |a, b| a / b),
            Op::AddInt => self.two(step, u32::wrapping_add),
            Op::SubtractInt => self.two(step, u32::wrapping_sub),
            Op::MultiplyInt => self.two(step, u32::wrapping_mul),
            Op::DivideInt => self.two(step, |a, b| (a as i32).checked_div(b as i32).map_or(a, |v| v as u32)),
            Op::DivideUint => self.two(step, |a, b| a.checked_div(b).unwrap_or(a)),
            Op::RemainderInt => self.two(step, |a, b| (a as i32).checked_rem(b as i32).unwrap_or(0) as u32),
            Op::RemainderUint => self.two(step, |a, b| a.checked_rem(b).unwrap_or(0)),
            Op::Less => self.two(step, |a, b| truth(f(a) < f(b))),
            Op::LessEqual => self.two(step, |a, b| truth(f(a) <= f(b))),
            Op::Equal => self.two(step, |a, b| truth(f(a) == f(b))),
            Op::NotEqual => self.two(step, |a, b| truth(f(a) != f(b))),
            Op::LessInt => self.two(step, |a, b| truth((a as i32) < b as i32)),
            Op::LessEqualInt => self.two(step, |a, b| truth(a as i32 <= b as i32)),
            Op::LessUint => self.two(step, |a, b| truth(a < b)),
            Op::LessEqualUint => self.two(step, |a, b| truth(a <= b)),
            Op::BitEqual => self.two(step, |a, b| truth(a == b)),
            Op::BitNotEqual => self.two(step, |a, b| truth(a != b)),
            Op::And => self.two(step, |a, b| truth(f(a) != 0. && f(b) != 0.)),
            Op::Or => self.two(step, |a, b| truth(f(a) != 0. || f(b) != 0.)),
            Op::BitAnd => self.two(step, |a, b| a & b),
            Op::BitOr => self.two(step, |a, b| a | b),
            Op::BitXor => self.two(step, |a, b| a ^ b),
            Op::ShiftLeft => self.two(step, u32::wrapping_shl),
            Op::ShiftRightInt => self.two(step, |a, b| (a as i32).wrapping_shr(b) as u32),
            Op::ShiftRightUint => self.two(step, u32::wrapping_shr),
            Op::Min => self.floats(step, low),
            Op::Max => self.floats(step, high),
            Op::MinInt => self.two(step, |a, b| (a as i32).min(b as i32) as u32),
            Op::MaxInt => self.two(step, |a, b| (a as i32).max(b as i32) as u32),
            Op::MinUint => self.two(step, u32::min),
            Op::MaxUint => self.two(step, u32::max),
            Op::AbsInt => self.one(step, |a| (a as i32).wrapping_abs() as u32),
            Op::Abs => self.float(step, f32::abs),
            Op::Sign => self.float(step, |a| if a > 0. { 1. } else if a < 0. { -1. } else { 0. }),
            Op::Floor => self.float(step, f32::floor),
            Op::Ceil => self.float(step, f32::ceil),
            Op::Round => self.float(step, f32::round),
            Op::Trunc => self.float(step, f32::trunc),
            Op::Sqrt => self.float(step, f32::sqrt),
            Op::Exp => self.float(step, f32::exp),
            Op::Exp2 => self.float(step, f32::exp2),
            Op::Log => self.float(step, f32::ln),
            Op::Log2 => self.float(step, f32::log2),
            Op::Sin => self.float(step, f32::sin),
            Op::Cos => self.float(step, f32::cos),
            Op::Tan => self.float(step, f32::tan),
            Op::Asin => self.float(step, f32::asin),
            Op::Acos => self.float(step, f32::acos),
            Op::Atan => self.float(step, f32::atan),
            Op::Sinh => self.float(step, f32::sinh),
            Op::Cosh => self.float(step, f32::cosh),
            Op::Tanh => self.float(step, f32::tanh),
            Op::Pow => self.floats(step, f32::powf),
            Op::Atan2 => self.floats(step, f32::atan2),
            Op::Clamp => self.three(step, |v, from, to| low(high(f(v), f(from)), f(to)).to_bits()),
            Op::Mix => self.three(step, |a, b, share| (f(a) + (f(b) - f(a)) * f(share)).to_bits()),
            Op::Fma => self.three(step, |a, b, c| (f(a) * f(b) + f(c)).to_bits()),
            Op::Smoothstep => self.three(step, |from, to, v| {
                let t = low(high((f(v) - f(from)) / (f(to) - f(from)), 0.), 1.);
                (t * t * (3. - 2. * t)).to_bits()
            }),
            Op::Dot => {
                let mut sum = [0_f32; LANES];
                for i in 0..count {
                    let (x, y) = (self.registers[a + i], self.registers[b + i]);
                    for lane in 0..LANES {
                        sum[lane] += f(x[lane]) * f(y[lane]);
                    }
                }
                self.registers[target] = sum.map(f32::to_bits);
            }
            Op::Dfdx => self.across(step, |lane| (lane & !1, lane | 1)),
            Op::Dfdy => self.across(step, |lane| (lane % ACROSS, lane % ACROSS + ACROSS)),
            Op::Branch | Op::Loop | Op::Call | Op::Exit | Op::Skip | Op::Done | Op::End => {}
        }
    }

    fn across(&mut self, step: &Step, pair: impl Fn(usize) -> (usize, usize)) {
        for i in 0..step.count {
            let a = self.registers[step.from[0] + i * step.strides[0]];
            self.registers[step.target + i] = from_fn(|lane| {
                let (from, to) = pair(lane);
                (f(a[to]) - f(a[from])).to_bits()
            });
        }
    }
}


pub const MAX_WORK: u64 = 40_000_000;
pub const MOST_EFFECT_WORK: f32 = 240.;

pub fn draw_program(
    program: &Program,
    frame: &Frame,
    grid: &Grid,
    pictures: Pictures<'_>,
    each: impl Fn(Color) -> Color + Sync,
    swaps: bool,
    covers: bool,
) -> Option<Vec<u8>> {
    (program.work(grid.columns, grid.rows) <= MAX_WORK).then(|| {
        program.draw(frame, grid, pictures, |color| {
            let [r, g, b, a] = each(color).map(|v| round_channel(v.clamp(0., 1.) * 255.));
            let most = if covers { a } else { 255 };
            let [r, g, b] = [r.min(most), g.min(most), b.min(most)];
            if swaps { [b, g, r, a] } else { [r, g, b, a] }
        })
    })
}

pub fn draw_effect(
    program: &Program,
    size: [f32; 2],
    time: f32,
    arguments: Arguments,
    content: &Content<'_>,
    inputs: [Option<&Texture>; 2],
) -> Option<Vec<u8>> {
    let frame = Frame { size, time, arguments };
    let grid = Grid {
        columns: content.columns,
        rows: content.rows,
        origin: content.origin,
        density: content.density,
    };
    let moves = program.moves_pixels();
    draw_program(
        program,
        &frame,
        &grid,
        Pictures {
            content: Some(content),
            source: Some(content),
            inputs,
        },
        |color| if moves { content.sample([color[0], color[1]]) } else { color },
        false,
        true,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const POSITION: u32 = 0;
    const FIRST: u32 = INPUTS as u32;

    fn step(op: Op, count: u32, strides: u32, operands: [u32; 4]) -> Vec<u32> {
        [vec![op as u32 | strides << 8 | count << 16], operands.to_vec()].concat()
    }

    fn constant(register: u32, value: f32) -> Vec<u32> {
        step(Op::Const, 1, 0, [register, value.to_bits(), 0, 0])
    }

    fn words(setup: &[Vec<u32>], functions: &[Vec<Vec<u32>>]) -> Vec<u32> {
        let end = vec![Op::End as u32];
        let mut words = vec![VERSION, 64, FIRST, 4, functions.len() as u32];
        words.extend([setup.concat(), end.clone()].concat());
        for function in functions {
            words.extend([function.concat(), end.clone()].concat());
        }
        words
    }

    fn grid(columns: usize, rows: usize) -> Grid {
        Grid { columns, rows, origin: [0.; 2], density: [1.; 2] }
    }

    fn frame() -> Frame {
        Frame { size: [20., 5.], time: 0., arguments: Arguments::default() }
    }

    fn draw(words: &[u32], columns: usize, rows: usize) -> Vec<[u8; 4]> {
        let program = Program::new(words).unwrap();
        program.draw(&frame(), &grid(columns, rows), Pictures::default(), |color| color.map(|v| v as u8)).as_chunks::<4>().0.to_vec()
    }

    fn counting() -> Vec<u32> {
        let (slot, limit, test, one) = (FIRST + 4, FIRST + 5, FIRST + 6, FIRST + 7);
        let body = [
            step(Op::Less, 1, 0, [test, POSITION, limit, 0]),
            vec![Op::Branch as u32, test, Op::Exit as u32, Op::End as u32, Op::End as u32],
            step(Op::Add, 1, 0, [limit, limit, one, 0]),
            step(Op::Put, 1, 0, [FIRST, limit, 0, 0]),
        ];
        let entry = vec![step(Op::Const, 1, 0, [limit, 0, 0, 0]), vec![Op::Loop as u32, slot, 0, 12, 1], body.concat(), vec![Op::End as u32], step(Op::Put, 2, 1, [FIRST + 1, POSITION, 0, 0])];
        words(&[constant(one, 1.)], &[entry])
    }

    #[test]
    fn each_pixel_leaves_a_loop_on_its_own() {
        let shown = draw(&counting(), 20, 5);
        for (i, pixel) in shown.iter().enumerate() {
            let (x, y) = ((i % 20) as u8, (i / 20) as u8);
            assert_eq!(*pixel, [(x + 1).min(12), x, y, 0], "{x} {y}");
        }
    }

    #[test]
    fn a_large_picture_is_the_same_on_every_thread() {
        let program = Program::new(&counting()).unwrap();
        assert!(program.work(200, 400) > PARALLEL_WORK);
        let whole = draw(&counting(), 200, 400);
        assert!(whole.iter().enumerate().all(|(i, pixel)| pixel[1] == (i % 200) as u8 && pixel[2] == (i / 200).min(255) as u8));
    }

    #[test]
    fn work_done_leaves_out_the_rounds_a_loop_did_not_run() {
        let program = Program::new(&counting()).unwrap();
        let [short, long] = [8, 200].map(|columns| {
            program.draw(&frame(), &grid(columns, 2), Pictures::default(), |_| [0; 4]);
            program.work_done(columns, 2) * LANES as f32 / program.work(columns, 2) as f32
        });
        assert!(0. < short && short < long && long < 1., "{short} {long}");
    }

    #[test]
    fn a_table_is_read_inside_its_bounds() {
        let (table, place) = (FIRST + 4, FIRST + 9);
        let setup: Vec<_> = (0..4).map(|i| constant(table + i, 10. * (i + 1) as f32)).collect();
        let entry = vec![
            step(Op::Subtract, 1, 0, [place, POSITION, table, 0]),
            step(Op::FloatToInt, 1, 0, [place, place, 0, 0]),
            step(Op::Offset, 1, 0, [place, place, 4, 1]),
            step(Op::Load, 1, 0, [FIRST, table, place, 3]),
        ];
        let shown = draw(&words(&setup, &[entry]), 20, 1);
        assert_eq!([shown[0][0], shown[10][0], shown[11][0], shown[12][0], shown[19][0]], [10, 10, 20, 30, 40]);
    }

    #[test]
    fn slopes_are_taken_inside_a_block_of_four_pixels() {
        let entry = vec![step(Op::Multiply, 2, 3, [FIRST + 4, POSITION, POSITION, 0]), step(Op::Dfdx, 1, 0, [FIRST, FIRST + 4, 0, 0]), step(Op::Dfdy, 1, 0, [FIRST + 1, FIRST + 5, 0, 0])];
        let shown = draw(&words(&[], &[entry]), 4, 4);
        assert_eq!([shown[0], shown[1], shown[2], shown[8]].map(|pixel| [pixel[0], pixel[1]]), [[2, 2], [2, 2], [6, 2], [2, 6]]);
    }

    #[test]
    fn whole_number_division_never_stops_the_program() {
        let min = i32::MIN as u32;
        for (op, a, b, expected) in [
            (Op::DivideInt, 7, 0, 7),
            (Op::DivideInt, min, u32::MAX, min),
            (Op::RemainderInt, min, u32::MAX, 0),
            (Op::RemainderInt, 7, 0, 0),
            (Op::DivideUint, 9, 0, 9),
            (Op::RemainderUint, 9, 0, 0),
            (Op::ShiftLeft, 1, 33, 2),
        ] {
            let setup = [step(Op::Const, 1, 0, [FIRST + 4, a, 0, 0]), step(Op::Const, 1, 0, [FIRST + 5, b, 0, 0])];
            let program = Program::new(&words(&setup, &[vec![step(op, 1, 0, [FIRST, FIRST + 4, FIRST + 5, 0])]])).unwrap();
            let mut machine = program.machine(&frame(), &grid(1, 1), Pictures::default());
            machine.call(0, ALL);
            assert_eq!(machine.registers[INPUTS][0], expected, "{op:?} {a} {b}");
        }
    }

    #[test]
    fn unusable_programs_are_refused() {
        let good = counting();
        assert!(Program::new(&good).is_some());
        for length in 0..good.len() {
            assert!(Program::new(&good[..length]).is_none(), "{length}");
        }
        assert!(Program::new(&[good.as_slice(), &[0]].concat()).is_none());
        let end = Op::End as u32;
        let entry = |parts: Vec<Vec<u32>>| words(&[], &[parts]);
        for bad in [
            entry(vec![step(Op::Copy, 1, 0, [64, 0, 0, 0])]),
            entry(vec![step(Op::Copy, 1, 0, [0, FIRST, 0, 0])]),
            entry(vec![step(Op::Copy, 0, 0, [FIRST, 0, 0, 0])]),
            entry(vec![step(Op::Copy, 4, 1, [FIRST, 61, 0, 0])]),
            entry(vec![step(Op::Add, 2, 3, [FIRST, 0, u32::MAX, 0])]),
            entry(vec![step(Op::Load, 1, 0, [FIRST, 60, 0, 4])]),
            entry(vec![step(Op::Store, 2, 0, [60, 0, 0, u32::MAX])]),
            entry(vec![step(Op::Sample, 4, 0, [FIRST, 0, 4, 0])]),
            entry(vec![step(Op::Sample, 4, 0, [FIRST, 0, 0, 1])]),
            entry(vec![step(Op::Sample, 4, 0, [FIRST, 0, 2, 65])]),
            entry(vec![vec![Op::Call as u32, 0]]),
            entry(vec![vec![Op::Exit as u32]]),
            entry(vec![vec![Op::Loop as u32, FIRST, 0, 1025, 1, end]]),
            entry(vec![vec![Op::Loop as u32, POSITION, 0, 2, 1, end]]),
            entry(vec![vec![Op::EVERY.len() as u32]]),
            entry(vec![[Op::Branch as u32, 0].repeat(100)]),
            words(&[vec![Op::Done as u32]], &[vec![]]),
            words(&[step(Op::Sample, 4, 0, [FIRST, 0, 0, 0])], &[vec![]]),
        ] {
            assert!(Program::new(&bad).is_none(), "{bad:?}");
        }
    }

    #[test]
    fn a_sample_reads_the_picture_it_names() {
        let (before, own) = ([[51, 0, 0, 255]; 4], [[102, 0, 0, 255]; 4]);
        let [before, own] = [&before, &own].map(|pixels| Content { pixels, columns: 2, rows: 2, origin: [0.; 2], density: [1.; 2] });
        let shown = |picture: u32, pictures: Pictures<'_>| {
            let program = Program::new(&words(&[], &[vec![step(Op::Sample, 4, 0, [FIRST, POSITION, picture, 0])]])).unwrap();
            program.draw(&frame(), &grid(2, 2), pictures, |color| color.map(|v| (v * 255.).round() as u8))
        };
        let pictures = Pictures { content: Some(&before), source: Some(&own), inputs: [None; 2] };
        assert_eq!(shown(0, pictures), [51, 0, 0, 255].repeat(4));
        assert_eq!(shown(1, pictures), [102, 0, 0, 255].repeat(4));
        assert_eq!([shown(2, pictures), shown(3, pictures), shown(0, Pictures::default())], [vec![0; 16], vec![0; 16], vec![0; 16]]);
    }

    fn chain(branches: &[usize]) -> Vec<u32> {
        let (test, one) = (FIRST + 4, constant(FIRST + 4, 7.));
        let functions: Vec<_> = branches
            .iter()
            .enumerate()
            .map(|(i, &count)| {
                let inner = if i == 0 { step(Op::Copy, 1, 0, [FIRST, test, 0, 0]) } else { vec![Op::Call as u32, i as u32 - 1] };
                vec![[Op::Branch as u32, test].repeat(count), inner, vec![Op::End as u32; count * 2]]
            })
            .collect();
        words(&[one], &functions)
    }

    #[test]
    fn a_chain_of_calls_inside_branches_is_refused() {
        assert!(Program::new(&chain(&[40; 128])).is_none());
        assert!(Program::new(&chain(&[0; 128])).is_some());
        assert!(Program::new(&chain(&[0; 129])).is_none());
    }

    #[test]
    fn the_deepest_program_draws_in_half_the_stack_of_a_worker() {
        let deepest = chain(&[40, 40, 40, 40, 40, MAX_LEVELS - 211]);
        assert!(Program::new(&chain(&[40, 40, 40, 40, 40, MAX_LEVELS - 210])).is_none());
        let small = deepest.clone();
        let shown = std::thread::Builder::new().stack_size(1 << 20).spawn(move || draw(&small, 4, 4)).unwrap().join().unwrap();
        assert_eq!(shown, [[7, 0, 0, 0]; 16]);
        assert!(Program::new(&deepest).unwrap().work(400, 400) > PARALLEL_WORK);
        assert!(draw(&deepest, 400, 400).iter().all(|pixel| *pixel == [7, 0, 0, 0]));
    }

    #[test]
    fn damaged_programs_are_refused_or_drawn() {
        let good = counting();
        let (mut state, mut drawn) = (2728_u32, 0);
        let mut random = move || {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            state >> 8
        };
        for _ in 0..20_000 {
            let mut words = good.clone();
            for _ in 0..=random() % 3 {
                let at = random() as usize % words.len();
                words[at] = match random() % 4 {
                    0 => random() % 96,
                    1 => words[at] ^ 1 << (random() % 32),
                    2 => u32::MAX - random() % 4,
                    _ => random() << 8 | random() % 256,
                };
            }
            if let Some(program) = Program::new(&words)
                && program.work(5, 3) < 1_000_000
            {
                drawn += 1;
                assert_eq!(program.draw(&frame(), &grid(5, 3), Pictures::default(), |color| color.map(|v| v as u8)).len(), 60);
            }
        }
        assert!(drawn > 1000, "{drawn}");
    }

    struct RefVm<'a> {
        functions: &'a [Vec<Part>],
        pictures: Pictures<'a>,
        registers: Vec<Lane>,
        spared: u64,
    }

    impl RefVm<'_> {
        fn sample(&self, picture: usize, at: [f32; 2], level: f32) -> Color {
            match picture {
                0 => self.pictures.content.map(|c| c.sample(at)),
                1 => self.pictures.source.map(|s| s.sample(at)),
                _ => self.pictures.inputs[picture - 2].map(|t| t.sample(at, level)),
            }
            .unwrap_or_default()
        }

        fn put(&mut self, target: usize, value: Lane, active: u16) {
            let held = &mut self.registers[target];
            if active == ALL {
                *held = value;
            } else {
                for lane in 0..LANES {
                    if (active >> lane) & 1 == 1 {
                        held[lane] = value[lane];
                    }
                }
            }
        }

        fn block(&mut self, parts: &[Part], mut active: u16, loops: &mut Loops) -> u16 {
            for part in parts {
                if active == 0 {
                    return 0;
                }
                match part {
                    Part::Plain(step) => self.exec_step(step, active),
                    Part::Branch { test, yes, no } => {
                        let chosen = self.registers[*test]
                            .iter()
                            .enumerate()
                            .fold(0u16, |m, (l, v)| m | u16::from(f(*v) != 0.) << l)
                            & active;
                        active = self.block(yes, chosen, loops) | self.block(no, active & !chosen, loops);
                    }
                    Part::Loop { slot, start, count, step, body, once } => {
                        let mut own = Loops::default();
                        for i in 0..*count {
                            if active == 0 {
                                self.spared += u64::from(count - i) * once;
                                break;
                            }
                            self.put(*slot, [start.wrapping_add((i as i32).wrapping_mul(*step)) as u32; LANES], active);
                            active = self.block(body, active, &mut own) | take(&mut own.next);
                        }
                        active |= own.left;
                    }
                    Part::Call(index) => {
                        self.block(&self.functions[*index], active, &mut Loops::default());
                    }
                    Part::Exit => {
                        loops.left |= active;
                        return 0;
                    }
                    Part::Skip => {
                        loops.next |= active;
                        return 0;
                    }
                    Part::Done => return 0,
                }
            }
            active
        }

        fn one(&mut self, step: &Step, change: impl Fn(u32) -> u32) {
            for i in 0..step.count {
                let a = self.registers[step.from[0] + i * step.strides[0]];
                self.registers[step.target + i] = a.map(&change);
            }
        }

        fn two(&mut self, step: &Step, change: impl Fn(u32, u32) -> u32) {
            for i in 0..step.count {
                let [a, b]: [Lane; 2] = from_fn(|k| self.registers[step.from[k] + i * step.strides[k]]);
                self.registers[step.target + i] = from_fn(|lane| change(a[lane], b[lane]));
            }
        }

        fn three(&mut self, step: &Step, change: impl Fn(u32, u32, u32) -> u32) {
            for i in 0..step.count {
                let [a, b, c]: [Lane; 3] = from_fn(|k| self.registers[step.from[k] + i * step.strides[k]]);
                self.registers[step.target + i] = from_fn(|lane| change(a[lane], b[lane], c[lane]));
            }
        }

        fn exec_step(&mut self, step: &Step, active: u16) {
            let Step { count, target, from: [a, b, c], .. } = *step;
            match step.op {
                Op::Const => self.registers[target] = [a as u32; LANES],
                Op::Copy => self.one(step, |x| x),
                Op::Put => {
                    for i in 0..count {
                        let v = self.registers[a + i * step.strides[0]];
                        self.put(target + i, v, active);
                    }
                }
                Op::Offset => {
                    let (last, width, unsigned) = (b as u32 - 1, c as u32, step.strides[0] == 1);
                    self.registers[target] = self.registers[a].map(|v| if unsigned { v.min(last) } else { (v as i32).clamp(0, last as i32) as u32 } * width);
                }
                Op::Load => {
                    let places = self.registers[b].map(|v| (v as usize).min(c));
                    for i in 0..count {
                        self.registers[target + i] = from_fn(|lane| self.registers[a + places[lane] + i][lane]);
                    }
                }
                Op::Store => {
                    let places = self.registers[b].map(|v| (v as usize).min(c));
                    for i in 0..count {
                        let value = self.registers[a + i];
                        for lane in 0..LANES {
                            if (active >> lane) & 1 == 1 {
                                self.registers[target + places[lane] + i][lane] = value[lane];
                            }
                        }
                    }
                }
                Op::Sample => {
                    let [x, y] = [self.registers[a], self.registers[a + 1]];
                    let reduced = self.pictures.inputs.get(b.wrapping_sub(2)).copied().flatten().filter(|t| t.is_reduced());
                    let place = |lane: usize| [f(x[lane]), f(y[lane])];
                    let change = |from: usize, to: usize| -> [f32; 2] { from_fn(|axis| place(to)[axis] - place(from)[axis]) };
                    let colors: [Color; LANES] = from_fn(|lane| {
                        if (active >> lane) & 1 == 1 {
                            let lvl = match (reduced, c.checked_sub(1)) {
                                (None, _) => 0.,
                                (Some(_), Some(lv)) => f(self.registers[lv][lane]),
                                (Some(input), None) => input.level(change(lane & !1, lane | 1), change(lane % ACROSS, lane % ACROSS + ACROSS)),
                            };
                            self.sample(b, place(lane), lvl)
                        } else {
                            [0.; 4]
                        }
                    });
                    for i in 0..4 {
                        self.registers[target + i] = from_fn(|lane| colors[lane][i].to_bits());
                    }
                }
                Op::Select => self.three(step, |x, y, t| if f(t) != 0. { x } else { y }),
                Op::Negate => self.one(step, |x| (-f(x)).to_bits()),
                Op::NegateInt => self.one(step, u32::wrapping_neg),
                Op::Not => self.one(step, |x| truth(f(x) == 0.)),
                Op::BitNot => self.one(step, |x| !x),
                Op::FloatToInt => self.one(step, |x| f(x).min(2_147_483_520.) as i32 as u32 & if f(x).is_nan() { 0 } else { u32::MAX }),
                Op::FloatToUint => self.one(step, |x| f(x).min(4_294_967_040.) as u32 & if f(x).is_nan() { 0 } else { u32::MAX }),
                Op::IntToFloat => self.one(step, |x| (x as i32 as f32).to_bits()),
                Op::UintToFloat => self.one(step, |x| (x as f32).to_bits()),
                Op::BoolToInt => self.one(step, |x| u32::from(f(x) != 0.)),
                Op::Add => self.two(step, |x, y| (f(x) + f(y)).to_bits()),
                Op::Subtract => self.two(step, |x, y| (f(x) - f(y)).to_bits()),
                Op::Multiply => self.two(step, |x, y| (f(x) * f(y)).to_bits()),
                Op::Divide => self.two(step, |x, y| (f(x) / f(y)).to_bits()),
                Op::AddInt => self.two(step, u32::wrapping_add),
                Op::SubtractInt => self.two(step, u32::wrapping_sub),
                Op::MultiplyInt => self.two(step, u32::wrapping_mul),
                Op::DivideInt => self.two(step, |x, y| (x as i32).checked_div(y as i32).map_or(x, |v| v as u32)),
                Op::DivideUint => self.two(step, |x, y| x.checked_div(y).unwrap_or(x)),
                Op::RemainderInt => self.two(step, |x, y| (x as i32).checked_rem(y as i32).unwrap_or(0) as u32),
                Op::RemainderUint => self.two(step, |x, y| x.checked_rem(y).unwrap_or(0)),
                Op::Less => self.two(step, |x, y| truth(f(x) < f(y))),
                Op::LessEqual => self.two(step, |x, y| truth(f(x) <= f(y))),
                Op::Equal => self.two(step, |x, y| truth(f(x) == f(y))),
                Op::NotEqual => self.two(step, |x, y| truth(f(x) != f(y))),
                Op::LessInt => self.two(step, |x, y| truth((x as i32) < y as i32)),
                Op::LessEqualInt => self.two(step, |x, y| truth(x as i32 <= y as i32)),
                Op::LessUint => self.two(step, |x, y| truth(x < y)),
                Op::LessEqualUint => self.two(step, |x, y| truth(x <= y)),
                Op::BitEqual => self.two(step, |x, y| truth(x == y)),
                Op::BitNotEqual => self.two(step, |x, y| truth(x != y)),
                Op::And => self.two(step, |x, y| truth(f(x) != 0. && f(y) != 0.)),
                Op::Or => self.two(step, |x, y| truth(f(x) != 0. || f(y) != 0.)),
                Op::BitAnd => self.two(step, |x, y| x & y),
                Op::BitOr => self.two(step, |x, y| x | y),
                Op::BitXor => self.two(step, |x, y| x ^ y),
                Op::ShiftLeft => self.two(step, u32::wrapping_shl),
                Op::ShiftRightInt => self.two(step, |x, y| (x as i32).wrapping_shr(y) as u32),
                Op::ShiftRightUint => self.two(step, u32::wrapping_shr),
                Op::Min => self.two(step, |x, y| low(f(x), f(y)).to_bits()),
                Op::Max => self.two(step, |x, y| high(f(x), f(y)).to_bits()),
                Op::MinInt => self.two(step, |x, y| (x as i32).min(y as i32) as u32),
                Op::MaxInt => self.two(step, |x, y| (x as i32).max(y as i32) as u32),
                Op::MinUint => self.two(step, u32::min),
                Op::MaxUint => self.two(step, u32::max),
                Op::AbsInt => self.one(step, |x| (x as i32).wrapping_abs() as u32),
                Op::Abs => self.one(step, |x| f(x).abs().to_bits()),
                Op::Sign => self.one(step, |x| (if f(x) > 0. { 1.0_f32 } else if f(x) < 0. { -1.0_f32 } else { 0.0_f32 }).to_bits()),
                Op::Floor => self.one(step, |x| f(x).floor().to_bits()),
                Op::Ceil => self.one(step, |x| f(x).ceil().to_bits()),
                Op::Round => self.one(step, |x| f(x).round().to_bits()),
                Op::Trunc => self.one(step, |x| f(x).trunc().to_bits()),
                Op::Sqrt => self.one(step, |x| f(x).sqrt().to_bits()),
                Op::Exp => self.one(step, |x| f(x).exp().to_bits()),
                Op::Exp2 => self.one(step, |x| f(x).exp2().to_bits()),
                Op::Log => self.one(step, |x| f(x).ln().to_bits()),
                Op::Log2 => self.one(step, |x| f(x).log2().to_bits()),
                Op::Sin => self.one(step, |x| f(x).sin().to_bits()),
                Op::Cos => self.one(step, |x| f(x).cos().to_bits()),
                Op::Tan => self.one(step, |x| f(x).tan().to_bits()),
                Op::Asin => self.one(step, |x| f(x).asin().to_bits()),
                Op::Acos => self.one(step, |x| f(x).acos().to_bits()),
                Op::Atan => self.one(step, |x| f(x).atan().to_bits()),
                Op::Sinh => self.one(step, |x| f(x).sinh().to_bits()),
                Op::Cosh => self.one(step, |x| f(x).cosh().to_bits()),
                Op::Tanh => self.one(step, |x| f(x).tanh().to_bits()),
                Op::Pow => self.two(step, |x, y| f(x).powf(f(y)).to_bits()),
                Op::Atan2 => self.two(step, |x, y| f(x).atan2(f(y)).to_bits()),
                Op::Clamp => self.three(step, |v, lo, hi| low(high(f(v), f(lo)), f(hi)).to_bits()),
                Op::Mix => self.three(step, |x, y, t| (f(x) + (f(y) - f(x)) * f(t)).to_bits()),
                Op::Fma => self.three(step, |x, y, z| (f(x) * f(y) + f(z)).to_bits()),
                Op::Smoothstep => self.three(step, |lo, hi, v| {
                    let t = low(high((f(v) - f(lo)) / (f(hi) - f(lo)), 0.), 1.);
                    (t * t * (3. - 2. * t)).to_bits()
                }),
                Op::Dot => {
                    let mut sum = [0_f32; LANES];
                    for i in 0..count {
                        let (x, y) = (self.registers[a + i], self.registers[b + i]);
                        for lane in 0..LANES {
                            sum[lane] += f(x[lane]) * f(y[lane]);
                        }
                    }
                    self.registers[target] = sum.map(f32::to_bits);
                }
                Op::Dfdx => {
                    for i in 0..count {
                        let x = self.registers[a + i * step.strides[0]];
                        self.registers[target + i] = from_fn(|l| (f(x[l | 1]) - f(x[l & !1])).to_bits());
                    }
                }
                Op::Dfdy => {
                    for i in 0..count {
                        let x = self.registers[a + i * step.strides[0]];
                        self.registers[target + i] = from_fn(|l| (f(x[l % ACROSS + ACROSS]) - f(x[l % ACROSS])).to_bits());
                    }
                }
                _ => {}
            }
        }
    }

    fn ref_run_program(
        raw_words: &[u32],
        frame: &Frame,
        grid: &Grid,
        pictures: Pictures<'_>,
        each: impl Fn(Color) -> [u8; 4],
    ) -> (Vec<u8>, u64) {
        let [_, registers, result, width, functions, rest @ ..] = raw_words else { unreachable!() };
        let (registers, result, width) = (*registers as usize, *result as usize, *width as usize);
        let mut reader = Reader { words: rest, registers, demands: Vec::new() };
        let (setup, _) = reader.block(0, false).unwrap();
        let mut funcs = Vec::new();
        for _ in 0..*functions {
            let (body, d) = reader.block(0, false).unwrap();
            funcs.push(body);
            reader.demands.push(d);
        }
        let mut vm = RefVm { functions: &funcs, pictures, registers: vec![[0; LANES]; registers], spared: 0 };
        let target: [f32; 2] = from_fn(|i| (frame.size[i] * grid.density[i]).ceil());
        let steady = frame.size.into_iter().chain([frame.time, grid.density[0]]).chain(target).chain(frame.arguments.into_iter().flatten());
        for (reg, val) in vm.registers[6..INPUTS].iter_mut().zip(steady) {
            *reg = [val.to_bits(); LANES];
        }
        vm.block(&setup, ALL, &mut Loops::default());
        let mut out = vec![0u8; grid.columns * grid.rows * 4];
        let out_px = out.as_chunks_mut::<4>().0;
        let place = |index: usize, axis: usize| (index as f32 + 0.5 - grid.origin[axis]) / grid.density[axis];
        for top in (0..grid.rows).step_by(2) {
            for left in (0..grid.columns).step_by(ACROSS) {
                vm.registers[0] = from_fn(|lane| place(left + lane % ACROSS, 0).to_bits());
                vm.registers[1] = from_fn(|lane| place(top + lane / ACROSS, 1).to_bits());
                if let Some(content) = pictures.content {
                    let skipped = content.origin[1] - grid.origin[1];
                    let same = content.columns == grid.columns && content.density == grid.density && content.origin[0] == grid.origin[0] && skipped >= 0. && skipped.fract() == 0.;
                    let colors: [Color; LANES] = from_fn(|lane| {
                        if same {
                            content.pixel(left + lane % ACROSS, top + skipped as usize + lane / ACROSS)
                        } else {
                            content.sample([0, 1].map(|axis| f(vm.registers[axis][lane])))
                        }
                    });
                    for (i, reg) in vm.registers[2..6].iter_mut().enumerate() {
                        *reg = from_fn(|lane| colors[lane][i].to_bits());
                    }
                }
                vm.block(&funcs[funcs.len() - 1], ALL, &mut Loops::default());
                let res: [Lane; 4] = from_fn(|i| if i < width { vm.registers[result + i] } else { [0; LANES] });
                for lane in 0..LANES {
                    let x = left + lane % ACROSS;
                    let y = top + lane / ACROSS;
                    if x < grid.columns && y < grid.rows {
                        let [c0, c1, c2, c3] = res;
                        out_px[y * grid.columns + x] =
                            each([f(c0[lane]), f(c1[lane]), f(c2[lane]), f(c3[lane])]);
                    }
                }
            }
        }
        (out, vm.spared)
    }

    fn check_fallback(raw: &[u32]) -> usize {
        let mut analysis = Analysis::default();
        let program = Program::parse(raw, &mut analysis).unwrap();
        assert!(analysis.work < MAX_ANALYSIS_WORK);
        let (frame, grid) = (frame(), grid(8, 2));
        let pixel = |color: Color| color.map(|v| (v * 8.) as u8);
        let (expected, _) = ref_run_program(raw, &frame, &grid, Pictures::default(), pixel);
        assert_ne!(expected[..4], expected[4..8]);
        assert_eq!(program.draw(&frame, &grid, Pictures::default(), pixel), expected);
        analysis.work
    }

    #[test]
    fn doubling_calls_share_one_analysis_budget() {
        let mut functions = vec![vec![step(Op::Copy, 2, 1, [FIRST, POSITION, 0, 0])]];
        for i in 0..MAX_FUNCTIONS as u32 - 1 {
            functions.push(vec![vec![Op::Call as u32, i, Op::Done as u32, Op::Call as u32, i]]);
        }
        let work = check_fallback(&words(&[], &functions));
        assert!(MAX_ANALYSIS_WORK - work <= 8);
    }

    #[test]
    fn reverse_dependencies_share_the_budget_across_rounds() {
        let n = 768;
        let mut entry = vec![vec![Op::Loop as u32, FIRST + n, 0, n, 1]];
        for dst in (FIRST + 1..FIRST + n).rev() {
            entry.push(step(Op::Copy, 1, 0, [dst, dst - 1, 0, 0]));
        }
        entry.push(step(Op::Copy, 1, 0, [FIRST, POSITION, 0, 0]));
        entry.push(vec![Op::End as u32]);
        let mut raw = words(&[], &[entry]);
        raw[1] = FIRST + n + 3;
        raw[2] = FIRST + n - 1;
        assert!(MAX_ANALYSIS_WORK - check_fallback(&raw) <= 4);
    }

    #[test]
    fn nested_loop_control_scans_share_the_budget() {
        let entry = vec![
            [Op::Loop as u32, FIRST, 0, 0, 1].repeat(MAX_DEPTH),
            vec![Op::Done as u32; MAX_ANALYSIS_WORK / MAX_DEPTH + 1],
            vec![Op::End as u32; MAX_DEPTH],
            step(Op::Copy, 1, 0, [FIRST, POSITION, 0, 0]),
        ];
        assert_eq!(check_fallback(&words(&[], &[entry])), MAX_ANALYSIS_WORK - 1);
    }

    #[test]
    fn large_table_ranges_are_charged_before_scanning() {
        let (count, offset) = (4096, 8192 - FIRST);
        let value = FIRST + count + offset;
        for (op, src, index, result) in [
            (Op::Load, FIRST + count, FIRST, FIRST),
            (Op::Store, value, POSITION, FIRST + offset),
        ] {
            let mut raw = words(&[], &[vec![
                constant(FIRST, f32::from_bits(offset)),
                step(Op::Copy, 1, 0, [value, POSITION, 0, 0]),
                step(op, count, 0, [FIRST, src, index, offset]),
            ]]);
            raw[1] = MAX_REGISTERS as u32;
            raw[2] = result;
            assert_eq!(check_fallback(&raw), MAX_REGISTERS + 6 + 2 * 5 + 1);
        }
    }

    #[test]
    fn write_counts_for_uncalled_functions_share_the_budget() {
        let span = MAX_REGISTERS - INPUTS;
        let store = step(Op::Store, 1, 0, [FIRST, POSITION, POSITION, span as u32 - 1]);
        let helper = vec![store; MAX_ANALYSIS_WORK / span + 1];
        let entry = vec![step(Op::Copy, 1, 0, [FIRST, POSITION, 0, 0])];
        let mut raw = words(&[], &[helper, entry]);
        raw[1] = MAX_REGISTERS as u32;
        assert!(MAX_ANALYSIS_WORK - check_fallback(&raw) <= span);
    }

    #[test]
    fn randomized_compiled_programs_match_reference_interpreter_bit_for_bit() {
        use crate::shader_texture::{Picture, Wrap};
        use std::sync::Arc;
        let mut seed: u64 = 0x243f_6a88_85a3_08d3;
        let mut next = || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            seed
        };
        let rf = |n: u64, lo: f32, hi: f32| lo + ((n >> 40) as f32 / ((1u32 << 24) as f32)) * (hi - lo);
        let tex_bgra: Vec<u8> = (0..16 * 16 * 4).map(|_| (next() >> 32) as u8).collect();
        let mip_pic = Arc::new(Picture::new(16, 16, &tex_bgra, &[], true).unwrap());
        let plain_pic = Arc::new(Picture::new(16, 16, &tex_bgra, &[], false).unwrap());
        let tex_mip = Texture::new(1, mip_pic, Wrap::Mirror, true);
        let tex_plain = Texture::new(2, plain_pic, Wrap::Repeat, false);
        let unary_ops = [Op::Negate, Op::Abs, Op::Sign, Op::Floor, Op::Ceil, Op::Round, Op::Trunc, Op::Sin, Op::Cos, Op::Exp, Op::Sqrt];
        let binary_ops = [Op::Add, Op::Subtract, Op::Multiply, Op::Min, Op::Max, Op::Less, Op::LessEqual, Op::AddInt, Op::BitXor];
        let ternary_ops = [Op::Mix, Op::Fma, Op::Clamp, Op::Smoothstep, Op::Select];

        for case in 0..240 {
            let (cols, rows) = if case % 12 == 0 {
                (96 + (next() % 48) as usize, 80 + (next() % 40) as usize)
            } else {
                (1 + (next() % 28) as usize, 1 + (next() % 22) as usize)
            };
            let bg: Vec<[u8; 4]> = (0..cols * rows)
                .map(|_| {
                    let v = next();
                    let a = ((v >> 56) & 255) as u8;
                    [(((v >> 48) & 255) as u8).min(a), (((v >> 40) & 255) as u8).min(a), (((v >> 32) & 255) as u8).min(a), a]
                })
                .collect();
            let density = [[1., 1.], [2., 2.], [1.5, 1.0]][(next() % 3) as usize];
            let origin = [[0., 0.], [0.25, -0.5]][(next() % 2) as usize];
            let content = Content { pixels: &bg, columns: cols, rows, origin, density };
            let grid = Grid { columns: cols, rows, origin, density };
            let frame = Frame {
                size: [cols as f32 / density[0], rows as f32 / density[1]],
                time: rf(next(), 0.1, 3.5),
                arguments: from_fn(|_| from_fn(|_| rf(next(), -1., 2.))),
            };

            let r = FIRST;
            let mut setup = Vec::new();
            for i in 0..8 {
                setup.push(constant(r + i, rf(next(), 0.05, 4.0)));
            }
            let helper_fn = vec![
                step(Op::Multiply, 2, 1, [r + 24, 0, r + 1, 0]),
                step(Op::Sin, 1, 0, [r + 26, r + 24, 0, 0]),
                step(Op::Put, 1, 0, [r + 27, r + 26, 0, 0]),
            ];

            let mut entry = vec![
                step(Op::Multiply, 1, 0, [r + 8, 8, r, 0]),
                step(Op::Sin, 1, 0, [r + 9, r + 8, 0, 0]),
                step(Op::Cos, 1, 0, [r + 10, r + 8, 0, 0]),
            ];
            if next().is_multiple_of(2) {
                entry.push(step(Op::Add, 1, 0, [r + 8, r + 8, r + 1, 0]));
            }
            entry.push(step(Op::Multiply, 2, 1, [r + 12, 0, r + 2, 0]));
            entry.push(step(Op::Put, 4, 1, [r + 14, r, 0, 0]));
            for _ in 0..4 {
                match next() % 5 {
                    0 => {
                        let op = unary_ops[(next() as usize) % unary_ops.len()];
                        let src = if next().is_multiple_of(3) { r + 9 } else { r + 12 + (next() % 2) as u32 };
                        let dst = r + 14 + (next() % 4) as u32;
                        entry.push(step(op, 1, 0, [dst, src, 0, 0]));
                    }
                    1 => {
                        let op = binary_ops[(next() as usize) % binary_ops.len()];
                        let s0 = r + 9 + (next() % 6) as u32;
                        let s1 = r + 9 + (next() % 6) as u32;
                        let dst = r + 14 + (next() % 4) as u32;
                        entry.push(step(op, 1, 0, [dst, s0, s1, 0]));
                    }
                    2 => {
                        let op = ternary_ops[(next() as usize) % ternary_ops.len()];
                        let dst = r + 14 + (next() % 4) as u32;
                        entry.push(step(op, 1, 0, [dst, r + 12, r + 13, r + 9]));
                    }
                    3 => {
                        entry.push(step(Op::Dot, 2, 0, [r + 16, r + 12, r + 14, 0]));
                        entry.push(step(Op::Dfdx, 1, 0, [r + 17, r + 16, 0, 0]));
                        entry.push(step(Op::Dfdy, 1, 0, [r + 18, r + 16, 0, 0]));
                    }
                    _ => {
                        let pic = (next() % 4) as u32;
                        let lvl = if pic >= 2 && next().is_multiple_of(2) { r + 1 + 1 } else { 0 };
                        entry.push(step(Op::Sample, 4, 0, [r + 20, r + 12, pic, lvl]));
                    }
                }
            }
            if next().is_multiple_of(2) {
                let test = if next().is_multiple_of(2) { r + 9 } else { r + 12 };
                let mut br = vec![Op::Branch as u32, test];
                br.extend(step(Op::Add, 1, 0, [r + 14, r + 14, r + 3, 0]));
                br.push(Op::End as u32);
                br.extend(step(Op::Subtract, 1, 0, [r + 14, r + 14, r + 4, 0]));
                br.push(Op::End as u32);
                entry.push(br);
            }
            if next().is_multiple_of(2) {
                entry.push(vec![Op::Call as u32, 0]);
            }
            if next().is_multiple_of(2) {
                let mut lp = vec![Op::Loop as u32, r + 28, 0, 6, 1];
                lp.extend(step(Op::Less, 1, 0, [r + 29, r + 12, r + 14, 0]));
                lp.extend([Op::Branch as u32, r + 29, Op::Exit as u32, Op::End as u32, Op::End as u32]);
                lp.extend(step(Op::Add, 1, 0, [r + 14, r + 14, r + 5, 0]));
                lp.push(Op::End as u32);
                entry.push(lp);
            }
            entry.push(step(Op::Put, 4, 1, [r + 32, r + 14, 0, 0]));
            let mut raw = vec![VERSION, 96, r + 32, 4, 2];
            for s in &setup {
                raw.extend_from_slice(s);
            }
            raw.push(Op::End as u32);
            for h in &helper_fn {
                raw.extend_from_slice(h);
            }
            raw.push(Op::End as u32);
            for e in &entry {
                raw.extend_from_slice(e);
            }
            raw.push(Op::End as u32);

            let prog = Program::new(&raw).unwrap();
            let pics = Pictures {
                content: if next().is_multiple_of(3) { None } else { Some(&content) },
                source: Some(&content),
                inputs: [Some(&tex_mip), Some(&tex_plain)],
            };
            let to_px = |color: Color| color.map(|v| round_channel(v.clamp(0., 1.) * 255.));
            let got = prog.draw(&frame, &grid, pics, to_px);
            let (want, want_spared) = ref_run_program(&raw, &frame, &grid, pics, to_px);
            assert_eq!(got, want, "shader_code pixel mismatch case={case} {cols}x{rows}");
            assert_eq!(prog.spared.load(Relaxed), want_spared, "spared mismatch case={case}");
        }
    }

    #[test]
    fn divergent_done_and_mutated_setup_hoisting_match_reference_bit_for_bit() {
        let r = FIRST;
        let to_px = |color: Color| color.map(|v| round_channel(v.clamp(0., 1.) * 255.));
        let grid = Grid { columns: 24, rows: 16, origin: [0., 0.], density: [1., 1.] };
        let frame = Frame { size: [24., 16.], time: 0.75, arguments: [[0.; 4]; 8] };

        let mut raw_done = vec![VERSION, 64, r + 10, 4, 1];
        raw_done.extend(constant(r, 4.0));
        raw_done.extend(constant(r + 1, 0.2));
        raw_done.extend(constant(r + 2, 0.8));
        raw_done.extend(constant(r + 3, 1.0));
        raw_done.push(Op::End as u32);
        raw_done.extend(step(Op::Put, 1, 0, [r + 10, r + 1, 0, 0]));
        raw_done.extend(step(Op::Put, 1, 0, [r + 11, r + 1, 0, 0]));
        raw_done.extend(step(Op::Put, 1, 0, [r + 12, r + 1, 0, 0]));
        raw_done.extend(step(Op::Put, 1, 0, [r + 13, r + 3, 0, 0]));
        raw_done.extend(step(Op::Less, 1, 0, [r + 4, 0, r, 0]));
        raw_done.extend([Op::Branch as u32, r + 4, Op::Done as u32, Op::End as u32, Op::End as u32]);
        raw_done.extend(step(Op::Put, 1, 0, [r + 10, r + 2, 0, 0]));
        raw_done.extend(step(Op::Add, 1, 0, [r + 11, r + 10, r + 1, 0]));
        raw_done.push(Op::End as u32);

        let prog_done = Program::new(&raw_done).unwrap();
        let got_done = prog_done.draw(&frame, &grid, Pictures::default(), to_px);
        let (want_done, _) = ref_run_program(&raw_done, &frame, &grid, Pictures::default(), to_px);
        assert_eq!(got_done, want_done);

        let mut raw_mut = vec![VERSION, 64, r + 10, 4, 1];
        raw_mut.extend(constant(r, 0.1));
        raw_mut.extend(constant(r + 1, 0.05));
        raw_mut.extend(constant(r + 2, 1.0));
        raw_mut.push(Op::End as u32);
        raw_mut.extend(step(Op::Add, 1, 0, [r + 10, r, r + 1, 0]));
        raw_mut.extend(step(Op::Put, 1, 0, [r + 11, r + 10, 0, 0]));
        raw_mut.extend(step(Op::Put, 1, 0, [r + 12, r, 0, 0]));
        raw_mut.extend(step(Op::Put, 1, 0, [r + 13, r + 2, 0, 0]));
        raw_mut.extend(step(Op::Add, 1, 0, [r, r, r + 1, 0]));
        raw_mut.push(Op::End as u32);

        let prog_mut = Program::new(&raw_mut).unwrap();
        let got_mut = prog_mut.draw(&frame, &grid, Pictures::default(), to_px);
        let (want_mut, _) = ref_run_program(&raw_mut, &frame, &grid, Pictures::default(), to_px);
        assert_eq!(got_mut, want_mut);
    }
}
