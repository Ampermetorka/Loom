use super::guard;
use crate::border::lend_mut;
use loom_motion::pages::{PageMetrics, StageGeometry, SwipeBackPlan};
use loom_motion::stack::{Change, Command, Departure, Plan, Push, Stack, Style};
use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex, MutexGuard},
};

fn stacks() -> MutexGuard<'static, HashMap<u64, Stack>> {
    static STACKS: LazyLock<Mutex<HashMap<u64, Stack>>> = LazyLock::new(Default::default);
    STACKS.lock().unwrap_or_else(|e| e.into_inner())
}

fn with<T: Default>(stack: u64, work: impl FnOnce(&mut Stack) -> T) -> T {
    stacks().get_mut(&stack).map(work).unwrap_or_default()
}

fn insert(stack: u64, screen: u64, index: isize) {
    stacks()
        .entry(stack)
        .and_modify(|stack| {
            stack.apply(Command::Insert(screen, index));
        })
        .or_insert_with(|| Stack::new(screen));
}

#[repr(C)]
struct PushInput {
    animated: bool,
    clears: bool,
    shows_default: bool,
    immediate: bool,
    always: bool,
    primary: bool,
    main: bool,
    requested: bool,
    style: u8,
}

impl From<PushInput> for Push {
    fn from(push: PushInput) -> Self {
        Self {
            animated: push.animated,
            clears: push.clears,
            shows_default: push.shows_default,
            immediate: push.immediate,
            always: push.always,
            primary: push.primary,
            main: push.main,
            requested: push.requested.then(|| Style::from(push.style)),
        }
    }
}

#[repr(C)]
#[derive(Default)]
struct OutcomeOutput {
    show: u64,
    drop_after: u64,
    style: u8,
    release: u8,
    empty_back: bool,
}

fn apply(stack: u64, command: Command) -> OutcomeOutput {
    with(stack, |stack| {
        let outcome = stack.apply(command);
        OutcomeOutput {
            show: outcome.show,
            drop_after: outcome.drop_after,
            style: outcome.style as u8,
            release: outcome.release as u8,
            empty_back: outcome.empty_back,
        }
    })
}

fn read(stack: u64, out: Option<&mut [u64]>) -> usize {
    with(stack, |stack| {
        let screens = stack.screens();
        let length = screens.len() + 2;
        if let Some(out) = out.and_then(|out| out.get_mut(..length)) {
            out[0] = stack.displayed();
            out[1] = stack.locked().into();
            out[2..].copy_from_slice(screens);
        }
        length
    })
}

#[repr(C)]
#[derive(Default)]
struct FinishOutput {
    current: bool,
    left: bool,
    departure: u8,
}

fn finish(
    stack: u64,
    turn: u64,
    animated: bool,
    keeps: bool,
    previous_keeps: bool,
) -> FinishOutput {
    with(stack, |stack| FinishOutput {
        current: stack.is_current(turn),
        left: stack.has_left(turn),
        departure: match stack.depart(turn, animated, keeps, previous_keeps) {
            Departure::Release => 0,
            Departure::Detach => 1,
            Departure::Stay => 2,
        },
    })
}

#[repr(C)]
struct PageInput {
    keep: f64,
    inset: f64,
    full: bool,
}

impl From<PageInput> for PageMetrics {
    fn from(page: PageInput) -> Self {
        Self {
            keep_left: page.keep,
            inset_left: page.inset,
            full_slide: page.full,
            ..Self::default()
        }
    }
}

#[repr(C)]
struct StageInput {
    width: f64,
    exit_x: f64,
    leading: f64,
    trailing: f64,
    depth: f64,
}

impl From<StageInput> for StageGeometry {
    fn from(stage: StageInput) -> Self {
        Self {
            width: stage.width,
            exit_x: stage.exit_x,
            leading: stage.leading,
            trailing: stage.trailing,
            depth: stage.depth,
        }
    }
}

fn given(value: f64) -> Option<f64> {
    (!value.is_nan()).then_some(value)
}

#[repr(C)]
struct ChangeInput {
    stage: StageInput,
    incoming: PageInput,
    outgoing: PageInput,
    base: f64,
    section: f64,
    shift: f64,
    from: f64,
    finger: f64,
    push: bool,
    attached: bool,
}

#[repr(C)]
#[derive(Default)]
struct PlanOutput {
    turn: u64,
    incoming_from: f64,
    incoming_to: f64,
    outgoing_from: f64,
    outgoing_to: f64,
    duration: f64,
    fade_duration: f64,
    incoming_backdrop: f32,
    outgoing_backdrop: f32,
    alpha: f32,
    fades_incoming: bool,
    parks_first: bool,
}

fn plan(stack: u64, screen: u64, input: ChangeInput) -> PlanOutput {
    let finger = given(input.finger);
    let plan = Plan::new(
        input.stage.into(),
        Change {
            push: input.push,
            interactive: finger.is_some(),
            attached: input.attached,
            base: input.base,
            section: given(input.section),
            shift: given(input.shift),
            from: input.from,
            finger,
        },
        input.incoming.into(),
        input.outgoing.into(),
    );
    PlanOutput {
        turn: with(stack, |stack| {
            let turn = stack.begin(screen);
            stack.commit(turn);
            turn
        }),
        incoming_from: plan.incoming_from,
        incoming_to: plan.incoming_to,
        outgoing_from: plan.outgoing_from,
        outgoing_to: plan.outgoing_to,
        duration: plan.duration,
        fade_duration: plan.fade_duration,
        incoming_backdrop: plan.incoming_backdrop.unwrap_or(-1.),
        outgoing_backdrop: plan.outgoing_backdrop.unwrap_or(-1.),
        alpha: plan.alpha,
        fades_incoming: plan.fades_incoming,
        parks_first: plan.parks_first,
    }
}

#[repr(C)]
#[derive(Default)]
struct SwipeOutput {
    active: f64,
    previous: f64,
    travelled: f64,
    active_rest: f64,
    previous_rest: f64,
    opacity: f32,
    covers: bool,
}

fn swipe(
    stage: StageInput,
    active: PageInput,
    previous: PageInput,
    shift: f64,
    delta: f64,
) -> SwipeOutput {
    let plan = SwipeBackPlan::new(stage.into(), active.into(), previous.into(), given(shift));
    let frame = plan.frame(delta);
    SwipeOutput {
        active: frame.active_x,
        previous: frame.previous_x,
        travelled: frame.travelled,
        active_rest: plan.active_rest_x,
        previous_rest: plan.previous_rest_x(),
        opacity: frame.active_opacity,
        covers: plan.covers_previous,
    }
}

control_calls! {
    fn loom_stack_free(stack:u64) -> () = (), drop(stacks().remove(&stack));
    fn loom_stack_read(stack:u64,out:*mut u64,capacity:usize) -> usize = 0, lend_mut(out,capacity,|out|read(stack,out));
    fn loom_stack_insert(stack:u64,screen:u64,index:isize) -> () = (), insert(stack,screen,index);
    fn loom_stack_remove(stack:u64,screen:u64,root:u64,up_next:bool) -> OutcomeOutput = OutcomeOutput::default(), apply(stack,Command::Remove { screen, empty: root, up_next });
    fn loom_stack_keep(stack:u64,count:usize) -> OutcomeOutput = OutcomeOutput::default(), apply(stack,Command::Keep(count));
    fn loom_stack_push(stack:u64,screen:u64,root:u64,push:PushInput) -> OutcomeOutput = OutcomeOutput::default(), apply(stack,Command::Push(screen,root,push.into()));
    fn loom_stack_back(stack:u64,style:u8,default_empty:u64,animated:bool,main:bool,always:bool,forced:bool) -> OutcomeOutput = OutcomeOutput::default(),
        apply(stack,Command::Back { style: Style::from(style), animated, default_empty, main, always, forced });
    fn loom_stack_lock(stack:u64,locked:bool) -> () = (), with(stack,|stack|{stack.apply(Command::Lock(locked));});
    fn loom_stack_plan(stack:u64,screen:u64,input:ChangeInput) -> PlanOutput = PlanOutput::default(), plan(stack,screen,input);
    fn loom_stack_finish(stack:u64,turn:u64,animated:bool,keeps:bool,previous_keeps:bool) -> FinishOutput = FinishOutput::default(), finish(stack,turn,animated,keeps,previous_keeps);
    fn loom_stack_unlock(stack:u64,turn:u64) -> () = (), with(stack,|stack|stack.unlock(turn));
    fn loom_stack_swipe(stage:StageInput,active:PageInput,previous:PageInput,shift:f64,delta:f64) -> SwipeOutput = SwipeOutput::default(), swipe(stage,active,previous,shift,delta);
}
