pub use loom_compiler::fixture::{Block, COMMANDS, Step, parse};

use crate::{Record, files, runner::steps, scenario::Scenarios};
use std::{collections::BTreeMap, path::Path};

pub fn check(block: &Block) -> impl Iterator<Item = (u32, String)> + '_ {
    let mut errors: Vec<_> = loom_compiler::fixture::check(block).collect();
    for (i, step) in block.steps.iter().enumerate() {
        let name = step.name.as_str();
        let setup = matches!(name, "fixture" | "scenario");
        if (setup && i != 0) || (!setup && !COMMANDS.contains(&name)) {
            continue;
        }
        let keys: Vec<_> = step
            .arguments
            .iter()
            .filter_map(|(key, _)| key.as_deref())
            .collect();
        let count = step.arguments.len() - keys.len();
        if let Err(message) = steps::validate(name, count, &keys, setup) {
            errors.push((step.line, message));
        }
    }
    errors.sort_by_key(|&(line, _)| line);
    errors.into_iter()
}

impl Scenarios {
    pub fn load(screen: &Path) -> Result<Self, String> {
        match Self::load_if_present(screen, |file| files::bytes(file, 2 << 20, true), Self::loom)? {
            Some(scenarios) => Ok(scenarios),
            None => Self::build(&Record::empty(), BTreeMap::new()),
        }
    }
    pub fn loom(source: &str) -> Result<Self, String> {
        use crate::runner::expression::{Constant, evaluate};
        Self::parse(source, |expr| evaluate(expr, &Constant))
    }
}
