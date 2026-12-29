use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReadHead {
    frames: usize,
    loops: bool,
    cursor: usize,
}

impl ReadHead {
    pub fn new(frames: usize, rate: u32, loops: bool, offset: f64) -> Self {
        Self::at((offset * f64::from(rate)) as usize, frames, loops)
    }

    pub(crate) fn at(cursor: usize, frames: usize, loops: bool) -> Self {
        Self {
            frames,
            loops,
            cursor: cursor.min(frames),
        }
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    pub fn frames(&self) -> usize {
        self.frames
    }

    pub fn loops(&self) -> bool {
        self.loops
    }

    pub fn take(&mut self, room: usize) -> Option<Range<usize>> {
        if room == 0 || self.frames == 0 {
            return None;
        }
        if self.cursor >= self.frames {
            if !self.loops {
                return None;
            }
            self.cursor = 0;
        }
        let start = self.cursor;
        self.cursor += room.min(self.frames - start);
        Some(start..self.cursor)
    }

    pub fn pass(&mut self, count: usize) {
        let rest = self.frames - self.cursor;
        if count <= rest {
            self.cursor += count;
        } else if self.loops && self.frames > 0 {
            self.cursor = (count - rest - 1) % self.frames + 1;
        } else {
            self.cursor = self.frames;
        }
    }

    pub fn back(&mut self, count: usize) {
        if count <= self.cursor {
            self.cursor -= count;
        } else if self.frames > 0 {
            self.cursor = (self.frames - (count - self.cursor) % self.frames) % self.frames;
        }
    }
}
