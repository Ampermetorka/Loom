use super::*;
use crate::binary::LIMITS;
use std::sync::OnceLock;

pub(crate) fn decode_expressions<'a>(bytes: &'a [u8], names: &[&'a str]) -> Result<(Document<'a>, usize)> {
    let mut reader = Reader::new(bytes, DecodeProfile::Standard)?;
    let mut limits = Counts {
        slots: LIMITS.states,
        functions: LIMITS.functions,
        ..Counts::default()
    };
    let program = reader.expression_table(&mut limits)?;
    if reader.position != bytes.len() {
        return Err(reader.error("trailing bytes"));
    }
    let mut slots = 0;
    let mut functions = 0;
    for instruction in &program.instructions {
        match instruction {
            Instruction::Slot(id) => slots = slots.max(id.0 as usize + 1),
            Instruction::Host(id, _) => functions = functions.max(*id as usize + 1),
            _ => {}
        }
    }
    let title = reader.add_string("");
    static NAMES: [OnceLock<String>; LIMITS.functions as usize] =
        [const { OnceLock::new() }; LIMITS.functions as usize];
    let functions = NAMES[..functions]
        .iter()
        .enumerate()
        .map(|(i, number)| {
            let number = || number.get_or_init(|| format!("expression.f{i}")).as_str();
            reader.add_string(names.get(i).copied().unwrap_or_else(number))
        })
        .collect();
    let document = Document {
        title,
        slots: Vec::new(),
        functions,
        constants: reader.constants,
        program,
        tree: NodeTable::default(),
        root: NodeId(0),
        handlers: Vec::new(),
        sources: Vec::new(),
        meta: None,
    };
    Ok((document, slots))
}
