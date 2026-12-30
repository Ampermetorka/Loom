use loom_render::scene_pictures::letter;
use std::{collections::HashMap, sync::OnceLock};

pub(crate) const FONT: u64 = 0;

static FONTS: [[OnceLock<Font>; 2]; 2] = [const { [const { OnceLock::new() }; 2] }; 2];

#[derive(Default)]
struct Font {
    width: f64,
    ascent: f64,
    descent: f64,
    glyphs: HashMap<char, Glyph>,
}

struct Glyph {
    advance: f64,
    outline: Box<[f32]>,
}

impl Font {
    fn read(data: &[u8]) -> Option<Self> {
        let (numbers, []) = data.as_chunks() else { return None };
        let mut numbers = numbers.iter().map(|&bytes| f32::from_le_bytes(bytes));
        let mut next = || numbers.next();
        let [width, ascent, descent] = [next()?, next()?, next()?].map(f64::from);
        let mut glyphs = HashMap::new();
        while let Some(code) = next() {
            let (advance, count) = (next()?.into(), next()?);
            let mut outline = vec![count];
            for _ in 0..count as usize {
                let step = next()?;
                outline.push(step);
                for _ in 0..*[2, 2, 6, 0].get(step as usize)? {
                    outline.push(next()?);
                }
            }
            glyphs.insert(char::from_u32(code as u32)?, Glyph { advance, outline: outline.into() });
        }
        Some(Self { width, ascent, descent, glyphs })
    }

    fn draw(&self, c: char, [width, height]: [usize; 2]) -> Option<Vec<u8>> {
        let Glyph { advance, outline } = self.glyphs.get(&c)?;
        let (w, h) = (width as f64, height as f64);
        let scale = (w / self.width).min(h / (self.ascent + self.descent));
        let x = ((w - advance * scale) / 2.).round();
        let y = h - ((h - (self.ascent - self.descent) * scale) / 2.).round();
        let mut program = vec![scale, 0., 0., -scale, x, y, 1. / scale, 0., 0., -1. / scale, -x / scale, y / scale, 3., 0.];
        program.extend(outline.iter().map(|&number| f64::from(number)));
        let mut ink = vec![0.; width * height];
        loom_pixels::coverage(&program, width, height, false, &mut ink).ok()?;
        Some(ink.iter().map(|share| (share * 255.).round() as u8).collect())
    }
}

pub(super) fn mask(c: char, size: [usize; 2], bold: bool) -> Option<Vec<u8>> {
    let [own, lent] = &FONTS[usize::from(bold)];
    letter(c, size, || {
        let ink = own.wait().draw(c, size);
        if ink.is_none() && ('\u{2010}'..='\u{28ff}').contains(&c) { lent.wait().draw(c, size) } else { ink }
    })
}

pub(crate) fn deliver(bold: usize, lent: usize, data: &[u8]) -> bool {
    FONTS.get(bold).and_then(|fonts| fonts.get(lent)).is_some_and(|font| font.set(Font::read(data).unwrap_or_default()).is_ok())
}

#[cfg(test)]
fn font(letters: &[(char, f32, &[f32])]) -> Vec<u8> {
    let mut numbers = vec![4., 6., 2.];
    for &(c, advance, outline) in letters {
        numbers.extend([c as u32 as f32, advance]);
        numbers.extend(outline);
    }
    numbers.iter().flat_map(|number| number.to_le_bytes()).collect()
}

#[cfg(test)]
const BAR: &[f32] = &[5., 0., 1., 0., 1., 3., 0., 1., 3., 6., 1., 1., 6., 3.];

#[test]
fn a_letter_stands_on_its_line_in_the_middle_of_a_cell_of_any_size() {
    let font = Font::read(&font(&[('l', 4., BAR), ('i', 2., &[0.])])).unwrap();
    let rows = |rows: [&[u8]; 2]| Some([rows[0].repeat(6), rows[1].repeat(2)].concat());
    assert_eq!(font.draw('l', [4, 8]), rows([&[0, 255, 255, 0], &[0; 4]]));
    assert_eq!(font.draw('l', [6, 8]), rows([&[0, 0, 255, 255, 0, 0], &[0; 6]]));
    let double = font.draw('l', [8, 16]).unwrap();
    assert_eq!(double.iter().filter(|&&ink| ink == 255).count(), 4 * 12);
    assert_eq!(font.draw('i', [4, 8]), Some(vec![0; 32]));
    assert_eq!(font.draw('x', [4, 8]), None);
}

#[test]
fn a_font_that_ends_early_has_no_letters() {
    let whole = font(&[('l', 4., BAR)]);
    assert!((1..whole.len()).filter(|&count| count != 12).all(|count| Font::read(&whole[..count]).is_none()));
    assert!(Font::read(&font(&[('l', 4., &[1., 4.])])).is_none());
    assert!(!deliver(2, 0, &whole) && !deliver(0, 2, &whole));
}

#[cfg(test)]
extern "C" fn display(shows_scenes: usize, event: u32, _: u64, _: u64, _: u32, _: &super::Style, _: *const u8, _: usize, _: *const u64, _: usize) -> bool {
    !(30..=35).contains(&event) && (event != 20 || shows_scenes == 1)
}

#[cfg(test)]
fn show(glyphs: &str, shows_scenes: usize) -> bool {
    let page = crate::page::motion_tests::test_page(&format!(r#"Scene3D(shadows: false) {{ GlyphGrass(area: [4, 4], glyphs: "{glyphs}") }}.frame(width: 64, height: 64)"#));
    let handle = super::open().id;
    assert!(super::present(handle, page, 1., shows_scenes, display).is_some());
    let state = crate::find::<std::sync::Mutex<super::Presenter>>(handle).unwrap();
    let has_ink = state.lock().unwrap().pictures.images().iter().any(|image| image.pixels.iter().any(|&byte| byte > 0));
    assert!(crate::free(handle) && crate::free(page));
    has_ink
}

#[test]
fn a_page_waits_only_for_the_part_of_the_font_that_its_scene_needs() {
    use std::{sync::mpsc::{RecvTimeoutError, channel}, thread::spawn, time::Duration};
    show("|", 0);
    let bar = |c| font(&[(c, 4., BAR)]);
    for (lent, glyphs, parts) in [(0, "|", [bar('|'), font(&[('|', 4., &[0.])])]), (1, "↑", [bar('↑'), bar('↑')])] {
        let (shown, is_shown) = channel();
        spawn(move || shown.send(show(glyphs, 1)));
        assert_eq!(is_shown.recv_timeout(Duration::from_millis(200)), Err(RecvTimeoutError::Timeout));
        if lent == 1 { assert_eq!(mask('字', [4, 8], false), None); }
        assert!(parts.iter().enumerate().all(|(bold, part)| deliver(bold, lent, part)));
        assert_eq!(is_shown.recv_timeout(Duration::from_secs(20)), Ok(true));
    }
    let ink = |c, bold| mask(c, [4, 8], bold).map(|ink| ink.contains(&255));
    assert_eq!([ink('|', false), ink('|', true), ink('↑', true), ink('→', true)], [Some(true), Some(false), Some(true), None]);
    assert!(!deliver(0, 0, &[]));
}
