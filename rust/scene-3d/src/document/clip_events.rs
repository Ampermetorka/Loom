use super::*;
use loom_runtime::host::SceneEvent;

impl DocumentScene {
    pub fn take_events(&mut self) -> Vec<SceneEvent> {
        let clips = self.driver.take_clip_events();
        let snapshot = self.driver.scene.snapshot();
        let event = |(id, name, clip)| SceneEvent::Animation(name, self.name_of(&snapshot, id).into(), clip);
        let mut events: Vec<_> = clips.into_iter().map(event).collect();
        events.append(&mut self.take_body_events());
        events
    }
}

impl Record<'_> {
    pub(super) fn clip_events(self) -> Vec<(String, f32, String)> {
        let mut events = Vec::new();
        let mut read = |clip: &str, items: Value| {
            let Value::List(items) = items else { return };
            for &item in self.values.list(items).unwrap_or_default() {
                let (time, name) = if let Value::List(pair) = item {
                    let Ok(&[time, name, ..]) = self.values.list(pair) else { continue };
                    (Some(time), Some(name))
                } else {
                    let marker = Record::new(self.values, item);
                    (marker.get("time"), marker.get("name"))
                };
                let time = time.and_then(|time| self.values.double(time)).filter(|time| time.is_finite());
                if let (Some(time), Some(Value::String(name))) = (time, name)
                    && let Some(name) = self.values.string(name).ok().filter(|name| !name.is_empty())
                {
                    events.push((clip.to_owned(), time.max(0.) as f32, name.to_owned()));
                }
            }
        };
        match self.get("events") {
            Some(Value::Record(clips)) => {
                let (keys, fields) = self.values.record(clips).unwrap_or_default();
                for (&key, &items) in keys.iter().zip(fields) {
                    read(self.values.string(key).unwrap_or_default(), items);
                }
            }
            Some(items) => read("", items),
            None => (),
        }
        events
    }
}
