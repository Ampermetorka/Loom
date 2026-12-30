use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use crate::access::AccessHost;
use crate::binary::Constants;
use crate::host::{Binding, Kind};
use crate::layout::page::TextHost;
use crate::model::{Trust, Value};
use crate::page::{Page, Surface};
use crate::session::{Event, Session};
use crate::span_storage::SpanRun;
use crate::values::{Arena, COLLECTION_LIMIT, Error, Result, STRING_BYTES, VALUE_DEPTH, Values};

pub const MAX_DESTINATIONS: usize = 16;
pub const MAX_TOPIC_BYTES: usize = 128;
pub const MAX_PAYLOAD_BYTES: usize = 16_384;
pub const MAX_JOURNAL_INPUT_BYTES: usize = 4_096;
pub const MAX_JOURNAL_ENTRY_BYTES: usize = 2_048;
pub const MAX_JOURNAL_ENTRIES: usize = 128;
pub const MAX_QUEUED_MESSAGES: usize = 32;
pub const TOKEN_CAPACITY: f64 = 64.0;
pub const TOKEN_REFILL_PER_SECOND: f64 = 32.0;

pub const BINDINGS: [Binding<'static>; 2] = [
    Binding {
        name: "events.send",
        kind: Kind::Action,
        access: Trust::Untrusted,
        min_arguments: 2,
        max_arguments: 2,
        replies: &[],
    },
    Binding {
        name: "journal.print",
        kind: Kind::Action,
        access: Trust::Untrusted,
        min_arguments: 1,
        max_arguments: 1,
        replies: &[],
    },
];

static NEXT_SCOPE_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Debug, PartialEq)]
pub struct ScopeSpanRun {
    pub location: u32,
    pub length: u32,
    pub attributes: ScopeValue,
    pub attribute_bytes: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ScopeValue {
    Null,
    Bool(bool),
    Int(i64),
    Double(f64),
    String(String),
    List(Vec<ScopeValue>),
    Record(Vec<(String, ScopeValue)>),
    Spans {
        text: String,
        plain: bool,
        runs: Vec<ScopeSpanRun>,
    },
}

impl ScopeValue {
    pub fn from_runtime(values: Values<'_>, value: Value) -> Result<Self> {
        Self::read(values, value, 0)
    }

    fn read(values: Values<'_>, value: Value, depth: usize) -> Result<Self> {
        if depth > VALUE_DEPTH {
            return Err(Error::Limit("value depth"));
        }
        Ok(match value {
            Value::Null => Self::Null,
            Value::Bool(v) => Self::Bool(v),
            Value::Int(v) => Self::Int(v),
            Value::Double(v) => Self::Double(v),
            Value::String(id) => Self::String(values.string(id)?.to_owned()),
            Value::List(range) => {
                let items = values.list(range)?;
                let mut out = Vec::with_capacity(items.len());
                for &item in items {
                    out.push(Self::read(values, item, depth + 1)?);
                }
                Self::List(out)
            }
            Value::Record(id) => {
                let (keys, items) = values.record(id)?;
                let mut out = Vec::with_capacity(keys.len());
                for (&key, &item) in keys.iter().zip(items) {
                    out.push((
                        values.string(key)?.to_owned(),
                        Self::read(values, item, depth + 1)?,
                    ));
                }
                Self::Record(out)
            }
            Value::Spans(id) => {
                let spans = values.spans(id)?;
                let text = values.string(spans.text)?.to_owned();
                let mut runs = Vec::with_capacity(spans.runs.len());
                for run in spans.runs {
                    runs.push(ScopeSpanRun {
                        location: run.location,
                        length: run.length,
                        attributes: Self::read(values, run.attributes, depth + 1)?,
                        attribute_bytes: run.attribute_bytes,
                    });
                }
                Self::Spans {
                    text,
                    plain: spans.plain,
                    runs,
                }
            }
        })
    }

    pub(crate) fn import(&self, constants: &Constants<'_>, arena: &mut Arena) -> Result<Value> {
        self.import_at(constants, arena, 0)
    }

    fn import_at(&self, constants: &Constants<'_>, arena: &mut Arena, depth: usize) -> Result<Value> {
        if depth > VALUE_DEPTH {
            return Err(Error::Limit("input value"));
        }
        Ok(match self {
            Self::Null => Value::Null,
            Self::Bool(v) => Value::Bool(*v),
            Self::Int(v) => Value::Int(*v),
            Self::Double(v) => Value::Double(*v),
            Self::String(text) => {
                if text.len() > STRING_BYTES {
                    return Err(Error::Limit("input string"));
                }
                arena.push_text(text)?
            }
            Self::List(items) => {
                if items.is_empty() {
                    return Ok(arena.empty_list());
                }
                if items.len() > COLLECTION_LIMIT {
                    return Err(Error::Limit("input value"));
                }
                arena.import_items(None, items.len(), |a, i| {
                    items[i].import_at(constants, a, depth + 1)
                })?
            }
            Self::Record(fields) => {
                if fields.len() > COLLECTION_LIMIT {
                    return Err(Error::Limit("input value"));
                }
                let mut keys = Vec::with_capacity(fields.len());
                let mut values = Vec::with_capacity(fields.len());
                for (name, item) in fields {
                    if name.len() > STRING_BYTES {
                        return Err(Error::Limit("input string"));
                    }
                    let Value::String(key) = arena.push_text(name)? else {
                        return Err(Error::InvalidReference);
                    };
                    keys.push(key);
                    values.push(item.import_at(constants, arena, depth + 1)?);
                }
                arena.record_named(
                    constants,
                    &keys,
                    &values,
                    fields.iter().map(|(name, _)| name.as_str()),
                )?
            }
            Self::Spans { text, plain, runs } => {
                if text.len() > STRING_BYTES {
                    return Err(Error::Limit("input string"));
                }
                let Value::String(text_id) = arena.push_text(text)? else {
                    return Err(Error::InvalidReference);
                };
                let mut built = Vec::with_capacity(runs.len());
                for run in runs {
                    built.push(SpanRun {
                        location: run.location,
                        length: run.length,
                        attributes: run.attributes.import_at(constants, arena, depth + 1)?,
                        attribute_bytes: run.attribute_bytes,
                    });
                }
                arena.store_spans(constants, text_id, &built, *plain)?
            }
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ScopeMessage {
    pub topic: String,
    pub payload: ScopeValue,
}

pub(crate) struct ScopeMembership {
    pub(crate) scope: DocumentScope,
    pub(crate) member: u64,
}

impl Drop for ScopeMembership {
    fn drop(&mut self) {
        if let Ok(mut state) = self.scope.state.lock() {
            state.destinations.retain(|&id| id != self.member);
        }
    }
}

#[derive(Debug)]
struct ScopeState {
    destinations: Vec<u64>,
    next_member: u64,
    messages: Vec<ScopeMessage>,
    entries: VecDeque<String>,
    available: f64,
    last_refill: Option<f64>,
}

impl ScopeState {
    fn new(last_refill: Option<f64>) -> Self {
        Self {
            destinations: Vec::new(),
            next_member: 1,
            messages: Vec::new(),
            entries: VecDeque::new(),
            available: TOKEN_CAPACITY,
            last_refill,
        }
    }

    fn refill(&mut self, now: f64) {
        if !now.is_finite() {
            return;
        }
        match self.last_refill {
            Some(prev) if now > prev => {
                self.available =
                    (self.available + (now - prev) * TOKEN_REFILL_PER_SECOND).min(TOKEN_CAPACITY);
                self.last_refill = Some(now);
            }
            Some(_) => {}
            None => {
                self.last_refill = Some(now);
            }
        }
    }

    fn take_token(&mut self, now: f64) -> bool {
        self.refill(now);
        if self.available < 1.0 {
            return false;
        }
        self.available -= 1.0;
        true
    }

    fn append(&mut self, text: String, now: f64) -> bool {
        if !self.take_token(now) {
            return false;
        }
        if self.entries.len() == MAX_JOURNAL_ENTRIES {
            self.entries.pop_front();
        }
        self.entries.push_back(text);
        true
    }

    fn send(&mut self, topic: String, payload: ScopeValue, now: f64) -> bool {
        if self.messages.len() >= MAX_QUEUED_MESSAGES || !self.take_token(now) {
            return false;
        }
        self.messages.push(ScopeMessage { topic, payload });
        true
    }
}

fn truncate_utf8(text: &str, max_bytes: usize) -> String {
    let mut end = text.len().min(max_bytes);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].to_owned()
}

#[derive(Clone, Debug)]
pub struct DocumentScope {
    id: u64,
    state: Arc<Mutex<ScopeState>>,
}

impl PartialEq for DocumentScope {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Eq for DocumentScope {}

impl Default for DocumentScope {
    fn default() -> Self {
        Self::new()
    }
}

impl DocumentScope {
    pub fn new() -> Self {
        Self {
            id: NEXT_SCOPE_ID.fetch_add(1, Ordering::Relaxed),
            state: Arc::new(Mutex::new(ScopeState::new(None))),
        }
    }

    pub fn with_clock(now: f64) -> Self {
        let initial = now.is_finite().then_some(now);
        Self {
            id: NEXT_SCOPE_ID.fetch_add(1, Ordering::Relaxed),
            state: Arc::new(Mutex::new(ScopeState::new(initial))),
        }
    }

    pub fn bindings() -> &'static [Binding<'static>] {
        &BINDINGS
    }

    pub fn attach(&self, session: &mut Session<'_>) -> bool {
        if let Some(current) = session.attached_scope_membership() {
            return current.scope.id == self.id;
        }
        let Ok(mut state) = self.state.lock() else {
            return false;
        };
        if state.destinations.len() >= MAX_DESTINATIONS {
            return false;
        }
        let member = state.next_member;
        state.next_member = member.wrapping_add(1);
        state.destinations.push(member);
        drop(state);
        session.set_scope_membership(Some(ScopeMembership {
            scope: self.clone(),
            member,
        }));
        true
    }

    pub fn detach(&self, session: &mut Session<'_>) {
        if session
            .attached_scope_membership()
            .is_some_and(|membership| membership.scope.id == self.id)
        {
            session.set_scope_membership(None);
        }
        session.clear_environment_scope(self);
    }

    pub fn attach_page(&self, page: &mut Page<'_>) -> bool {
        page.attach_scope(self)
    }

    pub fn detach_page(&self, page: &mut Page<'_>) {
        page.detach_scope(self);
    }

    pub fn attached_count(&self) -> usize {
        self.state
            .lock()
            .map(|state| state.destinations.len())
            .unwrap_or(0)
    }

    pub fn is_attached(&self, session: &Session<'_>) -> bool {
        session
            .attached_scope_membership()
            .is_some_and(|membership| membership.scope.id == self.id)
    }

    pub fn is_page_attached(&self, page: &Page<'_>) -> bool {
        page.document_scope()
            .is_some_and(|scope| scope.id == self.id)
    }

    pub(crate) fn elapsed(&self) -> f64 {
        self.state
            .lock()
            .ok()
            .and_then(|state| state.last_refill)
            .unwrap_or(0.0)
    }

    pub fn set_clock(&self, now: f64) {
        if let Ok(mut state) = self.state.lock() {
            state.refill(now);
        }
    }

    pub fn available_tokens(&self, now: f64) -> f64 {
        let Ok(state) = self.state.lock() else {
            return 0.0;
        };
        if !now.is_finite() {
            return state.available;
        }
        match state.last_refill {
            Some(prev) if now > prev => {
                (state.available + (now - prev) * TOKEN_REFILL_PER_SECOND).min(TOKEN_CAPACITY)
            }
            _ => state.available,
        }
    }

    pub fn handle_action_at(
        &self,
        name: &str,
        args: &[Value],
        values: Values<'_>,
        now: f64,
    ) -> bool {
        match name {
            "events.send" => {
                if args.len() != 2 {
                    return false;
                }
                let Value::String(topic_id) = args[0] else {
                    return false;
                };
                let Ok(topic) = values.string(topic_id) else {
                    return false;
                };
                if topic.is_empty() || topic.len() > MAX_TOPIC_BYTES {
                    return false;
                }
                if values.external_size(args[1], MAX_PAYLOAD_BYTES).is_none() {
                    return false;
                }
                let Ok(payload) = ScopeValue::from_runtime(values, args[1]) else {
                    return false;
                };
                let Ok(mut state) = self.state.lock() else {
                    return false;
                };
                state.send(topic.to_owned(), payload, now)
            }
            "journal.print" => {
                let Some(&value) = args.first() else {
                    return false;
                };
                if values
                    .external_size(value, MAX_JOURNAL_INPUT_BYTES)
                    .is_none()
                {
                    return false;
                }
                let Ok(text) = values.text(value) else {
                    return false;
                };
                let entry = truncate_utf8(&text, MAX_JOURNAL_ENTRY_BYTES);
                let Ok(mut state) = self.state.lock() else {
                    return false;
                };
                state.append(entry, now)
            }
            _ => false,
        }
    }

    pub fn entries(&self) -> Vec<String> {
        self.state
            .lock()
            .map(|state| state.entries.iter().cloned().collect())
            .unwrap_or_default()
    }

    pub fn clear(&self) {
        if let Ok(mut state) = self.state.lock() {
            state.entries.clear();
        }
    }

    pub fn pending_messages(&self) -> usize {
        self.state
            .lock()
            .map(|state| state.messages.len())
            .unwrap_or(0)
    }

    pub fn take_messages(&self) -> Vec<ScopeMessage> {
        self.state
            .lock()
            .map(|mut state| std::mem::take(&mut state.messages))
            .unwrap_or_default()
    }

    pub fn deliver_to_session(
        &self,
        session: &mut Session<'_>,
        message: &ScopeMessage,
    ) -> Result<bool> {
        if !self.is_attached(session) {
            return Ok(false);
        }
        session.step(&[Event::ScopeMessage(&message.topic, &message.payload)])?;
        Ok(true)
    }

    pub fn deliver_to_page<H: TextHost + AccessHost>(
        &self,
        page: &mut Page<'_>,
        message: &ScopeMessage,
        surface: Surface,
        host: &mut H,
    ) -> Result<bool> {
        if !self.is_page_attached(page) {
            return Ok(false);
        }
        page.step(
            &[Event::ScopeMessage(&message.topic, &message.payload)],
            &[],
            surface,
            host,
        )?;
        Ok(true)
    }

    pub fn flush_sessions(&self, sessions: &mut [&mut Session<'_>]) -> Result<usize> {
        let (messages, order) = {
            let Ok(mut state) = self.state.lock() else {
                return Ok(0);
            };
            (
                std::mem::take(&mut state.messages),
                state.destinations.clone(),
            )
        };
        let count = messages.len();
        let mut first_error = None;
        for message in &messages {
            for &member in &order {
                if let Some(session) = sessions.iter_mut().find(|session| {
                    session.attached_scope_membership().is_some_and(|m| {
                        m.scope.id == self.id && m.member == member
                    })
                }) && let Err(error) = session.step(&[Event::ScopeMessage(&message.topic, &message.payload)])
                {
                    first_error.get_or_insert(error);
                }
            }
        }
        first_error.map_or(Ok(count), Err)
    }

    pub fn flush_pages<H: TextHost + AccessHost>(
        &self,
        pages: &mut [&mut Page<'_>],
        surface: Surface,
        host: &mut H,
    ) -> Result<usize> {
        let (messages, order) = {
            let Ok(mut state) = self.state.lock() else {
                return Ok(0);
            };
            (
                std::mem::take(&mut state.messages),
                state.destinations.clone(),
            )
        };
        let count = messages.len();
        let mut first_error = None;
        for message in &messages {
            for &member in &order {
                if let Some(page) = pages.iter_mut().find(|page| {
                    page.attached_scope_member()
                        .is_some_and(|(id, current)| id == self.id && current == member)
                }) && let Err(error) = page.step(&[Event::ScopeMessage(&message.topic, &message.payload)], &[], surface, host)
                {
                    first_error.get_or_insert(error);
                }
            }
        }
        first_error.map_or(Ok(count), Err)
    }

    pub(crate) fn id(&self) -> u64 {
        self.id
    }
}
