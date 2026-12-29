use super::*;

impl Record<'_> {
    pub(super) fn clip_layers(self) -> Vec<ClipLayer> {
        let layers = self.list("mix").unwrap_or_default().iter().take(4);
        let read = |&layer: &Value| {
            let r = Record::new(self.values, layer);
            let clip = r.text("clip").filter(|clip| !clip.is_empty())?;
            let (joint, additive) = (r.text("joint"), r.boolean("additive", false));
            Some(ClipLayer {
                clip: clip.to_owned(),
                weight: r.float("weight", 1.),
                joint: joint.map(str::to_owned),
                sync: r.boolean("sync", joint.is_none() && !additive),
                looped: r.boolean("loop", true),
                additive,
            })
        };
        layers.filter_map(read).collect()
    }
}
