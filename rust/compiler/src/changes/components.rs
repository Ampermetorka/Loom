//! What the shared components of a person declare, by name.

use super::record::object;
use crate::{
    Value,
    language::{symbols::Symbols, units::Units},
};
use loom_strings::{canonical, characters};
use std::collections::BTreeMap;

/// The `let` lines of a library, each with its value.
pub fn constants(source: &str) -> impl Iterator<Item = (&str, &str)> {
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    let lines = source.split(['\n', '\r', '\u{b}', '\u{c}', '\u{85}', '\u{2028}', '\u{2029}']);
    lines.filter_map(|line| {
        let (key, value) = line.strip_prefix("let ")?.split_once('=')?;
        let (key, value) = (key.trim(), value.trim());
        (key.starts_with(|c: char| c.is_alphabetic() || c == '_')
            && characters(key).all(|c| c.starts_with(|c: char| c.is_alphanumeric() || c == '_'))
            && !value.is_empty())
        .then_some((key, value))
    })
}

/// The constants of the app, each with the value that the person gave it.
pub fn overridden(prelude: &str, source: &str) -> Value {
    let user: BTreeMap<_, _> = constants(source).map(|(name, value)| (canonical(name), value)).collect();
    let entry = |(name, value): (&str, &str)| {
        let mut fields = vec![("name", Value::string(name)), ("value", Value::string(value))];
        fields.extend(user.get(&canonical(name)).map(|value| ("user", Value::string(value))));
        Value::Record(object(fields))
    };
    Value::list(constants(prelude).map(entry).collect())
}

/// The components of a library, in its order.
pub fn names(source: &str) -> Vec<String> {
    Symbols::new(source, &Units::new(source)).components.into_iter().map(|component| component.name).collect()
}
