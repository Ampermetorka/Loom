use super::commands::*;
use super::floats;
use super::pipelines::Pipeline;
use super::plan::{NUMBERS, Plan};
use super::resources::{Resource, Sheet};

#[derive(Clone, Debug)]
pub struct Ascii {
    pub size: [usize; 2],
    pub cells: [usize; 2],
    pub uniforms: [[f32; 4]; 55],
    pub finds_edges: bool,
    pub letters: Sheet,
    pub fine: Option<Fine>,
}

#[derive(Clone, Debug)]
pub struct Fine {
    pub cells: [usize; 2],
    pub area: [usize; 4],
    pub letters: Sheet,
}

const WHOLE: Command = Command::Draw { vertices: 3, instances: 1 };

impl Plan<'_> {
    fn sheet_at(&mut self, index: u8, sheet: &Sheet) {
        self.keep(Resource::Sheet(sheet.clone()));
        self.set(Command::Texture { index, id: sheet.id, is_decoded: false });
    }

    pub fn ascii(&mut self, ascii: &Ascii) {
        let numbers = self.place(256);
        floats(self.bytes, ascii.uniforms.into_iter().flatten());
        let mut target = |slot, format, size| {
            self.set(Command::Target { slot, format, size, samples: 1, is_passing: false });
        };
        for slot in [Slot::Dog, Slot::Edge] {
            target(slot, Format::Alpha, ascii.size);
        }
        for slot in [Slot::Ink, Slot::Paper] {
            target(slot, Format::Rgba, ascii.cells);
        }
        if let Some(fine) = &ascii.fine {
            for slot in [Slot::FineInk, Slot::FinePaper] {
                target(slot, Format::Rgba, fine.cells);
            }
        }
        if ascii.finds_edges {
            self.pass(Pass::of([Some(Slot::Dog), None], Load::Anything));
            self.cover(Pipeline::AsciiDog, &[Slot::Scene]);
            self.set(WHOLE);
            self.set(Command::End);
        }
        let load = if ascii.finds_edges { Load::Anything } else { Load::Cleared };
        self.pass(Pass::of([Some(Slot::Edge), None], load));
        if ascii.finds_edges {
            self.cover(Pipeline::AsciiEdge, &[Slot::Dog, Slot::SceneDepth, Slot::Info]);
            self.set(WHOLE);
        }
        self.set(Command::End);
        self.pass(Pass::of([Some(Slot::Ink), Some(Slot::Paper)], Load::Anything));
        self.cover(Pipeline::AsciiCell, &[Slot::Scene, Slot::Info, Slot::Edge]);
        self.buffer(Stage::Fragment, 0, numbers, NUMBERS, 1);
        self.set(WHOLE);
        self.set(Command::End);
        if let Some(fine) = &ascii.fine {
            let [left, top, width, height] = fine.area;
            self.pass(Pass::of([Some(Slot::FineInk), Some(Slot::FinePaper)], Load::Cleared));
            self.cover(Pipeline::AsciiFine, &[Slot::Scene, Slot::Info, Slot::Edge, Slot::Paper]);
            self.buffer(Stage::Fragment, 0, numbers, NUMBERS, 1);
            self.set(Command::Scissor { left, top, width, height });
            self.set(WHOLE);
            self.set(Command::End);
        }
        let (ink, paper) = if ascii.fine.is_some() { (Slot::FineInk, Slot::FinePaper) } else { (Slot::Ink, Slot::Paper) };
        self.pass(Pass::of([Some(Slot::Screen), None], Load::Anything));
        self.cover(Pipeline::AsciiCompose, &[Slot::Ink, Slot::Paper]);
        self.sheet_at(2, &ascii.letters);
        for (index, slot) in [(3, Slot::Scene), (4, ink), (5, paper), (7, Slot::Info)] {
            self.set(Command::Shown { index, slot });
        }
        self.sheet_at(6, ascii.fine.as_ref().map_or(&ascii.letters, |fine| &fine.letters));
        self.buffer(Stage::Fragment, 0, numbers, NUMBERS, 1);
        self.set(WHOLE);
        self.set(Command::End);
    }
}
