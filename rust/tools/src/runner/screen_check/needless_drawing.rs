use super::{Finding, Lens, Moment};
use loom_runtime::identity::InstanceId;
use std::{
    collections::{HashMap, HashSet},
    rc::Rc,
};

const LIMIT: usize = 15;

#[derive(Default)]
pub(super) struct NeedlessDrawing {
    stamps: HashMap<InstanceId, u32>,
    playing: HashSet<InstanceId>,
    runs: HashMap<InstanceId, usize>,
    picture: Option<Rc<super::Picture>>,
}

impl NeedlessDrawing {
    pub(super) const NAME: &str = "needless-drawing";

    pub(super) fn see(&mut self, frame: &Moment<'_>, lens: &mut Lens<'_, '_>) -> Result<Vec<Finding>, String> {
        let stamps = frame.items.iter().map(|item| (item.identity, item.stamp)).collect();
        let before = std::mem::replace(&mut self.stamps, stamps);
        let playing = frame.items.iter().filter(|item| item.plays).map(|item| item.identity).collect();
        let due = std::mem::replace(&mut self.playing, playing);
        let causes = frame
            .items
            .iter()
            .filter(|item| {
                due.contains(&item.identity)
                    || before.get(&item.identity).is_some_and(|stamp| *stamp != item.stamp)
            })
            .collect::<Vec<_>>();
        let still = !(frame.scrolled.is_some() || frame.resized || frame.rows_changed);
        let shown = (still && !causes.is_empty()).then(|| lens.picture()).transpose()?;
        let same = shown.is_some() && shown == self.picture;
        self.picture = shown;
        let known = std::mem::take(&mut self.runs);
        if !same {
            return Ok(Vec::new());
        }
        self.runs = causes
            .iter()
            .map(|item| (item.identity, known.get(&item.identity).map_or(1, |run| run + 1)))
            .collect();
        Ok(causes
            .into_iter()
            .filter(|item| self.runs[&item.identity] == LIMIT)
            .map(|item| {
                let what = if due.contains(&item.identity) { "asks for a new frame" } else { "changes" };
                let message = format!("{what} {LIMIT} times in a row although the picture stays the same");
                frame.finding(Self::NAME, item, message, &[("frames", LIMIT as f64)])
            })
            .collect())
    }
}
