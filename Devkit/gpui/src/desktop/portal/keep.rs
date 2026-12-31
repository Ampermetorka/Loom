use std::collections::BTreeMap;

#[derive(Debug, PartialEq)]
pub struct Ask {
    pub token: String,
    pub reason: String,
}

#[derive(Debug, PartialEq)]
pub enum Next {
    Nothing,
    Close(String),
    Retry(String),
}

enum State {
    Asking { token: String, retries: bool },
    Waiting(String),
    Held(String),
    Idle,
}

struct Keep {
    reason: String,
    state: State,
}

#[derive(Default)]
pub struct Keeps {
    asked: u64,
    keeps: BTreeMap<String, Keep>,
}

impl Keeps {
    pub const fn new() -> Self {
        Self { asked: 0, keeps: BTreeMap::new() }
    }

    pub fn request(&mut self, token: &str, reason: &str) -> Ask {
        let state = State::Asking { token: token.to_owned(), retries: false };
        self.keeps.insert(token.to_owned(), Keep { reason: reason.to_owned(), state });
        Ask { token: token.to_owned(), reason: reason.to_owned() }
    }

    pub fn replied(&mut self, asked: &str, handle: Option<String>) -> Next {
        let current = self.keeps.values_mut().find_map(|keep| match keep.state {
            State::Asking { ref token, retries } if token == asked => Some((keep, retries)),
            _ => None,
        });
        let Some((keep, retries)) = current else { return handle.map_or(Next::Nothing, Next::Close) };
        let (state, next) = match handle {
            Some(handle) => (State::Held(handle), Next::Nothing),
            None if retries => (State::Waiting(asked.to_owned()), Next::Retry(asked.to_owned())),
            None => (State::Idle, Next::Nothing),
        };
        keep.state = state;
        next
    }

    pub fn retry(&mut self, waiting: &str) -> Option<Ask> {
        let (name, keep) = self.keeps.iter_mut().find(|(_, keep)| matches!(&keep.state, State::Waiting(token) if token == waiting))?;
        Some(ask_again(&mut self.asked, name, keep, false))
    }

    pub fn lost(&mut self) -> Vec<Ask> {
        let held = self.keeps.iter_mut().filter(|(_, keep)| matches!(keep.state, State::Held(_)));
        held.map(|(name, keep)| ask_again(&mut self.asked, name, keep, true)).collect()
    }

    pub fn disconnected(&mut self) {
        self.keeps.values_mut().for_each(|keep| keep.state = State::Idle);
    }

    pub fn release(&mut self, name: &str) -> Option<Option<String>> {
        self.keeps.remove(name).map(|keep| match keep.state {
            State::Held(handle) => Some(handle),
            _ => None,
        })
    }
}

fn ask_again(asked: &mut u64, name: &str, keep: &mut Keep, retries: bool) -> Ask {
    *asked += 1;
    let token = format!("{name}_{asked}");
    keep.state = State::Asking { token: token.clone(), retries };
    Ask { token, reason: keep.reason.clone() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn held(keeps: &mut Keeps, name: &str, handle: &str) {
        let ask = keeps.request(name, "Video Playing");
        assert_eq!(keeps.replied(&ask.token, Some(handle.into())), Next::Nothing);
    }

    fn released(keeps: &mut Keeps, name: &str) -> Option<String> {
        keeps.release(name).flatten()
    }

    #[test]
    fn cancelling_closes_the_inhibition_once() {
        let mut keeps = Keeps::new();
        assert_eq!(keeps.request("a", "Video Playing"), Ask { token: "a".into(), reason: "Video Playing".into() });
        assert_eq!(keeps.replied("a", Some("/video".into())), Next::Nothing);
        assert_eq!(keeps.release("a"), Some(Some("/video".into())));
        assert_eq!(keeps.release("a"), None);
        assert!(keeps.lost().is_empty());
    }

    #[test]
    fn releasing_the_request_closes_the_inhibition() {
        let mut keeps = Keeps::new();
        held(&mut keeps, "call", "/call");
        assert_eq!(released(&mut keeps, "call"), Some("/call".into()));
    }

    #[test]
    fn a_handle_that_arrives_after_cancelling_is_closed() {
        let mut keeps = Keeps::new();
        keeps.request("a", "Video Playing");
        assert_eq!(keeps.release("a"), Some(None));
        assert_eq!(keeps.replied("a", Some("/late".into())), Next::Close("/late".into()));
        assert_eq!(keeps.replied("a", None), Next::Nothing);
    }

    #[test]
    fn requests_are_independent() {
        let mut keeps = Keeps::new();
        let (video, call) = (keeps.request("v", "Video Playing"), keeps.request("c", "Group Call"));
        assert_ne!(video.token, call.token);
        keeps.replied(&call.token, Some("/call".into()));
        keeps.replied(&video.token, Some("/video".into()));
        assert_eq!(released(&mut keeps, "v"), Some("/video".into()));
        assert_eq!(released(&mut keeps, "c"), Some("/call".into()));
    }

    #[test]
    fn a_held_request_asks_again_when_the_portal_is_lost() {
        let mut keeps = Keeps::new();
        held(&mut keeps, "a", "/first");
        let again = keeps.lost();
        assert_eq!(again.len(), 1);
        assert_eq!(again[0].reason, "Video Playing");
        assert_ne!(again[0].token, "a");
        keeps.replied(&again[0].token, Some("/second".into()));
        assert_eq!(released(&mut keeps, "a"), Some("/second".into()));
        assert!(keeps.lost().is_empty());
    }

    #[test]
    fn a_missing_portal_is_not_asked_in_a_loop() {
        let mut keeps = Keeps::new();
        keeps.request("a", "Video Playing");
        assert!(keeps.lost().is_empty());
        assert_eq!(keeps.replied("a", None), Next::Nothing);
        assert!(keeps.lost().is_empty());
        assert_eq!(keeps.retry("a"), None);
        assert_eq!(keeps.release("a"), Some(None));
    }

    #[test]
    fn a_playback_request_survives_a_slow_restart() {
        let mut keeps = Keeps::new();
        held(&mut keeps, "a", "/first");
        let again = keeps.lost().remove(0);
        assert!(keeps.lost().is_empty());
        assert_eq!(keeps.replied(&again.token, None), Next::Retry(again.token.clone()));
        assert!(keeps.lost().is_empty());
        let third = keeps.retry(&again.token).unwrap();
        assert_eq!(third.reason, "Video Playing");
        assert!(third.token != again.token && third.token != "a");
        keeps.replied(&third.token, Some("/second".into()));
        assert_eq!(released(&mut keeps, "a"), Some("/second".into()));
        assert_eq!(keeps.release("a"), None);
        assert!(keeps.lost().is_empty());
    }

    #[test]
    fn only_the_current_recovery_can_ask_again() {
        let mut keeps = Keeps::new();
        held(&mut keeps, "a", "/first");
        let immediate = keeps.lost().remove(0);
        assert_eq!(keeps.replied(&immediate.token, Some("/immediate".into())), Next::Nothing);
        let old = keeps.lost().remove(0).token;
        assert_eq!(keeps.replied(&old, None), Next::Retry(old.clone()));
        let retried = keeps.retry(&old).unwrap();
        keeps.replied(&retried.token, Some("/second".into()));
        let new = keeps.lost().remove(0).token;
        assert_eq!(keeps.replied(&new, None), Next::Retry(new.clone()));
        assert_eq!(keeps.retry(&old), None);
        let last = keeps.retry(&new).unwrap();
        assert_eq!(keeps.release("a"), Some(None));
        assert_eq!(keeps.replied(&last.token, Some("/late".into())), Next::Close("/late".into()));
    }

    #[test]
    fn an_unavailable_portal_is_retried_only_once_after_a_hold() {
        let mut keeps = Keeps::new();
        held(&mut keeps, "c", "/first");
        let again = keeps.lost().remove(0).token;
        assert_eq!(keeps.replied(&again, None), Next::Retry(again.clone()));
        let retried = keeps.retry(&again).unwrap().token;
        assert_eq!(keeps.replied(&retried, None), Next::Nothing);
        keeps.request("v", "Video Playing");
        assert!(keeps.lost().is_empty());
        assert_eq!(keeps.replied("v", None), Next::Nothing);
        assert_eq!((released(&mut keeps, "c"), released(&mut keeps, "v")), (None, None));
    }

    #[test]
    fn cancelling_one_pending_retry_leaves_the_other_alone() {
        let mut keeps = Keeps::new();
        held(&mut keeps, "c", "/call");
        held(&mut keeps, "v", "/video");
        let again = keeps.lost();
        let waits: Vec<_> = again.iter().map(|ask| (keeps.replied(&ask.token, None), ask.token.clone())).collect();
        assert!(waits.iter().all(|(next, token)| *next == Next::Retry(token.clone())));
        assert_eq!(keeps.release("c"), Some(None));
        let retried: Vec<_> = waits.iter().filter_map(|(_, token)| keeps.retry(token)).collect();
        assert_eq!(retried.len(), 1);
        keeps.replied(&retried[0].token, Some("/resumed".into()));
        assert_eq!(released(&mut keeps, "v"), Some("/resumed".into()));
    }

    #[test]
    fn a_retry_after_cancelling_asks_nothing() {
        let mut keeps = Keeps::new();
        held(&mut keeps, "a", "/first");
        let again = keeps.lost().remove(0).token;
        keeps.replied(&again, None);
        keeps.release("a");
        assert_eq!(keeps.retry(&again), None);
    }

    #[test]
    fn a_lost_connection_leaves_nothing_to_close_or_retry() {
        let mut keeps = Keeps::new();
        held(&mut keeps, "a", "/first");
        keeps.request("b", "Group Call");
        keeps.disconnected();
        assert!(keeps.lost().is_empty());
        assert_eq!(keeps.replied("b", Some("/late".into())), Next::Close("/late".into()));
        assert_eq!((keeps.release("a"), keeps.release("b")), (Some(None), Some(None)));
    }
}
