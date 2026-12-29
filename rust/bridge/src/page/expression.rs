use super::{LoomBridgeAnswer, bytes, frame::Writer, host::Asker, library::Library, list, packet};
use loom_runtime::{
    binary::DecodeProfile,
    document::{Document, Instruction, decode},
    model::ExprId,
    session::{Input, expression},
};
use std::sync::Arc;

pub(crate) fn prepare(_: u64, source: &[u8]) -> LoomBridgeAnswer {
    super::keep(
        |_| 0,
        || {
            let program = decode(source, DecodeProfile::Standard).ok()?;
            for (index, &name) in program.functions.iter().enumerate() {
                if program.constants.string(name)? != format!("expression.f{index}") {
                    return None;
                }
            }
            Some(program.into_owned())
        },
    )
}

pub(crate) fn evaluate(
    id: u64,
    expr: u32,
    app: bool,
    input: Option<&[u8]>,
    asker: Asker,
) -> LoomBridgeAnswer {
    bytes(|| {
        let program = super::find::<Document<'static>>(id)?;
        packet(input?, |values| {
            let &[slots, locals] = list(values)? else {
                return None;
            };
            let slots = list(slots)?;
            let locals = list(locals)?;
            let code = program.program.expressions.get(expr as usize)?.slice(&program.program.instructions)?;
            if app && slots.len() == program.slots.len() && locals.len() <= 255
                && let [Instruction::Slot(index)] = code
                && let value @ Input::List(items) = *slots.get(index.0 as usize)?
                && items.len() > loom_runtime::values::COLLECTION_LIMIT
            {
                let mut out = Writer(Vec::new());
                out.count(1)?;
                super::library::input(&mut out, value)?;
                return Some(out.0);
            }
            let environment = Arc::new(Library::hosted(asker, true)).environment();
            expression::evaluate(
                &program,
                ExprId(expr),
                slots,
                locals,
                environment,
                app,
                |values, result, work| {
                    let mut out = Writer(Vec::new());
                    out.count(work)?;
                    out.value(values, result, 0)?;
                    Some(out.0)
                },
            )
            .ok()?
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        REFUSED_ANSWER, find, free,
        page::{host, library, motion_tests::test_document},
    };
    use loom_runtime::session::Input::{self, *};

    fn input(items: &[loom_runtime::session::Input<'_>]) -> Vec<u8> {
        let mut writer = Writer(b"LPI1".to_vec());
        library::input(&mut writer, List(items)).unwrap();
        writer.0
    }

    fn take(answer: LoomBridgeAnswer) -> Arc<Vec<u8>> {
        let result = find::<Vec<u8>>(answer.id).unwrap();
        assert!(free(answer.id));
        result
    }

    extern "C" fn ask(_: u64, kind: u32, request: u64, _: usize) {
        if kind == host::TRANSLATION {
            host::answer(request, Some(b"translated"));
        } else if kind == host::FUNCTION {
            let mut reply = Writer(b"LPI1".to_vec());
            library::input(&mut reply, Text("translated")).unwrap();
            host::answer(request, Some(&reply.0));
        }
    }

    fn picked<'a>(expr: &loom_compiler::Expr, slots: &[Input<'a>]) -> Vec<Input<'a>> {
        if expr.deps().is_empty() {
            return Vec::new();
        }
        slots
            .iter()
            .enumerate()
            .map(|(i, &v)| if expr.deps().contains(&i) { v } else { Null })
            .collect()
    }

    fn program(exprs: &[loom_compiler::Expr], count: usize) -> u64 {
        use loom_compiler::{Document, Node, NodeKind, Record, StateSlot, Value};
        let document = Document {
            title: "".into(),
            state: (0..count)
                .map(|i| StateSlot {
                    name: format!("s{i}").into(),
                    initial: Value::Null,
                })
                .collect(),
            exprs: exprs.to_vec(),
            nodes: vec![Node::new(NodeKind::Spacer, vec![], vec![])],
            root: 0,
            functions: vec![],
            actions: vec![],
            handlers: vec![],
            sources: Box::default(),
            meta: Record::empty(),
            extra: None,
        };
        let prepared = prepare(0, &document.encoded().unwrap());
        assert_eq!(prepared.state, crate::DONE);
        prepared.id
    }

    #[test]
    fn an_expression_gets_only_the_slots_it_reads() {
        use loom_compiler::{BinaryOp::Add, EachOp::Map, Expr, Instr::*, Value};

        let mut exprs = [
            Expr::new(vec![Slot(2), JumpIfFalse(4), Slot(70), Jump(5), Apply(1, 0)]),
            Expr::new(vec![Slot(130), Each(Map, 2, 0)]),
            Expr::new(vec![Slot(5), Local(0), Binary(Add)]),
            Expr::new(vec![Push(Value::Int(1))]),
        ];
        Expr::link_for_execution(&mut exprs);
        let slots: Vec<_> = (0..140)
            .map(|i| match i {
                130 => List(&[Int(1), Int(2)]),
                2 => Int(0),
                _ => Int(i),
            })
            .collect();
        let expected: Vec<_> = slots
            .iter()
            .enumerate()
            .map(|(i, &v)| if [2, 5, 70, 130].contains(&i) { v } else { Null })
            .collect();
        assert_eq!(input(&picked(&exprs[0], &slots)), input(&expected));
        assert!(picked(&exprs[3], &slots).is_empty());
        let id = program(&exprs, slots.len());
        let run = |index, values: &[Input<'_>]| {
            let args = input(&[List(values), List(&[Int(3)])]);
            take(evaluate(id, index, false, Some(&args), Asker::new(id, ask)))
        };
        for (i, expr) in exprs.iter().enumerate() {
            let full = run(i as u32, &slots);
            assert_ne!(full[4], 0);
            let mut subset = picked(expr, &slots);
            subset.resize(slots.len(), Null);
            let sparse = run(i as u32, &subset);
            assert_eq!(sparse[..4], full[..4]);
            assert_eq!(sparse[4..], full[4..]);
        }
        assert!(free(id));
    }

    #[test]
    fn an_expression_knows_the_slots_of_the_longest_chain_of_calls() {
        use loom_compiler::{BinaryOp::Add, CALL_DEPTH_LIMIT, Expr, Instr::*, Value, vm::TAIL_DEPTH_LIMIT};

        let mut exprs: Vec<_> = (0..CALL_DEPTH_LIMIT + TAIL_DEPTH_LIMIT)
            .map(|i| {
                let mut code = vec![Apply(i as i32 + 1, 0)];
                if i < CALL_DEPTH_LIMIT {
                    code.extend([Push(Value::Int(1)), Binary(Add)]);
                }
                Expr::new(code)
            })
            .collect();
        exprs.push(Expr::new(vec![Slot(1)]));
        Expr::link_for_execution(&mut exprs);
        let slots = [Int(5), Int(7)];
        let subset = picked(&exprs[0], &slots);
        assert_eq!(input(&subset), input(&[Null, Int(7)]));
        let id = program(&exprs, slots.len());
        let expected = input(&[Int(7 + CALL_DEPTH_LIMIT as i64)]);
        for values in [&slots[..], &subset[..]] {
            let args = input(&[List(values), List(&[])]);
            let result = take(evaluate(id, 0, false, Some(&args), Asker::new(id, ask)));
            assert_eq!(&result[4..], &expected[9..]);
        }
        assert!(free(id));
    }

    #[test]
    fn evaluates_without_opening_a_page_and_reuses_the_program() {
        let source = test_document("state name = \"Ada\"\nText(text: name + \"!\")");
        let program = prepare(0, &source);
        let asker = Asker::new(program.id, ask);
        for name in ["A", "B"] {
            let args = input(&[List(&[Text(name)]), List(&[])]);
            let bytes = take(evaluate(program.id, 0, false, Some(&args), asker));
            let expected = input(&[Text(&format!("{name}!"))]);
            assert_eq!(&bytes[4..], &expected[9..]);
            assert!(u32::from_le_bytes(bytes[..4].try_into().unwrap()) > 0);
            assert_eq!(
                evaluate(program.id, u32::MAX, false, Some(&args), asker).state,
                REFUSED_ANSWER.state
            );
            assert_eq!(
                evaluate(program.id, 0, false, Some(&args[..args.len() - 1]), asker).state,
                REFUSED_ANSWER.state
            );
        }
        assert!(free(program.id));
        assert_eq!(prepare(0, &source[..8]).state, REFUSED_ANSWER.state);
    }

    #[test]
    fn an_app_can_read_its_whole_row_source_across_the_expression_limit() {
        let program = prepare(0, &test_document("state rows = []\nText(text: rows)"));
        let asker = Asker::new(program.id, ask);
        let rows = vec![Int(17); loom_runtime::values::COLLECTION_LIMIT + 1];
        let args = input(&[List(&[List(&rows)]), List(&[])]);
        assert_eq!(evaluate(program.id, 0, false, Some(&args), asker).state, REFUSED_ANSWER.state);
        let bytes = take(evaluate(program.id, 0, true, Some(&args), asker));
        assert_eq!(&bytes[4..], &input(&rows)[4..]);
        assert!(free(program.id));
    }

    #[test]
    fn calls_only_the_numbered_host_bindings() {
        let mut source = test_document("import format\nstate n = 2\nText(text: format.number(n))");
        assert_eq!(prepare(0, &source).state, REFUSED_ANSWER.state);
        let name = b"format.number";
        let index = source
            .windows(name.len())
            .position(|word| word == name)
            .unwrap();
        source[index..index + name.len()].copy_from_slice(b"expression.f0");
        let program = prepare(0, &source);
        let args = input(&[List(&[Int(3)]), List(&[])]);
        let bytes = take(evaluate(
            program.id,
            0,
            false,
            Some(&args),
            Asker::new(program.id, ask),
        ));
        assert_eq!(&bytes[4..], &input(&[Text("translated")])[9..]);
        assert!(free(program.id));
    }

    #[test]
    fn standalone_amounts_use_the_same_locale_fields_as_pages() {
        extern "C" fn separators(_: u64, kind: u32, request: u64, _: usize) {
            if kind == host::LOCALE_FIELDS
                && host::with_fast_request(request, |bytes| bytes == [87, 0, 0, 0, 0]) == Some(true)
            {
                host::answer(request, Some(&input(&[Text(","), Text(" ")])));
            }
        }
        let source = test_document("state n = 0\nText(text: formatUnits(n, 2))");
        let program = prepare(0, &source);
        let args = input(&[List(&[Int(123456)]), List(&[])]);
        let bytes = take(evaluate(program.id, 0, false, Some(&args), Asker::new(program.id, separators)));
        assert_eq!(&bytes[4..], &input(&[Text("1 234,56")])[9..]);
        assert!(free(program.id));
    }

    #[test]
    fn resolves_localization_with_the_host() {
        let source = test_document("state key = \"hello\"\nText(text: l10n(key))");
        let program = prepare(0, &source);
        let args = input(&[List(&[Text("world")]), List(&[])]);
        let bytes = take(evaluate(
            program.id,
            0,
            false,
            Some(&args),
            Asker::new(program.id, ask),
        ));
        assert_eq!(&bytes[4..], &input(&[Text("translated")])[9..]);
        assert!(free(program.id));
    }
}
