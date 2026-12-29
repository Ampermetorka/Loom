use crate::desktop_input::{Host, Screen, at};
use loom_runtime::{
    access::{AccessNode, Told},
    controls::{Point, batch::Input as Touch},
    layout::box_model::Size,
    model::Frame,
    page::{AccessAction, Surface},
    session::Input,
};

const SLOP: f64 = 3.;

fn hover(point: Point) -> Touch<'static> {
    Touch::Hover { point, leave_local: None, content_changed: false }
}

pub fn surface(width: f64, height: f64) -> Surface {
    Surface { viewport: Size { width, height }, accessibility: true, flat_glass: true, renders_frames: true, ..Surface::default() }
}

impl Screen {
    pub fn down(&mut self, x: f64, y: f64) {
        let point = at(x, y);
        self.input(&[hover(point)]);
        self.input(&[
            Touch::DragBegin { point },
            Touch::PressHandlerBegin { point, replacing: true },
            Touch::ClickPress { point, clicks: 1 },
        ]);
    }

    pub fn drag_to(&mut self, x: f64, y: f64) {
        let point = at(x, y);
        self.input(&[
            Touch::DragMove { point, threshold: SLOP, modifiers: 0 },
            Touch::MovePress { point, threshold: SLOP },
            hover(point),
        ]);
    }

    pub fn up(&mut self, x: f64, y: f64) {
        let point = at(x, y);
        self.input(&[
            Touch::DragEnd { point, threshold: SLOP, modifiers: 0 },
            Touch::PressHandlerEnd { point: Some(point) },
            Touch::Release { point, window_local: None, cancelled: false },
        ]);
    }

    pub fn click(&mut self, x: f64, y: f64) {
        self.down(x, y);
        self.up(x, y);
    }

    pub fn tab(&mut self) {
        self.input(&[Touch::Traverse { forward: true }]);
    }

    pub fn key(&mut self, name: &str) -> bool {
        self.input(&[Touch::Key(name)])
    }

    pub fn escape(&mut self) {
        self.input(&[Touch::CancelPress]);
    }

    pub fn spoken(&self) -> &AccessNode {
        let shown = self.page.snapshot().unwrap();
        shown.access.first().unwrap()
    }

    pub fn perform(&mut self, action: AccessAction) -> bool {
        let nodes = self.page.spoken_nodes(&Host).unwrap();
        let done = self.page.act_on_told(nodes, 0, action, self.now, &mut Host).unwrap();
        if done {
            self.hear();
        }
        done
    }

    pub fn told(&mut self) -> Told {
        let area = Frame { width: self.surface.viewport.width, height: self.surface.viewport.height, ..Frame::default() };
        self.page.told(&Host, area, &mut Host).unwrap().unwrap().remove(0)
    }

    pub fn set_at(&mut self, time: f64, name: &str, value: Input<'_>) {
        self.now = time;
        self.surface.now = time;
        self.set(name, value);
    }

    pub fn wakes(&self) -> bool {
        self.page.snapshot().unwrap().moves_on
    }
}
