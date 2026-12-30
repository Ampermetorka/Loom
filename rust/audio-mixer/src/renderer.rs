use crate::BLOCK_FRAMES;
use crate::command::{Command, Mailbox};
use crate::stage::{Blocks, Stage};
use std::mem::{replace, swap};
use std::sync::{Arc, Mutex};

#[derive(Debug)]
pub struct Renderer {
    mailbox: Arc<Mutex<Mailbox>>,
    commands: Vec<Command>,
    stage: Box<Stage>,
    old: Option<Box<Stage>>,
    blocks: Box<Blocks>,
    has_endings: bool,
}

impl Renderer {
    pub(crate) fn new(mailbox: Arc<Mutex<Mailbox>>, stage: Box<Stage>) -> Self {
        Self {
            mailbox,
            commands: Vec::new(),
            stage,
            old: None,
            blocks: Box::default(),
            has_endings: false,
        }
    }

    pub fn render(&mut self, output: &mut [f32]) {
        self.receive();
        output.fill(0.0);
        let frames = output.len() / 2;
        for part in output[..frames * 2].chunks_mut(BLOCK_FRAMES * 2) {
            self.stage.mix(&mut self.blocks, part);
        }
        let has_endings = self.stage.sweep(false);
        self.hand_back(has_endings);
    }

    pub fn render_lane(&mut self, lane: usize, output: &mut [f32]) -> bool {
        self.receive();
        let mut is_heard = false;
        for part in output.chunks_mut(BLOCK_FRAMES) {
            is_heard |= self.stage.mix_lane(lane, &mut self.blocks, part);
        }
        let has_endings = self.stage.sweep(false);
        self.hand_back(has_endings);
        is_heard
    }

    pub fn settle(&mut self) {
        self.receive();
        let has_endings = self.stage.sweep(true);
        self.hand_back(has_endings);
    }

    fn receive(&mut self) {
        let Ok(mut mailbox) = self.mailbox.try_lock() else {
            return;
        };
        if self.old.is_some() {
            if mailbox.old.is_some() {
                return;
            }
            mailbox.old = self.old.take();
        }
        let next = mailbox.next.take();
        if !mailbox.commands.is_empty() {
            swap(&mut mailbox.commands, &mut self.commands);
            mailbox.turn += 1;
            (mailbox.has_endings, self.has_endings) = (true, true);
        }
        drop(mailbox);
        if let Some(mut stage) = next {
            stage.adopt(&mut self.stage);
            self.old = Some(replace(&mut self.stage, stage));
        }
        for command in self.commands.drain(..) {
            self.stage.apply(command);
        }
    }

    fn hand_back(&mut self, has_endings: bool) {
        let returned = self.stage.returned();
        if returned.is_empty() && self.old.is_none() && self.has_endings == has_endings {
            return;
        }
        let Ok(mut mailbox) = self.mailbox.try_lock() else {
            return;
        };
        (mailbox.has_endings, self.has_endings) = (has_endings, has_endings);
        if mailbox.returned.capacity() - mailbox.returned.len() >= returned.len() {
            mailbox.returned.append(returned);
        }
        if mailbox.old.is_none() {
            mailbox.old = self.old.take();
        }
    }
}
