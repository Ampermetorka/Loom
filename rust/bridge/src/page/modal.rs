use super::{Event, Input, LivePage, Page, Value, frame::Writer, integer, library, list, number};
use Input::{Bool, Int, List, Null, Record, Text};
use loom_motion::modal::{
    order::Member,
    stack::{Bindings, Change, Layer, Phase, Sheet, Source, Stack, Target},
};

#[cfg(test)]
mod replay;

fn target(value: Input<'_>) -> Option<Target> {
    let &[window, owner, generation] = list(value)? else { return None };
    Some(Target { window: integer(window)?, owner: integer(owner)?, generation: integer(generation)? })
}

fn identity(id: Target) -> [Input<'static>; 3] {
    [id.window, id.owner, id.generation].map(|n| Int(n as i64))
}

fn optional<'a>(id: &'a Option<[Input<'static>; 3]>) -> Input<'a> {
    id.as_ref().map_or(Null, |v| List(v))
}

fn reply(fields: &[(&str, Input<'_>)]) -> Option<Vec<u8>> {
    let mut w = Writer(Vec::new());
    library::input(&mut w, Record(fields))?;
    Some(w.0)
}

fn plan(page: &mut Page<'_>, name: &str, args: &[Input<'_>]) -> Option<Value> {
    let doc = page.session().document();
    let slot = doc.slots.iter().position(|s| doc.constants.string(s.name) == Some("plan"))?;
    page.with_session(|s| s.step(&[Event::Handler(name, args)])).ok()?;
    page.session().state().get(slot).copied()
}

fn state(stack: &Stack, window: u64, parent: u64) -> Option<Vec<u8>> {
    let top = stack.top(window).map(identity);
    let focus = stack.focused(window).map(identity);
    let blur = stack.blur(window).map(identity);
    let cover = stack.cover(window, parent).map(identity);
    let visible = if parent == 0 { stack.accessible(window) } else { None };
    let active: Vec<_> = stack.active(window).map(|s| identity(s.id)).collect();
    let active: Vec<_> = active.iter().map(|id| List(id)).collect();
    let layer = |l: &Layer| match *l {
        Layer::Root { id, .. } => [Text("root"), Int(id.owner as i64), Int(id.generation as i64)],
        Layer::Content(t) => [Text("content"), Int(t.owner as i64), Int(t.generation as i64)],
        Layer::Floating(id) => [Text("floating"), Int(id as i64), Null],
    };
    let layers: Vec<_> = stack.layers(window, parent).iter().map(layer).collect();
    let spoken: Vec<_> = visible.iter().flatten().map(layer).collect();
    let layers: Vec<_> = layers.iter().map(|l| List(l)).collect();
    let spoken: Vec<_> = spoken.iter().map(|l| List(l)).collect();
    reply(&[
        ("active", List(&active)),
        ("top", optional(&top)),
        ("focus", optional(&focus)),
        ("blur", optional(&blur)),
        ("cover", optional(&cover)),
        ("layers", List(&layers)),
        ("accessible", if visible.is_some() { List(&spoken) } else { Null }),
    ])
}

pub(super) fn request(live: &mut LivePage, args: &[Input<'_>]) -> Option<Vec<u8>> {
    let stack = live.modal_stack.get_or_insert_default();
    let page = &mut live.page;
    let mut change = Change::default();
    let mut motion = "none";
    let mut landing_target = None;
    match *args {
        [
            Text("open"),
            id,
            parent,
            List(covered),
            Int(priority),
            List(bind),
            List(policy),
            List(root),
            Bool(blur),
            alpha,
        ] => {
            let &[List(_), _, Bool(full), List(_)] = root else { return None };
            let id = target(id)?;
            let &[Bool(_), Bool(_), Bool(_), Bool(overlay), Null | Bool(_), Bool(_)] = bind else {
                return None;
            };
            let &[Bool(closable), Bool(accepts), Bool(cancels), Bool(loading)] = policy else { return None };
            let mut also = [None; 2];
            for (slot, &window) in covered.iter().enumerate() {
                *also.get_mut(slot)? = Some(integer(window)?);
            }
            let member = Member { full, blur, alpha: number(alpha)?, ..Member::default() };
            let result = plan(page, "modalBindings", bind)?;
            let values = page.session().values();
            let flag = |name| Some(values.lookup(result, name).ok()? == Value::Bool(true));
            let bindings = Bindings {
                blocks: flag("blocks")?,
                preview: flag("preview")?,
                escape: flag("escape")?,
                enter: flag("enter")?,
                any: flag("any")?,
                pointer: flag("pointer")?,
                priority,
                closable,
                accepts,
                cancels,
                loading,
            };
            let layout = plan(page, "modalRoot", root)?;
            let mut writer = Writer(Vec::new());
            writer.value(page.session().values(), layout, 0)?;
            stack.open(id, integer(parent)?, also, overlay, bindings, member);
            return Some(writer.0);
        }
        [Text("ready"), id, List(presentation), source, focus] => {
            let id = target(id)?;
            if stack.sheet(id).is_some_and(|s| s.phase == Phase::Waiting) {
                let focus = match focus {
                    Null => None,
                    Bool(take) => Some(take),
                    _ => return None,
                };
                let result = plan(page, "modalPresentation", presentation)?;
                let values = page.session().values();
                let standalone = values.text(values.lookup(result, "standalone").ok()?).ok()?;
                let selected = |name| Some(values.lookup(result, name).ok()? == Value::Bool(true));
                let pending = if selected("source")? && !matches!(source, Null) {
                    motion = "grow";
                    Some(Source::Button(integer(source)?))
                } else if selected("region")? {
                    motion = "region";
                    Some(Source::Region)
                } else {
                    if selected("snapshot")? {
                        motion = "snapshot";
                    }
                    None
                };
                change = stack.ready(id, &standalone, pending, focus);
            }
        }
        [Text("started"), id, Bool(success), Bool(callback)] => {
            change = stack.started(target(id)?, success, callback);
        }
        [Text("appeared"), id, Bool(covers), Bool(hidden)] => stack.appeared(target(id)?, covers, hidden),
        [Text("close"), id, Bool(key), List(landing), List(destination)] => {
            let id = target(id)?;
            if stack.sheet(id).is_some_and(|s| s.phase != Phase::Closing) {
                let result = plan(page, "modalLanding", landing)?;
                if page.session().values().lookup(result, "stored").ok()? == Value::Bool(true) {
                    let result = plan(page, "modalLandingTarget", destination)?;
                    let values = page.session().values();
                    let target = values.text(values.lookup(result, "target").ok()?).ok()?;
                    if target != "none" {
                        motion = "land";
                        landing_target = Some(target);
                    }
                }
                change = stack.close(id, key, motion == "land");
            }
        }
        [Text("gone"), id, Bool(key)] => change = stack.gone(target(id)?, key),
        [Text("focus"), id, Null] => stack.focus(target(id)?, None),
        [Text("focus"), id, inside] => {
            let id = target(id)?;
            let inside = target(inside)?;
            if inside.window != id.window || stack.sheet(inside).is_none() {
                return None;
            }
            stack.focus(id, Some(inside));
        }
        [Text("handBack"), id, Bool(key)] => change.restore = stack.hand_back(target(id)?, key),
        [Text("policy"), id, Bool(closable), Bool(accepts), Bool(cancels), Bool(loading)] => {
            stack.policy(target(id)?, closable, accepts, cancels, loading);
        }
        [Text("chrome"), id, Bool(full), Bool(blur), alpha] => {
            stack.chrome(target(id)?, full, blur, number(alpha)?);
        }
        [Text("forget"), id] => stack.forget(target(id)?),
        [Text("floating"), window, parent, view, Bool(shown)] => {
            stack.floating(integer(window)?, integer(parent)?, integer(view)?, shown)
        }
        [Text("state"), window, parent] => return state(stack, integer(window)?, integer(parent)?),
        [Text("held"), source] => return reply(&[("count", Int(stack.held(integer(source)?) as i64))]),
        [Text("key"), window, Text(event), Bool(composing)] => {
            let window = integer(window)?;
            let closing: Vec<_> = if event == "pointer" {
                stack.closing_press(window).map(identity).collect()
            } else {
                Vec::new()
            };
            let finish: Vec<_> = closing.iter().map(|id| List(id)).collect();
            let (recipient, fallback) = stack.recipient(window, event, composing);
            if let Some(s) = recipient.filter(|s| s.phase == Phase::Closing) {
                return reply(&[
                    ("finish", List(&finish)),
                    ("recipient", List(&identity(s.id))),
                    ("action", Text("ignore")),
                    ("consume", Bool(true)),
                ]);
            }
            return route(page, recipient, fallback, event, &finish);
        }
        [Text("route"), id, Text(event)] => {
            return route(page, stack.sheet(target(id)?), None, event, &[]);
        }
        _ => return None,
    }
    let dimmed = change.dimmed.map(identity);
    let restore = change.restore.map(identity);
    reply(&[
        ("dimmed", optional(&dimmed)),
        ("restore", optional(&restore)),
        ("motion", Text(motion)),
        ("landing", landing_target.as_deref().map_or(Null, Text)),
        ("hide", change.hide.map_or(Null, |source| Int(source as i64))),
        ("release", change.released.map_or(Null, |source| Int(source as i64))),
        ("regionHold", change.region_hold.map_or(Null, Bool)),
    ])
}

fn route(
    page: &mut Page<'_>,
    recipient: Option<&Sheet>,
    fallback: Option<Target>,
    event: &str,
    finish: &[Input<'_>],
) -> Option<Vec<u8>> {
    let Some(s) = recipient else { return reply(&[("finish", List(finish))]) };
    let Bindings { closable, accepts, cancels, loading, .. } = s.bindings;
    let footer = Record(&[("loading", Bool(loading))]);
    let args = [
        Text(event),
        Bool(s.bindings.escape),
        Bool(s.bindings.pointer),
        Bool(s.phase == Phase::Closing),
        Bool(closable),
        Bool(accepts),
        Bool(cancels),
        footer,
    ];
    let result = plan(page, "modalInput", &args)?;
    let values = page.session().values();
    let action = values.text(values.lookup(result, "action").ok()?).ok()?;
    let consume = values.lookup(result, "consume").ok()? == Value::Bool(true);
    let fallback = fallback.filter(|_| action == "askReturn").map(identity);
    reply(&[
        ("finish", List(finish)),
        ("recipient", List(&identity(s.id))),
        ("action", Text(&action)),
        ("fallback", optional(&fallback)),
        ("consume", Bool(consume || fallback.is_some())),
    ])
}
