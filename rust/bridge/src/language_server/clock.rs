use super::deliveries;
use loom_compiler::{Record, Value, json};
use loom_runtime::session::{Input, packet};

pub fn bind(_: u64, input: &[u8]) -> crate::LoomBridgeAnswer {
    crate::bytes(|| {
        packet::unpacked(input, 2_000_032, |input| {
            let Input::List([Input::Bool(live), Input::Record(scripts)]) = input else {
                return None;
            };
            let compiled = scripts
                .iter()
                .map(|(name, script)| ((*name).into(), deliveries::bind_script(*script, *live)));
            let mut text = String::new();
            json::write_value(&Value::Record(Record::from_pairs(compiled)), &mut text);
            Some(text.into_bytes())
        })?
    })
}
