use crate::{Script, Surroundings, choose};
use std::{collections::BTreeMap, mem, time::Duration};

const MOST_WORDS: usize = 256;
const LANGUAGES_LAST: Duration = Duration::from_secs(60);
const FAILURE_PAUSE: Duration = Duration::from_secs(30);

pub trait SystemChecker: Send + Sync {
    fn preferred(&self) -> Vec<String>;
    fn supported(&self) -> Vec<String>;
    fn mistakes(&self, languages: &[String], words: &[String]) -> Option<Vec<bool>>;
    fn suggestions(&self, language: &str, word: &str, limit: usize) -> Vec<String>;
    fn learn(&self, language: &str, word: &str) -> bool;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Languages {
    own: Vec<String>,
    supported: Vec<String>,
}

impl Languages {
    pub fn read(system: &dyn SystemChecker, surroundings: &Surroundings) -> Self {
        let supported = system.supported();
        let own = if supported.is_empty() {
            Vec::new()
        } else {
            surroundings.languages(&system.preferred())
        };
        Self { own, supported }
    }

    pub fn chosen(&self, script: Script) -> Vec<String> {
        let mut names = BTreeMap::new();
        for name in &self.supported {
            names.entry(name.replace('-', "_")).or_insert(name);
        }
        choose(&names, script, &self.own)
            .into_iter()
            .map(|name| (*name).clone())
            .collect()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum News {
    Checked {
        right: Vec<String>,
        wrong: Vec<String>,
    },
    Failed(Vec<String>),
    Changed,
}

#[derive(Debug)]
pub struct Questions {
    words: Vec<(String, Script)>,
    known: Option<Languages>,
}

#[derive(Debug)]
pub struct Answer {
    languages: Languages,
    is_new: bool,
    right: Vec<String>,
    wrong: Vec<String>,
    failed: Vec<String>,
}

impl Questions {
    pub fn ask(self, system: &dyn SystemChecker, surroundings: &Surroundings) -> Answer {
        let is_new = self.known.is_none();
        let languages = self
            .known
            .unwrap_or_else(|| Languages::read(system, surroundings));
        let mut by_script: Vec<(Script, Vec<String>)> = Vec::new();
        for (word, script) in self.words {
            match by_script.iter_mut().find(|group| group.0 == script) {
                Some((_, words)) => words.push(word),
                None => by_script.push((script, vec![word])),
            }
        }
        let (mut right, mut wrong, mut failed) = (Vec::new(), Vec::new(), Vec::new());
        for (script, words) in by_script {
            let chosen = languages.chosen(script);
            if chosen.is_empty() {
                right.extend(words);
                continue;
            }
            match system.mistakes(&chosen, &words) {
                Some(mistakes) if mistakes.len() == words.len() => {
                    for (word, is_mistake) in words.into_iter().zip(mistakes) {
                        if is_mistake { &mut wrong } else { &mut right }.push(word);
                    }
                }
                _ => failed.extend(words),
            }
        }
        Answer {
            languages,
            is_new,
            right,
            wrong,
            failed,
        }
    }
}

#[derive(Debug, Default)]
pub struct Queue {
    waiting: Vec<(String, Script)>,
    right: Vec<String>,
    wrong: Vec<String>,
    is_working: bool,
    languages: Option<Languages>,
    read_at: Option<Duration>,
    failed_at: Option<Duration>,
}

impl Queue {
    pub const PAUSE: Duration = Duration::from_millis(40);

    pub fn check(&mut self, word: String, script: Script) {
        self.waiting.push((word, script));
    }

    pub fn languages(&self) -> Option<&Languages> {
        self.languages.as_ref()
    }

    pub fn has_failed(&self) -> bool {
        self.failed_at.is_some()
    }

    pub fn is_waiting(&self) -> bool {
        self.is_working || !self.waiting.is_empty() || self.has_answers()
    }

    pub fn questions(&mut self, now: Duration) -> Result<Option<Questions>, News> {
        if self.is_working || self.waiting.is_empty() {
            return Ok(None);
        }
        let count = self.waiting.len().min(MOST_WORDS);
        let words: Vec<_> = self.waiting.drain(..count).collect();
        let is_recent =
            |at: Option<Duration>, pause| at.is_some_and(|at| now.saturating_sub(at) < pause);
        if is_recent(self.failed_at, FAILURE_PAUSE) {
            return Err(News::Failed(
                words.into_iter().map(|(word, _)| word).collect(),
            ));
        }
        self.is_working = true;
        let known = self
            .languages
            .clone()
            .filter(|_| is_recent(self.read_at, LANGUAGES_LAST));
        Ok(Some(Questions { words, known }))
    }

    pub fn answered(&mut self, answer: Answer, now: Duration) -> Vec<News> {
        self.is_working = false;
        let mut news = Vec::new();
        if answer.is_new {
            let before = self.languages.replace(answer.languages);
            self.read_at = Some(now);
            if before.is_some() && before != self.languages {
                self.right.clear();
                self.wrong.clear();
                news.push(News::Changed);
            }
        }
        self.right.extend(answer.right);
        self.wrong.extend(answer.wrong);
        if !answer.failed.is_empty() {
            self.failed_at = Some(now);
            self.read_at = None;
            news.push(News::Failed(answer.failed));
        }
        news
    }

    pub fn checked(&mut self) -> Option<News> {
        if self.is_working || !self.waiting.is_empty() || !self.has_answers() {
            return None;
        }
        Some(News::Checked {
            right: mem::take(&mut self.right),
            wrong: mem::take(&mut self.wrong),
        })
    }

    fn has_answers(&self) -> bool {
        !self.right.is_empty() || !self.wrong.is_empty()
    }
}
