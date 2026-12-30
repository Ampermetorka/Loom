use super::*;
use loom_code_editor::{CodeEditor, EditorAnswer};
use loom_compiler::{Record, Value as Plain};
use loom_runtime::{host::Effect, session::packet, values::STRING_BYTES};

pub(super) fn editor(session: &Session<'_>) -> Option<Box<CodeEditor>> {
    let Some(Value::Record(meta)) = session.document().meta else { return None };
    let values = session.values();
    let (keys, fields) = values.record(meta).ok()?;
    let index = keys.iter().position(|&key| values.string(key).ok() == Some("codeEditor"))?;
    (session.trust() == Trust::App && fields[index] == Value::Bool(true)).then(Box::default)
}

pub(super) fn effects(live: &mut LivePage) -> Option<Option<Vec<u8>>> {
    match &mut live.code {
        Some(editor) => answered(&mut live.page, editor).map(Some),
        None => Some(None),
    }
}

fn answered(page: &mut Page<'static>, editor: &mut CodeEditor) -> Option<Vec<u8>> {
    let mut out = frame::Writer(vec![0; 4]);
    let mut count = 0;
    for _ in 0..64 {
        let session = page.session();
        let values = session.values();
        let (mut answer, mut input) = (EditorAnswer::default(), 0);
        count += frame::effect_list(&mut out, session, true, |effect| {
            let Effect::Emit { name, args, direct, .. } = effect else { return false };
            let args: Option<Vec<_>> = args.iter().map(|&value| plain(values, value)).collect();
            let is_taken = values
                .string(*name)
                .ok()
                .zip(args)
                .is_some_and(|(name, args)| editor.receive(name, &args, &mut answer));
            input |= if is_taken && *direct { 128 } else { 0 };
            is_taken
        })?;
        count += answer.events.len();
        for (name, args) in answer.events {
            out.byte(3 | input)?;
            out.string(name)?;
            out.count(args.len())?;
            args.iter().try_for_each(|value| write(&mut out, value))?;
        }
        if answer.states.is_empty() {
            out.0[..4].copy_from_slice(&u32::try_from(count).ok()?.to_le_bytes());
            return Some(out.0);
        }
        set(page, answer.states)?;
    }
    None
}

fn set(page: &mut Page<'static>, states: Vec<(&'static str, Plain)>) -> Option<()> {
    let fits = |value: &Plain| value.as_str().is_none_or(|text| text.len() <= STRING_BYTES);
    let (names, values): (Vec<_>, Vec<_>) = states.into_iter().filter(|(_, value)| fits(value)).unzip();
    let mut packed = frame::Writer(b"LPI1".to_vec());
    write(&mut packed, &Plain::list(values))?;
    let before = page.session().revision();
    packet::unpacked(&packed.0, usize::MAX, |values| {
        let document = page.session().document();
        let slot = |name| document.slots.iter().position(|slot| document.constants.string(slot.name) == Some(name));
        let events = names
            .iter()
            .zip(list(values)?)
            .map(|(name, &value)| Some(Event::Set(SlotId(slot(name)?.try_into().ok()?), value)));
        let events = events.collect::<Option<Vec<_>>>()?;
        page.with_session(|session| session.step(&events)).ok()
    })??;
    if page.begin_idle_effects(before) {
        super::effects::sync(page);
    }
    Some(())
}

fn plain(values: Values<'_>, value: Value) -> Option<Plain> {
    Some(match value {
        Value::Null => Plain::Null,
        Value::Bool(flag) => Plain::Bool(flag),
        Value::Int(number) => Plain::Int(number),
        Value::Double(number) => Plain::Double(number),
        Value::String(text) => Plain::string(values.string(text).ok()?),
        Value::List(items) => {
            Plain::list(values.list(items).ok()?.iter().map(|&item| plain(values, item)).collect::<Option<_>>()?)
        }
        Value::Record(record) => {
            let (keys, fields) = values.record(record).ok()?;
            let pairs = keys
                .iter()
                .zip(fields)
                .map(|(&key, &field)| Some((values.string(key).ok()?.into(), plain(values, field)?)));
            Plain::Record(Record::from_pairs(pairs.collect::<Option<Vec<_>>>()?))
        }
        Value::Spans(_) => return None,
    })
}

fn write(out: &mut frame::Writer, value: &Plain) -> Option<()> {
    match value {
        Plain::Null | Plain::LongList(_) => out.byte(0),
        Plain::Bool(flag) => out.byte(if *flag { 2 } else { 1 }),
        Plain::Int(number) => {
            out.byte(3)?;
            out.put(&number.to_le_bytes())
        }
        Plain::Double(number) => {
            out.byte(4)?;
            out.floats(&[*number])
        }
        Plain::String(text) => {
            out.byte(5)?;
            out.string(text)
        }
        Plain::List(items) => {
            out.byte(6)?;
            out.count(items.len())?;
            items.iter().try_for_each(|item| write(out, item))
        }
        Plain::Record(record) => {
            out.byte(7)?;
            out.count(record.len())?;
            record.iter().try_for_each(|(name, item)| {
                out.string(name)?;
                write(out, item)
            })
        }
    }
}
