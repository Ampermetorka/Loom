use super::{Node, Sink, send};
use loom_render::scene_pictures::letter;
use std::{cell::Cell, sync::OnceLock};

thread_local! {
    static DISPLAY: Cell<Option<(Sink, usize)>> = const { Cell::new(None) };
}

struct Letter {
    size: [usize; 2],
    ink: OnceLock<Vec<u8>>,
}

pub(super) fn drawn_by<T>(sink: Sink, ctx: usize, work: impl FnOnce() -> T) -> T {
    DISPLAY.set(Some((sink, ctx)));
    let done = work();
    DISPLAY.set(None);
    done
}

pub(super) fn mask(c: char, size: [usize; 2], bold: bool) -> Option<Vec<u8>> {
    letter(c, size, || {
        let (sink, ctx) = DISPLAY.get()?;
        let id = crate::keep(|_| 0, || Some(Letter { size, ink: OnceLock::new() })).id;
        let mut node = Node { name: c.into(), ..Node::default() };
        node.style.args[..3].copy_from_slice(&[size[0] as f64, size[1] as f64, bold.into()]);
        send(sink, ctx, 29, id, &node);
        let ink = crate::find::<Letter>(id).and_then(|letter| letter.ink.get().cloned());
        crate::free(id);
        ink
    })
}

pub(crate) fn deliver(id: u64, width: usize, height: usize, data: &[u8]) -> bool {
    crate::find::<Letter>(id).is_some_and(|letter| {
        letter.size == [width, height] && data.len() == width * height && letter.ink.set(data.to_vec()).is_ok()
    })
}

#[cfg(test)]
extern "C" fn draw(refuses: usize, event: u32, id: u64, _: u64, _: u32, style: &super::Style, _: *const u8, length: usize, _: *const u64, _: usize) -> bool {
    let [width, height, bold] = [0, 1, 2].map(|i| style.args[i] as usize);
    let ink = vec![7 + bold as u8; width * height];
    assert!(event == 29 && length == 1 && !deliver(id, height, width, &ink) && !deliver(id, width, height, &ink[1..]));
    refuses == 0 && deliver(id, width, height, &ink) && !deliver(id, width, height, &ink)
}

#[test]
fn the_display_draws_a_letter_only_while_its_page_is_drawn() {
    let ask = |refuses, bold| drawn_by(draw, refuses, || ['A', ' '].map(|c| mask(c, [2, 3], bold)));
    assert_eq!(ask(0, false), [Some(vec![7; 6]), Some(vec![0; 6])]);
    assert_eq!(ask(0, true)[0], Some(vec![8; 6]));
    assert_eq!(ask(1, true), [None, Some(vec![0; 6])]);
    assert_eq!(mask('A', [2, 3], true), None);
}

#[cfg(test)]
thread_local! {
    static ASKED: Cell<usize> = const { Cell::new(0) };
}

#[cfg(test)]
extern "C" fn display(shows_scenes: usize, event: u32, id: u64, owner: u64, index: u32, style: &super::Style, name: *const u8, length: usize, children: *const u64, count: usize) -> bool {
    if event == 29 {
        ASKED.set(ASKED.get() + 1);
        return draw(0, event, id, owner, index, style, name, length, children, count);
    }
    event != 20 || shows_scenes == 1
}

#[test]
fn a_page_asks_the_display_for_the_letters_of_a_scene_that_it_shows_itself() {
    let source = r#"Scene3D(shadows: false) { Particles3D(count: 9, glyphs: "*", life: 9) }.frame(width: 64, height: 64)"#;
    let asked = [0, 1].map(|shows_scenes| {
        let page = crate::page::motion_tests::test_page(source);
        let handle = super::open().id;
        ASKED.take();
        assert!(super::present(handle, page, 2., shows_scenes, display).is_some());
        assert!(crate::free(handle) && crate::free(page));
        ASKED.take()
    });
    assert_eq!(asked, [0, 1]);
}
