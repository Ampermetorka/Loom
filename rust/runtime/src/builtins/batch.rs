use super::{
    call,
    canonical::Forms,
    collection, emoji, format_host,
    graphemes::{self, Cluster},
};
use crate::binary::Constants;
use crate::model::Value;
use crate::values::{Arena, COLLECTION_LIMIT, Error, Result, STATE_BYTES, Values};

#[derive(Clone, Copy)]
pub(crate) struct Request<'a> {
    pub(crate) opcode: u8,
    pub(crate) arguments: &'a [Value],
}
pub(crate) enum Reply {
    Value(Value),
    Format(Vec<Value>),
    Graphemes(Vec<Cluster>, Vec<Cluster>),
    Emoji(Vec<u8>),
    Canonical(Forms),
}

pub(crate) fn finish(
    constants: &Constants<'_>,
    arena: &mut Arena,
    req: Request<'_>,
    answer: Reply,
) -> Result<Value> {
    let args = req.arguments;
    match (req.opcode, answer) {
        (_, Reply::Value(value)) => Ok(value),
        (op, Reply::Format(facts)) => format_host::finish(constants, arena, op, args, &facts),
        (op, Reply::Graphemes(source, part)) => {
            graphemes::resolve(constants, arena, op, args, &source, &part)
        }
        (101, Reply::Emoji(properties)) => emoji::normalize(
            constants,
            arena,
            args.first().copied().unwrap_or(Value::Null),
            Some(&properties),
        ),
        (op @ (62 | 64), Reply::Canonical(forms)) => {
            super::wire::with_forms(constants, arena, op, args, &forms)
        }
        (op @ (4 | 5 | 11 | 19 | 22 | 41 | 49 | 68 | 74), Reply::Canonical(forms)) => {
            collection::with_forms(constants, arena, op, args, &forms)
        }
        _ => Err(Error::InvalidReference),
    }
}
pub(crate) trait Host {
    fn provides_localization(&self) -> bool;
    fn observes_seeds(&self) -> bool;
    fn integer_format(&self) -> Option<&super::locale_integer::LocaleInteger> {
        None
    }
    fn resolve(
        &mut self,
        constants: &Constants<'_>,
        arena: &mut Arena,
        requests: &[Request<'_>],
        answers: &mut Vec<Reply>,
    ) -> Result<()>;
}
fn supports_host(op: u8) -> bool {
    matches!(op,0..=5|11|19|20|22|24|31..=33|41|46|47|49|55..=60|62|64|66..=68|74|75|81..=87|96|101..=103|106|107)
}
pub(crate) fn evaluate(
    constants: &Constants<'_>,
    arena: &mut Arena,
    calls: &[Request<'_>],
    host: &mut impl Host,
    output: &mut Vec<Value>,
) -> Result<()> {
    let mark = arena.mark();
    let result = run(constants, arena, calls, host, output);
    if result.is_err() {
        arena.rewind(mark);
    }
    result
}

fn run(
    constants: &Constants<'_>,
    arena: &mut Arena,
    calls: &[Request<'_>],
    host: &mut impl Host,
    output: &mut Vec<Value>,
) -> Result<()> {
    if calls.len() > COLLECTION_LIMIT {
        return Err(Error::Limit("builtin batch"));
    }
    let mut result = Vec::with_capacity(calls.len());
    let mut pending = Vec::new();
    let mut positions = Vec::new();
    for (i, &req) in calls.iter().enumerate() {
        if req.arguments.len() > u8::MAX as usize {
            return Err(Error::Limit("builtin arity"));
        }
        if req.opcode == 55
            && let Some(format) = host.integer_format()
            && let Some(&number) = req.arguments.first()
            && let Some(text) = format.text(number, &mut [0; 256])
        {
            result.push(arena.push_text(text)?);
            continue;
        }
        let bound = matches!(req.opcode, 13 | 61) && host.provides_localization()
            || req.opcode == 40 && host.observes_seeds();
        if !bound {
            match call(constants, arena, req.opcode, req.arguments) {
                Ok(v) => {
                    result.push(v);
                    continue;
                }
                Err(Error::Unsupported(_)) if supports_host(req.opcode) => (),
                Err(e) => return Err(e),
            }
        }
        positions.push(i);
        pending.push(req);
        result.push(Value::Null);
    }
    if !pending.is_empty() {
        let mut answers = Vec::with_capacity(pending.len());
        host.resolve(constants, arena, &pending, &mut answers)?;
        if answers.len() != pending.len() {
            return Err(Error::InvalidReference);
        }
        let mut remaining = STATE_BYTES;
        for (index, answer) in positions.into_iter().zip(answers) {
            let value = finish(constants, arena, calls[index], answer)?;
            Values { constants, arena }.charge_state(value, &mut remaining, 0)?;
            result[index] = value;
        }
    }
    *output = result;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Value::*;
    #[derive(Default)]
    struct Recorder {
        packets: usize,
        seen: Vec<u8>,
        missing: bool,
    }
    impl Host for Recorder {
        fn provides_localization(&self) -> bool {
            true
        }
        fn observes_seeds(&self) -> bool {
            false
        }
        fn resolve(
            &mut self,
            _: &Constants<'_>,
            _: &mut Arena,
            calls: &[Request<'_>],
            answers: &mut Vec<Reply>,
        ) -> Result<()> {
            self.packets += 1;
            for call in calls {
                self.seen.push(call.opcode);
                if !self.missing {
                    answers.push(Reply::Value(Int(self.seen.len() as i64)))
                }
            }
            Ok(())
        }
    }
    #[test]
    fn sends_independent_host_reads_together_and_retains_call_order() {
        let c = Constants::default();
        let mut a = Arena::default();
        let mut host = Recorder::default();
        let calls = [
            Request {
                opcode: 55,
                arguments: &[Int(2)],
            },
            Request {
                opcode: 89,
                arguments: &[Int(13), Int(7)],
            },
            Request {
                opcode: 60,
                arguments: &[Int(74)],
            },
            Request {
                opcode: 60,
                arguments: &[Int(-1)],
            },
        ];
        let mut output = vec![];
        evaluate(&c, &mut a, &calls, &mut host, &mut output).unwrap();
        assert_eq!(host.packets, 1);
        assert_eq!(host.seen, [55, 60]);
        assert_eq!(output, [Int(1), Int(5), Int(2), Null]);
        host.missing = true;
        let before = a.used_bytes();
        let mut calls = calls;
        calls[1] = Request {
            opcode: 1,
            arguments: &[Int(10)],
        };
        assert_eq!(
            evaluate(&c, &mut a, &calls, &mut host, &mut output),
            Err(Error::InvalidReference)
        );
        assert_eq!(output, [Int(1), Int(5), Int(2), Null]);
        assert_eq!(before, a.used_bytes());
    }

    #[test]
    fn a_format_asks_the_host_only_after_its_arguments_are_checked() {
        let c = Constants::default();
        let mut a = Arena::default();
        let mut text = |s: &str| a.string(s.to_owned()).unwrap();
        let [skeleton, typo, short, zone] = ["yMd", "y?d", "short", "Asia/Dubai"].map(&mut text);
        let [current, locale, lunar, empty] = ["current", "locale", "lunar", ""].map(&mut text);
        let [longest, longer] = [64, 65].map(|n| text(&"y".repeat(n)));
        let last = 253_402_300_799;
        let calls: &[(u8, &[Value], bool)] = &[
            (57, &[Int(0), skeleton], true),
            (57, &[Int(0), short], true),
            (57, &[Int(0), typo], false),
            (57, &[Int(last + 1), skeleton], false),
            (60, &[Int(last)], true),
            (60, &[Int(last + 1)], false),
            (60, &[Int(-1)], false),
            (60, &[Double(f64::INFINITY)], false),
            (81, &[Int(-last), zone], true),
            (81, &[Int(-last - 1), zone], false),
            (82, &[Int(23), Int(59)], true),
            (82, &[Int(24), Int(0)], false),
            (82, &[Int(0), Int(60)], false),
            (82, &[Int(-1), Int(0)], false),
            (84, &[skeleton], true),
            (84, &[typo], false),
            (84, &[empty], false),
            (103, &[Int(0), longest], true),
            (103, &[Int(0), longer, Null, Null, current], false),
            (103, &[Int(0), empty], false),
            (103, &[Int(last + 1), skeleton], false),
            (103, &[Int(0), skeleton, Null, Null, current], true),
            (103, &[Int(0), skeleton, Null, Null, locale], true),
            (103, &[Int(0), skeleton, Null, Null, empty], false),
            (103, &[Int(0), skeleton, Null, Null, lunar], false),
        ];
        for (at, &(opcode, arguments, asks)) in calls.iter().enumerate() {
            let mut host = Recorder::default();
            let mut output = vec![];
            evaluate(&c, &mut a, &[Request { opcode, arguments }], &mut host, &mut output).unwrap();
            assert_eq!(host.seen, if asks { vec![opcode] } else { vec![] }, "{at}");
            assert_eq!(output != [Null], asks, "{at}");
        }
    }
}
