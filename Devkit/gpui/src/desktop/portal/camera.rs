use super::{events::Event, location::request_handle};

pub const INTERFACE: &str = "org.freedesktop.portal.Camera";
pub const CODE_GRANTED: u32 = 0;
pub const CODE_DENIED: u32 = 1;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Status {
    #[default]
    Undetermined,
    Denied,
    Granted,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Granted(u32),
    Denied(u32),
    Undetermined(u32),
}

impl Outcome {
    pub fn into_event(self) -> Event {
        match self {
            Self::Granted(id) => Event { code: CODE_GRANTED, ..Event::answer(id) },
            Self::Denied(id) => Event { code: CODE_DENIED, ..Event::answer(id) },
            Self::Undetermined(id) => Event::failure(id),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    AccessCamera { call: u64, token: String },
    CloseRequest(String),
    Finish(Outcome),
}

struct Active {
    call: u64,
    handle: String,
    waiters: Vec<u32>,
}

#[derive(Default)]
pub struct Manager {
    status: Status,
    next_call: u64,
    active: Option<Active>,
}

impl Manager {
    #[cfg(test)]
    pub fn status(&self) -> Status {
        self.status
    }

    #[cfg(test)]
    pub fn is_idle(&self) -> bool {
        self.active.is_none()
    }

    pub fn start(&mut self, id: u32, unique_name: &str) -> Vec<Action> {
        if self.status == Status::Granted {
            return vec![Action::Finish(Outcome::Granted(id))];
        }
        if let Some(active) = &mut self.active {
            active.waiters.push(id);
            return Vec::new();
        }
        self.next_call += 1;
        let call = self.next_call;
        let token = format!("loom_cam_{call}");
        let handle = request_handle(unique_name, &token);
        self.active = Some(Active { call, handle, waiters: vec![id] });
        vec![Action::AccessCamera { call, token }]
    }

    pub fn replied(&mut self, call: u64, actual: Option<String>) -> Vec<Action> {
        let Some(active) = &mut self.active else {
            return Vec::new();
        };
        if active.call != call {
            return Vec::new();
        }
        if let Some(handle) = actual {
            active.handle = handle;
            return Vec::new();
        }
        self.finish(Status::Undetermined)
    }

    pub fn timeout(&mut self, call: u64) -> Vec<Action> {
        let Some(handle) = self.active.as_ref().filter(|active| active.call == call).map(|active| active.handle.clone()) else {
            return Vec::new();
        };
        let mut actions = vec![Action::CloseRequest(handle)];
        actions.extend(self.finish(Status::Undetermined));
        actions
    }

    pub fn on_response(&mut self, handle: &str, code: u32) -> Option<Vec<Action>> {
        if self.active.as_ref()?.handle != handle {
            return None;
        }
        let status = match code {
            0 => Status::Granted,
            1 => Status::Denied,
            _ => Status::Undetermined,
        };
        Some(self.finish(status))
    }

    pub fn service_lost(&mut self) -> Vec<Action> {
        if self.active.is_none() {
            return Vec::new();
        }
        self.finish(Status::Undetermined)
    }

    fn finish(&mut self, status: Status) -> Vec<Action> {
        self.status = status;
        let Some(active) = self.active.take() else {
            return Vec::new();
        };
        active
            .waiters
            .into_iter()
            .map(|id| {
                Action::Finish(match status {
                    Status::Granted => Outcome::Granted(id),
                    Status::Denied => Outcome::Denied(id),
                    Status::Undetermined => Outcome::Undetermined(id),
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    const SENDER: &str = ":1.42";

    fn start_call(manager: &mut Manager, id: u32) -> (u64, String, String) {
        match manager.start(id, SENDER).as_slice() {
            [Action::AccessCamera { call, token }] => (*call, token.clone(), request_handle(SENDER, token)),
            other => panic!("unexpected actions: {other:?}"),
        }
    }

    #[test]
    fn the_camera_is_granted_only_by_the_portal_answer() {
        let mut manager = Manager::default();
        assert_eq!(manager.status(), Status::Undetermined);
        let (call, _, handle) = start_call(&mut manager, 1);
        assert_eq!(manager.replied(call, Some(handle.clone())), Vec::new());
        assert_eq!(manager.status(), Status::Undetermined);
        assert!(!manager.is_idle());
        assert_eq!(manager.on_response(&handle, 0), Some(vec![Action::Finish(Outcome::Granted(1))]));
        assert_eq!(manager.on_response(&handle, 0), None);
        assert_eq!(manager.status(), Status::Granted);
        assert!(manager.is_idle());
        assert_eq!(manager.start(2, SENDER), vec![Action::Finish(Outcome::Granted(2))]);
        assert!(manager.is_idle());
    }

    #[test]
    fn a_refusal_can_be_asked_again() {
        let mut manager = Manager::default();
        let (call1, token1, handle1) = start_call(&mut manager, 1);
        assert_eq!(manager.replied(call1, Some(handle1.clone())), Vec::new());
        assert_eq!(manager.on_response(&handle1, 1), Some(vec![Action::Finish(Outcome::Denied(1))]));
        assert_eq!(manager.status(), Status::Denied);
        assert!(manager.is_idle());

        let (call2, token2, handle2) = start_call(&mut manager, 2);
        assert_eq!(HashSet::from([token1, token2]).len(), 2);
        assert_eq!(manager.replied(call2, Some(handle2.clone())), Vec::new());
        assert_eq!(manager.on_response(&handle2, 0), Some(vec![Action::Finish(Outcome::Granted(2))]));
        assert_eq!(manager.status(), Status::Granted);
        assert!(manager.is_idle());
    }

    #[test]
    fn failures_refuse_without_remembering_a_denial() {
        let mut manager = Manager::default();
        let (call1, _, _) = start_call(&mut manager, 1);
        assert_eq!(manager.replied(call1, None), vec![Action::Finish(Outcome::Undetermined(1))]);
        assert_eq!(manager.status(), Status::Undetermined);
        assert!(manager.is_idle());

        let (call2, _, handle2) = start_call(&mut manager, 2);
        assert_eq!(manager.replied(call2, Some(handle2.clone())), Vec::new());
        assert_eq!(manager.on_response(&handle2, 2), Some(vec![Action::Finish(Outcome::Undetermined(2))]));
        assert_eq!(manager.status(), Status::Undetermined);
        assert!(manager.is_idle());

        let (call3, _, handle3) = start_call(&mut manager, 3);
        assert_eq!(manager.service_lost(), vec![Action::Finish(Outcome::Undetermined(3))]);
        assert_eq!(manager.status(), Status::Undetermined);
        assert!(manager.is_idle());
        assert_eq!(manager.replied(call3, Some(handle3)), Vec::new());
        assert_eq!(manager.status(), Status::Undetermined);
        assert!(manager.is_idle());
    }

    #[test]
    fn simultaneous_requests_share_one_dialog() {
        let mut manager = Manager::default();
        let (call, _, handle) = start_call(&mut manager, 1);
        assert_eq!(manager.start(2, SENDER), Vec::new());
        assert_eq!(manager.replied(call, Some(handle.clone())), Vec::new());
        assert_eq!(manager.start(3, SENDER), Vec::new());
        assert_eq!(
            manager.on_response(&handle, 0),
            Some(vec![
                Action::Finish(Outcome::Granted(1)),
                Action::Finish(Outcome::Granted(2)),
                Action::Finish(Outcome::Granted(3)),
            ])
        );
        assert_eq!(manager.status(), Status::Granted);
        assert!(manager.is_idle());
    }

    #[test]
    fn the_answer_may_come_before_the_reply_or_on_another_handle() {
        let mut manager = Manager::default();
        let (call1, _, expected1) = start_call(&mut manager, 1);
        assert_eq!(manager.on_response(&expected1, 1), Some(vec![Action::Finish(Outcome::Denied(1))]));
        assert_eq!(manager.replied(call1, Some(expected1)), Vec::new());
        assert_eq!(manager.status(), Status::Denied);
        assert!(manager.is_idle());

        let (call2, _, expected2) = start_call(&mut manager, 2);
        assert_eq!(manager.replied(call2, Some("/other/handle".into())), Vec::new());
        assert_eq!(manager.on_response(&expected2, 0), None);
        assert_eq!(manager.status(), Status::Denied);
        assert_eq!(manager.on_response("/other/handle", 0), Some(vec![Action::Finish(Outcome::Granted(2))]));
        assert_eq!(manager.status(), Status::Granted);
        assert!(manager.is_idle());
    }

    #[test]
    fn an_answer_may_ask_again() {
        let mut manager = Manager::default();
        let (_, token1, expected1) = start_call(&mut manager, 1);
        assert_eq!(manager.on_response(&expected1, 1), Some(vec![Action::Finish(Outcome::Denied(1))]));
        assert!(manager.is_idle());
        let (_, token2, expected2) = start_call(&mut manager, 2);
        assert_ne!(token1, token2);
        assert_eq!(manager.on_response(&expected2, 0), Some(vec![Action::Finish(Outcome::Granted(2))]));
        assert_eq!(manager.status(), Status::Granted);
        assert!(manager.is_idle());
    }

    #[test]
    fn timeout_closes_expected_handle_and_keeps_status_undetermined() {
        let mut manager = Manager::default();
        let (call, _, expected) = start_call(&mut manager, 1);
        assert_eq!(manager.start(2, SENDER), Vec::new());
        assert_eq!(
            manager.timeout(call),
            vec![
                Action::CloseRequest(expected),
                Action::Finish(Outcome::Undetermined(1)),
                Action::Finish(Outcome::Undetermined(2)),
            ]
        );
        assert_eq!(manager.status(), Status::Undetermined);
        assert!(manager.is_idle());
    }
}
