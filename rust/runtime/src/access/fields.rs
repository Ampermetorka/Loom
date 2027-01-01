use super::{
    AccessNode, Role,
    actions::{holds, last, properties},
    key,
};
use crate::controls::{
    batch::TextContentType,
    field::TextEdit,
    field_label::{LINE_LIMIT, field_prefix},
};
use crate::layout::{page::PageLayout, tree::Kind};
use crate::session::Session;
use crate::values::Result;
use std::borrow::Cow;

pub struct SpokenField<'a> {
    pub edit: Cow<'a, TextEdit>,
    pub prefix: Cow<'a, str>,
    pub is_edited: bool,
}

pub(crate) fn has_secret_name(session: &Session<'_>, instance: u32) -> Result<bool> {
    let field = last(properties(session, instance)?, key::SECRET_FIELD);
    let name = field.map_or(Ok(String::new()), |p| session.values().text(p.value))?;
    Ok(!name.is_empty())
}

pub fn is_secret(session: &Session<'_>, instance: u32) -> Result<bool> {
    Ok(has_secret_name(session, instance)? || is_masked(session, instance)?)
}

pub(crate) fn is_masked(session: &Session<'_>, instance: u32) -> Result<bool> {
    holds(session, instance, key::SECURE)
}

pub fn private_content(name: &str) -> bool {
    matches!(name, "password" | "newPassword" | "oneTimeCode" | "passcode")
}

pub(crate) fn is_private(session: &Session<'_>, instance: u32) -> Result<bool> {
    let is_code = session.instances().get(instance as usize).is_some_and(|node| node.kind == Kind::CodeField as u8);
    let content = last(properties(session, instance)?, key::CONTENT_TYPE);
    let content = content.map_or(Ok(String::new()), |p| session.values().text(p.value))?;
    Ok(is_code || private_content(&content) || is_secret(session, instance)?)
}

pub(crate) fn is_user_name(session: &Session<'_>, instance: u32) -> Result<bool> {
    let kind = last(properties(session, instance)?, key::CONTENT_TYPE);
    let kind = kind.map_or(Ok(String::new()), |p| session.values().text(p.value))?;
    Ok(TextContentType::parse(&kind) == Some(TextContentType::Username))
}

pub fn spoken_field<'a>(session: &'a Session<'_>, page: &'a PageLayout, node: &AccessNode) -> Result<Option<SpokenField<'a>>> {
    let instance = node.instance;
    let kind = page.layout.tree.n(node.element).kind;
    let is_field = node.role == Role::TextField && matches!(kind, Kind::TextField | Kind::SearchField | Kind::TokenField);
    if !is_field || is_secret(session, instance)? {
        return Ok(None);
    }
    if let Some(active) = page.active_field(instance) {
        return Ok(Some(SpokenField { edit: Cow::Borrowed(&active.edit), prefix: active.prefix.as_str().into(), is_edited: true }));
    }
    let (values, properties) = (session.values(), properties(session, instance)?);
    let multiline = last(properties, LINE_LIMIT).and_then(|p| values.integer(p.value)).unwrap_or(1) > 1;
    let prefix = field_prefix(values, properties, kind, multiline);
    let edit = TextEdit::new(&page.content(session, instance)?.0, 0, multiline);
    Ok(Some(SpokenField { edit: Cow::Owned(edit), prefix, is_edited: false }))
}
