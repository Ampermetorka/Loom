use loom_compiler::{
    BinaryOp::Add,
    EachOp::Map,
    Expr,
    Instr::{Apply, Binary, Each, Field, Local, Slot},
    SlotField,
};

fn field(slot: usize, name: &str) -> SlotField {
    SlotField { slot, name: name.into() }
}

#[test]
fn linking_keeps_independent_expressions_and_finds_a_last_caller() {
    let leaves: Vec<_> = (0..96).map(|i| Expr::new(vec![Slot(i), Field("value".into())])).collect();
    let mut expressions = Vec::new();
    Expr::link_for_execution(&mut expressions);
    assert!(expressions.is_empty());
    expressions.clone_from(&leaves);
    Expr::link_for_execution(&mut expressions);
    assert_eq!(expressions, leaves);
    expressions.push(Expr::new(vec![Apply(95, 0), Apply(0, 0), Binary(Add)]));
    Expr::link_for_execution(&mut expressions);
    let (last, others) = expressions.split_last().unwrap();
    assert_eq!(others, leaves);
    assert_eq!(last.field_deps(), [field(95, "value"), field(0, "value")]);
}

#[test]
fn ordered_calls_include_later_leaves_and_keep_field_order() {
    let mut expressions = [
        Expr::new(vec![Slot(0), Field("tax".into()), Apply(2, 0), Binary(Add)]),
        Expr::new(vec![Slot(1), Field("amount".into()), Apply(0, 0), Binary(Add)]),
        Expr::new(vec![Slot(0), Field("amount".into()), Slot(0), Field("tax".into()), Binary(Add)]),
    ];
    Expr::link_for_execution(&mut expressions);
    assert_eq!(expressions[1].field_deps(), [field(1, "amount"), field(0, "tax"), field(0, "amount")]);
    assert!(expressions[1].whole_deps().is_empty());
    let linked = expressions.clone();
    Expr::link_for_execution(&mut expressions);
    assert_eq!(expressions, linked);
}

#[test]
fn forward_calls_propagate_fields_and_captured_locals_across_passes() {
    let mut expressions = [
        Expr::new(vec![Slot(0), Each(Map, 1, 1)]),
        Expr::new(vec![Slot(1), Each(Map, 2, 3)]),
        Expr::new(vec![Local(0), Slot(65), Field("price".into()), Binary(Add)]),
    ];
    Expr::link_for_execution(&mut expressions);
    let first = &expressions[0];
    assert!(first.uses_locals());
    assert!(first.whole_deps().contains(&1));
    assert!(first.deps().contains(&65));
    assert_eq!(first.field_deps(), [field(65, "price")]);
}

#[test]
fn mutual_calls_propagate_fields_around_the_cycle() {
    let mut expressions: Vec<_> =
        (0..3).map(|i| Expr::new(vec![Slot(i), Field("value".into()), Apply((i + 1) % 3, 0), Binary(Add)])).collect();
    Expr::link_for_execution(&mut expressions);
    assert_eq!(expressions.len(), 3);
    for (expr, [a, b, c]) in expressions.iter().zip([[0, 1, 2], [1, 2, 0], [2, 0, 1]]) {
        assert_eq!(expr.field_deps(), [field(a, "value"), field(b, "value"), field(c, "value")]);
    }
}

#[test]
fn facts_of_an_expression_equal_a_second_look_at_its_code() {
    use loom_compiler::Instr::{Index, MakeList};
    use std::collections::BTreeSet;

    let mut seed = 5_u64;
    let mut below = |limit: usize| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) as usize % limit
    };
    for _ in 0..400 {
        let code = (0..below(9))
            .map(|_| match below(10) {
                0..=2 => Slot(if below(4) == 0 { 60 + below(80) } else { below(5) } as i32),
                3 | 4 => Field(["a", "b", "c"][below(3)].into()),
                5 => Local(below(3) as i32),
                6 => Index,
                7 => MakeList(below(3) as u16),
                8 => Apply(below(400) as i32, 0),
                _ => Each(Map, below(400) as i32, below(3) as u8),
            })
            .collect();
        let expr = Expr::new(code);
        let mut deps = BTreeSet::new();
        let mut whole = BTreeSet::new();
        let mut fields = Vec::new();
        for (place, op) in expr.code.iter().enumerate() {
            let Slot(slot) = op else { continue };
            let slot = *slot as usize;
            deps.insert(slot);
            if let Some(Field(name)) = expr.code.get(place + 1) {
                let key = field(slot, name);
                if !fields.contains(&key) {
                    fields.push(key);
                }
            } else {
                whole.insert(slot);
            }
        }
        assert!(expr.deps().iter().copied().eq(deps));
        assert!(expr.whole_deps().iter().copied().eq(whole));
        assert_eq!(expr.field_deps(), fields);
    }
}
