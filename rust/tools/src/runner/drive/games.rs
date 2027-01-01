use super::Screen;
use loom_compiler::{Document, NodeKind, PropKey};
use loom_render::{runtime::Display, scene_pictures::ScenePictures};
use loom_runtime::{
    display::{Grid, Scene},
    page::Snapshot,
};

#[derive(Default)]
pub(in crate::runner) struct Games {
    display: Display,
    pictures: ScenePictures,
}

impl Games {
    pub fn needed(document: &Document) -> bool {
        document.nodes.iter().any(|node| {
            node.kind == NodeKind::Scene3D
                || [PropKey::Physics, PropKey::Game].iter().any(|&key| node.prop(key).is_some())
        })
    }

    pub fn scene(&self) -> Option<&Scene> {
        self.display.drawing()
    }
}

impl Screen<'_> {
    pub(in crate::runner) fn open_games(&mut self) -> Result<(), String> {
        if Games::needed(self.doc) {
            self.games = Some(Box::default());
        }
        self.draw_games()
    }

    pub(in crate::runner) fn draw_games(&mut self) -> Result<(), String> {
        let Some(mut games) = self.games.take() else {
            return Ok(());
        };
        self.draw_at(Grid::default(), &mut games.display);
        let seconds = self.seconds();
        let result = games.pictures.prepare_frame(
            &Snapshot {
                effects: &[],
                frame_seconds: seconds,
                session_id: 0,
                seconds,
                moves_on: false,
                pager_turns: &[],
                resources: 0,
                fonts: 0,
                revision: self.runtime.revision(),
                session: &self.runtime,
                layout: &self.viewport.page,
                display: &games.display,
                access: &[],
                navigation: &Default::default(),
                viewport: self.viewport.size,
                tooltip: None,
                edit_menus: [None, None],
            },
            1.,
            true,
        );
        self.games = Some(games);
        result.map(|_| ()).map_err(|error| format!("could not draw the games of the page: {error:?}"))
    }

    pub(in crate::runner) fn play_games(&mut self) -> Result<(), String> {
        let Some(games) = self.games.take() else {
            return Ok(());
        };
        let now = self.seconds();
        let played = self.runtime.project(|session| {
            session.advance_scene_with_physics(games.scene(), now)?;
            session.advance_physics(games.scene(), now)
        });
        self.games = Some(games);
        played.map_err(|error| crate::runner::screen::error(self.doc, error))?;
        self.record()?;
        self.draw_games()
    }
}
