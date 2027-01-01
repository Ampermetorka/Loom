use crate::ink::hex_rgb;
use crate::marks::Diagnostic;
use crate::popup::{Access, CompletionItem, DocEntry, ItemKind, ParameterDoc};
use loom_compiler::Value;
use std::collections::HashMap;

pub(super) fn text(value: Option<&Value>) -> &str {
    value.and_then(Value::as_str).unwrap_or_default()
}

fn optional(value: Option<&Value>) -> Option<String> {
    value.and_then(Value::as_str).map(Into::into)
}

pub(super) fn number(value: Option<&Value>) -> f64 {
    value.and_then(Value::as_double).unwrap_or_default()
}

pub(super) fn whole(value: Option<&Value>) -> i64 {
    value.and_then(Value::as_int).unwrap_or_default()
}

pub(super) fn place(value: Option<&Value>) -> usize {
    usize::try_from(whole(value)).unwrap_or_default()
}

pub(super) fn flag(value: Option<&Value>) -> bool {
    value == Some(&Value::Bool(true))
}

pub(super) fn items(value: Option<&Value>) -> &[Value] {
    value.and_then(Value::as_list).unwrap_or_default()
}

pub(super) fn field<'a>(record: Option<&'a Value>, name: &str) -> Option<&'a Value> {
    record.and_then(Value::as_record)?.get(name)
}

pub(super) fn diagnostic(value: &Value) -> Diagnostic {
    let value = |name| field(Some(value), name);
    Diagnostic {
        line: place(value("line")),
        column: place(value("column")),
        message: text(value("message")).into(),
        is_error: flag(value("isError")),
    }
}

pub(super) fn colors(value: Option<&Value>) -> HashMap<String, String> {
    let Some(record) = value.and_then(Value::as_record) else { return HashMap::new() };
    let color = |parts: &Value| {
        let part = |index| number(items(Some(parts)).get(index));
        hex_rgb(part(0), part(1), part(2), part(3))
    };
    record.iter().map(|(name, parts)| (name.to_string(), color(parts))).collect()
}

pub(super) fn parameters(value: Option<&Value>) -> Vec<ParameterDoc> {
    let parameter = |record: &Value| {
        let value = |name| field(Some(record), name);
        ParameterDoc {
            name: text(value("name")).into(),
            type_name: optional(value("type")),
            default_value: optional(value("default")),
            optional: flag(value("optional")),
            summary: optional(value("summary")),
        }
    };
    items(value).iter().map(parameter).collect()
}

fn access(value: Option<&Value>) -> Option<Access> {
    [Access::Public, Access::User, Access::App].into_iter().find(|access| access.name() == text(value))
}

pub(super) fn doc(record: &Value) -> DocEntry {
    let value = |name| field(Some(record), name);
    DocEntry {
        name: text(value("name")).into(),
        kind: text(value("kind")).into(),
        category: text(value("category")).into(),
        parameters: parameters(value("parameters")),
        return_type: optional(value("returns")),
        access: access(value("access")),
        permission: optional(value("permission")),
        summary: text(value("summary")).into(),
        signature: text(value("signature")).into(),
        detail: text(value("detail")).into(),
        return_shape: optional(value("shape")),
        example: optional(value("example")),
    }
}

pub(super) fn item(record: &Value) -> Option<CompletionItem> {
    let value = |name| field(Some(record), name);
    Some(CompletionItem {
        label: text(value("label")).into(),
        insert: text(value("insert")).into(),
        detail: text(value("detail")).into(),
        kind: ItemKind::named(text(value("kind")))?,
        summary: text(value("summary")).into(),
        access: access(value("access")),
        permission: optional(value("permission")),
        doc: value("doc").filter(|value| **value != Value::Null).map(doc),
    })
}
