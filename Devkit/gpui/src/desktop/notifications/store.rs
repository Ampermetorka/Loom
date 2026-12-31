use super::call::Action;
use loom_strings::canonical;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Key {
    account: Option<i64>,
    identifier: Arc<str>,
}

impl Key {
    pub(super) fn new(account: Option<i64>, identifier: &str) -> Self {
        Self { account, identifier: canonical(identifier).into() }
    }

    pub(super) fn identifier(&self) -> &str {
        &self.identifier
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Command {
    Notify { ticket: u64, replaces: u32 },
    Close(u32),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Response {
    Opened,
    Dismissed,
    Replied(String),
}

impl Response {
    pub(super) fn action(&self) -> Action {
        match self {
            Self::Opened => Action::Open,
            Self::Dismissed => Action::Dismiss,
            Self::Replied(_) => Action::Reply,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum StoreEvent {
    Delivered(u64),
    Response(u64, Response),
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Update {
    pub(super) commands: Vec<Command>,
    pub(super) events: Vec<StoreEvent>,
    pub(super) superseded: Vec<u64>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Cancelled {
    pub(super) tickets: Vec<u64>,
    pub(super) banners: BTreeMap<u64, u32>,
}

#[derive(Clone, Copy)]
pub(super) struct Record {
    pub(super) ticket: u64,
    pub(super) id: u32,
    pub(super) replacement_closed: bool,
    pub(super) actions: [bool; 3],
}

impl Record {
    pub(super) fn live_replacement(&self) -> u32 {
        if self.replacement_closed { 0 } else { self.id }
    }

    pub(super) fn offers(&self, action: Action) -> bool {
        self.actions[action as usize]
    }
}

#[derive(Clone)]
pub(super) struct EarlyResponse {
    pub(super) id: u32,
    pub(super) through: u64,
    pub(super) response: Response,
}

#[derive(Clone, Default)]
pub(super) struct Store {
    pub(super) pending: BTreeMap<Key, Record>,
    pub(super) delivered: BTreeMap<Key, Record>,
    pub(super) delivered_by_id: BTreeMap<u32, Key>,
    pub(super) tickets: BTreeMap<u64, Key>,
    pub(super) earlier: BTreeMap<Key, Vec<Record>>,
    pub(super) edits: BTreeMap<u64, Record>,
    pub(super) deferred: BTreeMap<u64, u32>,
    pub(super) closed_early: BTreeMap<u32, u64>,
    pub(super) responses: Vec<EarlyResponse>,
    pub(super) last_ticket: u64,
}

fn ordered(records: &BTreeMap<Key, Record>) -> Vec<u64> {
    let mut tickets: Vec<_> = records.values().map(|r| r.ticket).collect();
    tickets.sort_unstable();
    tickets
}

impl Store {
    pub(super) fn pending(&self) -> Vec<u64> {
        ordered(&self.pending)
    }

    pub(super) fn delivered(&self) -> Vec<u64> {
        ordered(&self.delivered)
    }

    pub(super) fn key(&self, id: u32) -> Option<&Key> {
        self.delivered_by_id.get(&id)
    }

    pub(super) fn insert_delivered(&mut self, key: &Key, record: Record) {
        if let Some(current) = self.delivered.get_mut(key) {
            let old = std::mem::replace(current, record);
            if old.id == record.id {
                return;
            }
            self.delivered_by_id.remove(&old.id);
        } else {
            self.delivered.insert(key.clone(), record);
        }
        self.delivered_by_id.insert(record.id, key.clone());
    }

    pub(super) fn drop_delivered(&mut self, key: &Key) {
        if let Some(old) = self.delivered.remove(key) {
            self.delivered_by_id.remove(&old.id);
        }
    }

    pub(super) fn held(&self) -> Vec<(u64, bool)> {
        let single = self.pending.values().chain(self.delivered.values()).chain(self.edits.values());
        let mut held: Vec<_> = single.map(|r| (r.ticket, true)).collect();
        for records in self.earlier.values() {
            held.extend(records.iter().enumerate().map(|(i, r)| {
                let closed = i == 0 && r.id != 0 && self.closed_early.get(&r.id).is_some_and(|&through| through >= r.ticket);
                (r.ticket, !closed)
            }));
        }
        held.sort_unstable();
        held
    }

    pub(super) fn post(&mut self, key: Key, offered: &[Action]) -> Option<Update> {
        let ticket = self.last_ticket.checked_add(1)?;
        let mut actions = [false; 3];
        for action in offered {
            actions[*action as usize] = true;
        }
        let delivered = self.delivered.get(&key).map(|r| r.id);
        let replaces = delivered.or_else(|| self.pending.get(&key).map(Record::live_replacement)).unwrap_or_default();
        let record = Record { ticket, id: replaces, replacement_closed: false, actions };
        if let Some(previous) = self.pending.insert(key.clone(), record) {
            if previous.id == 0 {
                self.earlier.entry(key.clone()).or_default().push(previous);
            } else if Some(previous.live_replacement()) == delivered {
                self.edits.insert(previous.ticket, previous);
            }
        }
        self.last_ticket = ticket;
        self.tickets.insert(ticket, key);
        self.discard_obsolete_signals();
        Some(Update { commands: vec![Command::Notify { ticket, replaces }], ..Update::default() })
    }

    pub(super) fn cancel_pending(&mut self, identifiers: &[&str]) -> Cancelled {
        let ids: BTreeSet<_> = identifiers.iter().map(|id| canonical(id)).collect();
        let tickets: Vec<_> = self.tickets.iter().filter_map(|(&t, k)| ids.contains(k.identifier()).then_some(t)).collect();
        for t in &tickets {
            self.edits.remove(t);
        }
        let mut banners = BTreeMap::new();
        self.pending.retain(|key, pending| {
            if !ids.contains(key.identifier()) {
                return true;
            }
            if let Some(id) = self.earlier.remove(key).and_then(|v| v.first().map(|r| r.id)).filter(|&id| id != 0) {
                self.responses.retain(|r| r.id != id);
                if self.closed_early.remove(&id).is_none() {
                    banners.insert(pending.ticket, id);
                }
            } else if pending.live_replacement() != 0 && !self.delivered.contains_key(key) {
                self.deferred.insert(pending.ticket, pending.id);
            }
            false
        });
        self.discard_obsolete_signals();
        Cancelled { tickets, banners }
    }

    #[cfg(test)]
    pub(super) fn remove_pending(&mut self, identifiers: &[&str]) -> Vec<u64> {
        let cancelled = self.cancel_pending(identifiers);
        self.deferred.extend(cancelled.banners);
        cancelled.tickets
    }

    pub(super) fn remove_delivered(&mut self, identifiers: &[&str]) -> Update {
        let ids: BTreeSet<_> = identifiers.iter().map(|id| canonical(id)).collect();
        let mut removed = Vec::new();
        self.delivered.retain(|k, r| {
            if !ids.contains(k.identifier()) {
                return true;
            }
            self.delivered_by_id.remove(&r.id);
            if self.pending.get(k).is_none_or(|p| p.id != r.id) {
                removed.push((r.ticket, r.id));
            }
            false
        });
        removed.sort_unstable();
        Update { commands: removed.into_iter().map(|(_, id)| Command::Close(id)).collect(), ..Update::default() }
    }

    pub(super) fn remove_all_delivered(&mut self) -> Update {
        let mut removed = Vec::new();
        self.delivered.retain(|k, r| {
            self.delivered_by_id.remove(&r.id);
            if self.pending.get(k).is_none_or(|p| p.id != r.id) {
                removed.push((r.ticket, r.id));
            }
            false
        });
        removed.sort_unstable();
        Update { commands: removed.into_iter().map(|(_, id)| Command::Close(id)).collect(), ..Update::default() }
    }

    pub(super) fn server_lost(&mut self) -> Vec<u64> {
        let unsent = self.pending();
        *self = Self { last_ticket: self.last_ticket, ..Self::default() };
        unsent
    }
}
