use super::{super::{glass::loom_glass_supported, image_cache::premultiplied}, emoji};
use gpui::{Bounds, Corners, DevicePixels, FontId, GlyphId, Pixels, Point, RenderGlyphParams, RenderImage, Result, Window, point, px, size};
use std::{array::from_fn, cell::RefCell, collections::HashMap, mem::take, sync::Arc};

const LARGEST_STRETCH: f32 = 1.02;
const LARGEST_SIDE: f32 = 192.;
const LEVELS: usize = 3;
const GAP: usize = 2;
const ACROSS: usize = 4;
const DRAWN_IN_A_FRAME: usize = 16;
const SETTLED_IN_A_FRAME: usize = 4;
const MAX_BYTES: usize = 8 << 20;
const IDLE_FRAMES: u32 = 30;
const SPARE_FRAMES: u32 = 1200;

#[derive(Clone, Copy)]
struct Zoomed {
    origin: Point<DevicePixels>,
    side: [usize; 2],
    corner: [usize; 2],
    is_exact: bool,
}

struct Sheet {
    emoji: HashMap<RenderGlyphParams, Zoomed>,
    picture: Arc<RenderImage>,
    idle: u32,
}

#[derive(Default)]
struct Pictures {
    sheets: Vec<Sheet>,
    wanted: Vec<RenderGlyphParams>,
    due: Vec<RenderGlyphParams>,
    settled: usize,
    is_full: bool,
    settles: bool,
    waits: bool,
}

thread_local! {
    static PICTURES: RefCell<Pictures> = RefCell::default();
}

impl Sheet {
    fn draw(wanted: Vec<RenderGlyphParams>) -> Option<Self> {
        let drawn: Vec<_> = wanted.into_iter().filter_map(|params| emoji(&params).map(|(place, pixels)| {
            let [across, down] = [place.size.width.0 as usize, place.size.height.0 as usize];
            (params, place.origin, across, pixels, [across, down].map(|length| length.next_multiple_of(1 << (LEVELS - 1)).max(4 * GAP)))
        })).collect();
        let [wide, high] = drawn.iter().fold([0; 2], |[wide, high], &(.., side)| [wide.max(side[0] + GAP), high.max(rows(side) + GAP)]);
        let [width, height] = [wide * drawn.len().min(ACROSS), high * drawn.len().div_ceil(ACROSS)];
        let mut sheet = vec![[0; 4]; width * height];
        let emoji = drawn.into_iter().enumerate().map(|(index, (params, origin, across, pixels, side))| {
            let cell = [index % ACROSS * wide, index / ACROSS * high];
            let start = |level| { let [left, top] = corner(side, level); (cell[1] + top) * width + cell[0] + left };
            for (row, from) in pixels.as_chunks::<4>().0.chunks_exact(across.max(1)).enumerate() {
                sheet[start(0) + row * width..][..across].copy_from_slice(from);
            }
            for level in 1..LEVELS {
                for (x, y) in (0..side[1] >> level).flat_map(|y| (0..side[0] >> level).map(move |x| (x, y))) {
                    let at = start(level - 1) + 2 * (y * width + x);
                    let four = [at, at + 1, at + width, at + width + 1].map(|at| sheet[at]);
                    sheet[start(level) + y * width + x] = from_fn(|part| (four.iter().map(|pixel: &[u8; 4]| u16::from(pixel[part])).sum::<u16>() + 2).div_euclid(4) as u8);
                }
            }
            (params, Zoomed { origin, side, corner: cell, is_exact: false })
        }).collect();
        Some(Self { emoji, picture: premultiplied(width as u32, height as u32, sheet.into_flattened())?, idle: 0 })
    }

    fn bytes(&self) -> usize {
        self.picture.as_bytes(0).map_or(0, <[u8]>::len)
    }
}

fn corner([width, height]: [usize; 2], level: usize) -> [usize; 2] {
    [(1..level).map(|before| (width >> before) + GAP).sum(), if level > 0 { height + GAP } else { 0 }]
}

fn rows([_, height]: [usize; 2]) -> usize {
    height + GAP + height / 2
}

impl Pictures {
    fn bytes(&self) -> usize {
        self.sheets.iter().map(Sheet::bytes).sum()
    }

    fn keep(&mut self, params: &RenderGlyphParams) -> Option<(Zoomed, Arc<RenderImage>)> {
        if !self.due.is_empty() && let Some(sheet) = Sheet::draw(take(&mut self.due)) {
            self.is_full = self.bytes() + sheet.bytes() > MAX_BYTES;
            self.sheets.extend((!self.is_full).then_some(sheet));
        }
        let found = self.sheets.iter_mut().find_map(|sheet| {
            let zoomed = *sheet.emoji.get(params)?;
            sheet.idle = 0;
            Some((zoomed, sheet.picture.clone()))
        });
        if found.is_none() && !self.is_full && self.wanted.len() < DRAWN_IN_A_FRAME && !self.wanted.contains(params) {
            self.wanted.push(params.clone());
        }
        found
    }

    fn rest(&mut self, params: &RenderGlyphParams) -> Option<(Zoomed, Arc<RenderImage>)> {
        if !self.settles {
            return None;
        }
        let sheet = self.sheets.iter_mut().find(|sheet| sheet.emoji.contains_key(params))?;
        let zoomed = sheet.emoji.get_mut(params).filter(|zoomed| !zoomed.is_exact)?;
        if self.settled < SETTLED_IN_A_FRAME {
            self.settled += 1;
            zoomed.is_exact = true;
            return None;
        }
        sheet.idle = 0;
        self.waits = true;
        Some((*zoomed, sheet.picture.clone()))
    }

    fn sweep(&mut self, mut retire: impl FnMut(Arc<RenderImage>)) {
        self.due = take(&mut self.wanted);
        self.settled = 0;
        let (before, most) = (self.sheets.len(), if self.is_full { IDLE_FRAMES } else { SPARE_FRAMES });
        self.sheets.retain_mut(|sheet| {
            sheet.idle += 1;
            let stays = sheet.idle <= most;
            if !stays {
                retire(sheet.picture.clone());
            }
            stays
        });
        self.is_full &= self.sheets.len() == before;
        self.settles = self.sheets.iter().flat_map(|sheet| sheet.emoji.values()).any(|zoomed| !zoomed.is_exact);
    }
}

fn level(scale: f32) -> (f32, usize) {
    let steps = (scale / LARGEST_STRETCH).log2().ceil();
    (steps.max(0.).exp2(), ((-steps).max(0.) as usize).min(LEVELS - 1))
}

pub(super) fn settles() -> bool {
    PICTURES.with_borrow(|pictures| pictures.settles)
}

pub(in crate::desktop) fn waits() -> bool {
    PICTURES.with_borrow_mut(|pictures| {
        if pictures.waits { pictures.settled = 0; }
        take(&mut pictures.waits)
    })
}

#[allow(clippy::too_many_arguments)]
pub(super) fn paint(origin: Point<Pixels>, font_id: FontId, glyph_id: GlyphId, font_size: f32, scale: f32, zooms: bool, window: &mut Window) -> Result<bool> {
    let device = window.scale_factor();
    let (drawn, level) = if zooms { level(scale) } else { (scale, 0) };
    let side = font_size * drawn;
    if !(loom_glass_supported() && side > 0. && side * device <= LARGEST_SIDE) {
        return Ok(false);
    }
    let params = RenderGlyphParams { font_id, glyph_id, font_size: px(side), subpixel_variant: Point::default(), scale_factor: device, is_emoji: true, subpixel_rendering: false, dilation: 0 };
    let kept = PICTURES.with_borrow_mut(|pictures| if zooms { pictures.keep(&params) } else { pictures.rest(&params) });
    let Some((Zoomed { origin: offset, side, corner: cell, .. }, picture)) = kept else { return Ok(false) };
    let ratio = scale / drawn;
    let at = [(origin.x, offset.x), (origin.y, offset.y)].map(|(origin, offset)| (f32::from(origin) * device + offset.0 as f32 * ratio).round());
    let shown = side.map(|length| (length as f32 * ratio).round().max(1.));
    let stretch: [f32; 2] = from_fn(|axis| shown[axis] / (side[axis] >> level) as f32);
    let place = |[x, y]: [f32; 2], [width, height]: [f32; 2]| Bounds::new(point(px(x / device), px(y / device)), size(px(width / device), px(height / device)));
    let (corner, whole) = (corner(side, level), picture.size(0));
    let sheet = place(from_fn(|axis| at[axis] - (cell[axis] + corner[axis]) as f32 * stretch[axis]), [whole.width.0 as f32 * stretch[0], whole.height.0 as f32 * stretch[1]]);
    window.paint_image(place(at, shown), sheet, Corners::default(), picture, 0, false)?;
    Ok(true)
}

pub(in crate::desktop) fn sweep(retire: impl FnMut(Arc<RenderImage>)) {
    PICTURES.with_borrow_mut(|pictures| pictures.sweep(retire));
}

#[cfg(all(test, feature = "capture"))]
pub(in crate::desktop) fn kept_emoji() -> usize {
    PICTURES.with_borrow(|pictures| pictures.sheets.iter().map(|sheet| sheet.emoji.len()).sum())
}

pub(super) fn reset() {
    PICTURES.take();
}

#[cfg(all(test, feature = "capture"))]
mod tests {
    use super::*;
    use crate::desktop::text;
    use gpui::{App, AppContext, Context, IntoElement, Render, Styled, TestAppContext, canvas};

    struct Emoji(f32, f32, bool);

    impl Render for Emoji {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let Emoji(side, scale, zooms) = *self;
            let paint = move |_, _, window: &mut Window, cx: &mut App| {
                text::install(window.text_system().clone());
                for (line, letters) in [c"\u{1f44b}\u{1f680}", c"\u{1f600}\u{1f525}\u{1f44b}\u{1f60d}\u{1f389}\u{1f44d}"].into_iter().enumerate() {
                    text::loom_text_begin();
                    text::loom_text_span(letters.into(), c".SystemUIFont".into(), side, 400., 0, 0xff, 0., 0.);
                    text::loom_text_line(0, u32::MAX, false, 0, 0);
                    let id = text::loom_text_end();
                    text::block(id).unwrap().paint(0, 4., side * 5. / 3. * (line + 1) as f32, scale, zooms, 1., None, window, cx);
                    text::loom_text_free(id);
                }
            };
            canvas(|_, _, _| {}, paint).size_full()
        }
    }

    struct Frame {
        shown: Vec<u8>,
        pictures: HashMap<RenderGlyphParams, Arc<RenderImage>>,
        waits: bool,
    }

    fn frames(steps: &[(f32, bool)]) -> Vec<Frame> {
        frames_of(24., steps)
    }

    fn frames_of(side: f32, steps: &[(f32, bool)]) -> Vec<Frame> {
        text::reset();
        let system = gpui_platform::current_text_system();
        text::install_platform(system.clone());
        let mut cx = TestAppContext::builder().with_text_system(system).with_renderer_factory(gpui_platform::current_headless_renderer).build();
        let window = cx.open_headless_window(size(px(11. * side), px(4. * side)), |_, cx| cx.new(|_| Emoji(side, 1., false))).unwrap();
        steps.iter().map(|&(scale, zooms)| {
            cx.update_window(window.into(), |view, window, cx| {
                sweep(|picture| cx.drop_image(picture, Some(window)));
                view.downcast::<Emoji>().unwrap().update(cx, |view, cx| {
                    *view = Emoji(side, scale, zooms);
                    cx.notify();
                });
                window.draw(cx).clear(cx);
            }).unwrap();
            let pictures = PICTURES.with_borrow(|pictures| pictures.sheets.iter().flat_map(|sheet| sheet.emoji.keys().map(|params| (params.clone(), sheet.picture.clone()))).collect());
            Frame { shown: cx.capture_screenshot(window.into()).unwrap().into_bytes(), pictures, waits: waits() }
        }).collect()
    }

    fn ink(shown: &[u8]) -> usize {
        shown.chunks(4).filter(|pixel| *pixel != &shown[..4]).count()
    }

    fn apart(one: &[u8], other: &[u8]) -> usize {
        one.iter().zip(other).map(|(a, b)| usize::from(a.abs_diff(*b))).sum()
    }

    fn moved(shown: &[u8], pixels: usize) -> usize {
        let mut aside = shown.to_vec();
        aside.rotate_right(4 * pixels);
        apart(&aside, shown)
    }

    #[test]
    fn a_growing_emoji_is_drawn_once() {
        let growth: Vec<_> = (0..=36).map(|step| (0.1 + step as f32 / 40., true)).collect();
        let shown = frames(&growth);
        assert!(shown.windows(2).filter(|pair| pair[0].shown != pair[1].shown).count() > 30, "the emoji grows");
        assert_eq!([shown[0].pictures.len(), shown[1].pictures.len()], [0, 7]);
        assert!(shown[1..].iter().all(|frame| frame.pictures == shown[1].pictures));
    }

    #[test]
    fn the_emoji_that_get_no_picture_yet_are_shown_too() {
        let [exact, first, second] = <[Frame; 3]>::try_from(frames_of(96., &[(0.6, false), (0.6, true), (0.6, true)])).ok().unwrap();
        assert_eq!([&exact, &first, &second].map(|frame| frame.pictures.len()), [0, 0, 7]);
        assert!(first.shown != second.shown, "the pictures are what the frame shows");
        for frame in [first, second] {
            assert!(apart(&frame.shown, &exact.shown) < moved(&exact.shown, 1));
            assert!(ink(&frame.shown).abs_diff(ink(&exact.shown)) < ink(&exact.shown) / 12);
        }
    }

    #[test]
    fn an_emoji_at_rest_looks_the_same_after_it_grew() {
        let rest = frames(&[(1., false)]).remove(0);
        assert!(ink(&rest.shown) > 0 && rest.pictures.is_empty() && !rest.waits);
        let mut grown = frames(&[(0.3, true), (0.7, true), (0.98, true), (1., false), (1., false), (1., false)]).split_off(2);
        assert_eq!(grown.iter().map(|frame| frame.waits).collect::<Vec<_>>(), [false, true, false, false]);
        assert!(grown.split_off(2).iter().all(|frame| frame.shown == rest.shown));
        let furthest = grown[1].shown.iter().zip(&rest.shown).map(|(a, b)| a.abs_diff(*b)).max();
        assert!(furthest <= Some(1), "{furthest:?}");
    }

    #[test]
    fn a_growing_emoji_looks_like_one_drawn_at_its_size() {
        let (mut all, mut one_pixel) = (0, 0);
        for (side, scale) in [0.25, 0.3, 0.4, 0.5, 0.52, 0.6, 0.7, 0.8, 0.9, 0.975, 1.].map(|scale| (96., scale)).into_iter().chain([(24., 1.3)]) {
            let [exact, _, scaled] = <[Frame; 3]>::try_from(frames_of(side, &[(scale, false), (scale, true), (scale, true)])).ok().unwrap();
            assert_eq!([exact.pictures.len(), scaled.pictures.len()], [0, 7]);
            let off = apart(&scaled.shown, &exact.shown);
            assert!(off < moved(&exact.shown, 3), "{scale}");
            (all, one_pixel) = (all + off, one_pixel + moved(&exact.shown, 1));
        }
        assert!(all < one_pixel);
    }

    #[test]
    fn a_large_emoji_is_drawn_as_before() {
        let large = frames(&[(9., true)]).remove(0);
        assert!(ink(&large.shown) > 0 && large.pictures.is_empty());
    }

    #[test]
    fn pictures_are_drawn_a_few_in_a_frame_stay_under_the_limit_and_are_given_back() {
        let shown = frames(&[(0.7, true), (0.7, true)]).remove(1);
        let known = shown.pictures.keys().next().unwrap().clone();
        PICTURES.with_borrow_mut(|pictures| {
            pictures.sheets.clear();
            let (mut given, mut frames) = (0, 0);
            let sizes: Vec<_> = (0..200).map(|step| RenderGlyphParams { font_size: px(80. + step as f32 / 8.), ..known.clone() }).collect();
            while !pictures.is_full && frames < sizes.len() {
                pictures.sweep(|_| given += 1);
                assert!(sizes.iter().filter(|params| pictures.keep(params).is_some()).count() <= frames * DRAWN_IN_A_FRAME);
                assert!(pictures.sheets.len() <= frames && pictures.bytes() <= MAX_BYTES);
                frames += 1;
            }
            let most = pictures.sheets.len();
            assert!(pictures.is_full && given == 0 && most > 1 && most * DRAWN_IN_A_FRAME < sizes.len());
            for _ in 0..IDLE_FRAMES {
                pictures.sweep(|_| given += 1);
                assert!(pictures.keep(&sizes[199]).is_none() && pictures.wanted.is_empty());
            }
            for found in [false, true] {
                pictures.sweep(|_| given += 1);
                assert_eq!(pictures.keep(&sizes[199]).is_some(), found);
            }
            assert_eq!((given, pictures.sheets.len()), (most, 1));
            (0..=SPARE_FRAMES).for_each(|_| pictures.sweep(|_| given += 1));
            assert_eq!((given, pictures.sheets.len()), (most + 1, 0));
        });
    }

    #[test]
    fn a_closed_surface_keeps_no_pictures() {
        assert_eq!(frames(&[(0.7, true), (0.7, true)])[1].pictures.len(), 7);
        text::reset();
        assert!(PICTURES.with_borrow(|pictures| pictures.sheets.is_empty()));
    }
}
