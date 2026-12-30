use loom_spelling::{News, Queue, Script, Surroundings, SystemChecker};
use std::{sync::Mutex, time::Duration};

#[derive(Default)]
struct Fake {
    preferred: Vec<&'static str>,
    supported: Vec<&'static str>,
    right: Vec<&'static str>,
    fails: bool,
    is_short: bool,
    asked: Mutex<Vec<(Vec<String>, Vec<String>)>>,
}

fn owned(words: &[&str]) -> Vec<String> {
    words.iter().map(|&word| word.to_owned()).collect()
}

impl SystemChecker for Fake {
    fn preferred(&self) -> Vec<String> {
        owned(&self.preferred)
    }

    fn supported(&self) -> Vec<String> {
        owned(&self.supported)
    }

    fn mistakes(&self, languages: &[String], words: &[String]) -> Option<Vec<bool>> {
        self.asked
            .lock()
            .unwrap()
            .push((languages.to_vec(), words.to_vec()));
        let count = words.len() - usize::from(self.is_short);
        let wrong = words[..count]
            .iter()
            .map(|word| !self.right.contains(&word.as_str()));
        (!self.fails).then(|| wrong.collect())
    }

    fn suggestions(&self, _: &str, _: &str, _: usize) -> Vec<String> {
        Vec::new()
    }

    fn learn(&self, _: &str, _: &str) -> bool {
        false
    }
}

fn english() -> Fake {
    Fake {
        preferred: vec!["en-US"],
        supported: vec!["en-US", "ru-RU"],
        right: vec!["hello", "привет"],
        ..Fake::default()
    }
}

fn seconds(seconds: u64) -> Duration {
    Duration::from_secs(seconds)
}

fn turn(queue: &mut Queue, system: &Fake, now: Duration) -> Vec<News> {
    let surroundings = Surroundings::new([("", ""); 0], "");
    let mut news = match queue.questions(now) {
        Err(news) => vec![news],
        Ok(None) => Vec::new(),
        Ok(Some(questions)) => queue.answered(questions.ask(system, &surroundings), now),
    };
    news.extend(queue.checked());
    news
}

fn checked(right: &[&str], wrong: &[&str]) -> News {
    News::Checked {
        right: owned(right),
        wrong: owned(wrong),
    }
}

#[test]
fn words_are_asked_in_the_languages_of_their_script() {
    let (mut queue, system) = (Queue::default(), english());
    for (word, script) in [
        ("hello", Script::Latin),
        ("превет", Script::Cyrillic),
        ("wrold", Script::Latin),
        ("γεια", Script::Greek),
    ] {
        queue.check(word.into(), script);
    }
    assert_eq!(
        turn(&mut queue, &system, seconds(0)),
        [checked(&["hello", "γεια"], &["wrold", "превет"])]
    );
    assert_eq!(
        *system.asked.lock().unwrap(),
        [
            (owned(&["en-US"]), owned(&["hello", "wrold"])),
            (owned(&["ru-RU"]), owned(&["превет"])),
        ]
    );
    assert!(!queue.is_waiting());
}

#[test]
fn a_long_text_is_asked_in_parts_and_told_once() {
    let (mut queue, system) = (Queue::default(), english());
    for number in 0..600 {
        queue.check(format!("w{number}"), Script::Latin);
    }
    assert!(turn(&mut queue, &system, seconds(0)).is_empty());
    assert!(turn(&mut queue, &system, seconds(0)).is_empty());
    let news = turn(&mut queue, &system, seconds(0));
    let [News::Checked { right, wrong }] = &news[..] else {
        panic!("{news:?}")
    };
    assert_eq!((right.len(), wrong.len()), (0, 600));
    let asked = system.asked.lock().unwrap();
    assert_eq!(
        asked
            .iter()
            .map(|(_, words)| words.len())
            .collect::<Vec<_>>(),
        [256, 256, 88]
    );
}

#[test]
fn a_checker_that_hangs_gets_no_second_question() {
    let (mut queue, system) = (Queue::default(), english());
    queue.check("hello".into(), Script::Latin);
    let questions = queue.questions(seconds(0)).unwrap().unwrap();
    queue.check("wrold".into(), Script::Latin);
    assert!(queue.questions(seconds(100)).unwrap().is_none());
    assert!(queue.checked().is_none() && queue.is_waiting());
    let answer = questions.ask(&system, &Surroundings::new([("", ""); 0], ""));
    assert!(queue.answered(answer, seconds(101)).is_empty());
    assert_eq!(
        turn(&mut queue, &system, seconds(101)),
        [checked(&["hello"], &["wrold"])]
    );
}

#[test]
fn a_failure_marks_nothing_and_waits_before_the_next_question() {
    for broken in [
        Fake {
            fails: true,
            ..english()
        },
        Fake {
            is_short: true,
            ..english()
        },
    ] {
        let (mut queue, failed) = (Queue::default(), [News::Failed(owned(&["wrold"]))]);
        let mut ask = |system: &Fake, now| {
            queue.check("wrold".into(), Script::Latin);
            (turn(&mut queue, system, now), queue.has_failed())
        };
        assert_eq!(ask(&broken, seconds(0)), (failed.to_vec(), true));
        assert_eq!(ask(&broken, seconds(29)), (failed.to_vec(), true));
        assert_eq!(broken.asked.lock().unwrap().len(), 1);
        let healed = english();
        assert_eq!(
            ask(&healed, seconds(30)),
            (vec![checked(&[], &["wrold"])], true)
        );
        assert_eq!(healed.asked.lock().unwrap().len(), 1);
    }
}

#[test]
fn a_language_that_comes_or_goes_forgets_every_answer() {
    let (mut queue, mut system) = (Queue::default(), english());
    let mut ask = |system: &Fake, now| {
        queue.check("wrold".into(), Script::Latin);
        turn(&mut queue, system, now)
    };
    let wrong = checked(&[], &["wrold"]);
    assert_eq!(ask(&system, seconds(0)), [wrong.clone()]);
    system.supported = vec!["ru-RU"];
    assert_eq!(ask(&system, seconds(59)), [wrong.clone()]);
    assert_eq!(
        ask(&system, seconds(60)),
        [News::Changed, checked(&["wrold"], &[])]
    );
    system.supported = vec!["en-US", "ru-RU"];
    assert_eq!(ask(&system, seconds(120)), [News::Changed, wrong.clone()]);
    assert_eq!(ask(&system, seconds(180)), [wrong]);
}

#[test]
fn languages_are_read_again_after_a_failure() {
    let mut queue = Queue::default();
    let broken = Fake {
        fails: true,
        ..english()
    };
    queue.check("wrold".into(), Script::Latin);
    turn(&mut queue, &broken, seconds(0));
    assert_eq!(queue.languages().unwrap().chosen(Script::Latin), ["en-US"]);
    let other = Fake {
        supported: vec!["en-GB"],
        ..english()
    };
    queue.check("wrold".into(), Script::Latin);
    assert_eq!(
        turn(&mut queue, &other, seconds(30)),
        [News::Changed, checked(&[], &["wrold"])]
    );
    assert_eq!(queue.languages().unwrap().chosen(Script::Latin), ["en-GB"]);
}

#[test]
fn a_system_without_languages_marks_nothing() {
    let (mut queue, system) = (Queue::default(), Fake::default());
    queue.check("wrold".into(), Script::Latin);
    assert_eq!(
        turn(&mut queue, &system, seconds(0)),
        [checked(&["wrold"], &[])]
    );
    assert!(system.asked.lock().unwrap().is_empty());
}
