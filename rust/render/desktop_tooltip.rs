use super::{
    Error, Snapshot, desktop_rows, packed,
    resources::{Face, Paragraphs, ShapedText},
};
use loom_render::{
    runtime::{Align, Point, Size},
    tooltip::{Ink, TooltipDrawing, starts_right_to_left, tooltip_frame},
};

const LINES: usize = 20;

#[derive(Clone, Copy, PartialEq)]
struct Key {
    at: Point,
    viewport: Size,
    colors: [u32; 3],
    resources: (u64, u64),
}

#[derive(Clone, Copy)]
pub(super) struct LiveTooltip<'a> {
    pub text: &'a str,
    pub at: Point,
    pub viewport: Size,
    pub colors: [u32; 3],
    pub resources: (u64, u64),
}

#[derive(Default)]
pub(super) struct Tooltip {
    shown: Option<(String, Key)>,
    block: Option<ShapedText>,
    generation: u64,
}

impl<'a> LiveTooltip<'a> {
    fn from_snapshot(snapshot: &Snapshot<'a, '_>) -> Option<Self> {
        let tip = snapshot.tooltip.filter(|tip| !tip.text.is_empty())?;
        let theme = &snapshot.layout.theme;
        let color = |token, other| packed(theme.color_or(Ink::NONE, token, other), 1.);
        Some(Self {
            text: tip.text,
            at: tip.at,
            viewport: snapshot.viewport,
            colors: [
                color("tooltipText", "text"),
                color("tooltip", "background"),
                color("tooltipBorder", "separator"),
            ],
            resources: (snapshot.session_id, snapshot.resources),
        })
    }

    fn key(self) -> (&'a str, Key) {
        (self.text, Key {
            at: self.at,
            viewport: self.viewport,
            colors: self.colors,
            resources: self.resources,
        })
    }
}

impl Tooltip {
    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn is_current(&self, snapshot: &Snapshot<'_, '_>) -> bool {
        self.matches(LiveTooltip::from_snapshot(snapshot))
    }

    pub fn prepare(
        &mut self,
        drawing: &mut Option<TooltipDrawing>,
        paragraphs: &mut Paragraphs,
        snapshot: &Snapshot<'_, '_>,
    ) -> Result<(), Error> {
        self.prepare_live(drawing, paragraphs, LiveTooltip::from_snapshot(snapshot))
    }

    fn matches(&self, tip: Option<LiveTooltip<'_>>) -> bool {
        self.shown.as_ref().map(|(text, key)| (text.as_str(), *key)) == tip.map(LiveTooltip::key)
    }

    pub(super) fn prepare_live(
        &mut self,
        drawing: &mut Option<TooltipDrawing>,
        paragraphs: &mut Paragraphs,
        tip: Option<LiveTooltip<'_>>,
    ) -> Result<(), Error> {
        let tip = tip.filter(|tip| !tip.text.is_empty());
        if self.matches(tip) {
            return Ok(());
        }
        self.shown = None;
        self.block = None;
        *drawing = None;
        self.generation += 1;
        let Some((text, tip)) = tip.map(LiveTooltip::key) else { return Ok(()) };
        if !tip.at.x.is_finite() || !tip.at.y.is_finite()
            || !tip.viewport.width.is_finite() || !tip.viewport.height.is_finite()
            || tip.viewport.width <= 0. || tip.viewport.height <= 0.
        {
            return Err(Error::Geometry);
        }
        let [color, fill, border] = tip.colors;
        let face = Face {
            family: super::family(400.),
            size: 11.,
            weight: 400.,
            flags: 0,
            color,
        };
        let width = (tip.viewport.width - 24.).clamp(40., 300.);
        let laid = desktop_rows::plain(paragraphs, text, face, width, LINES)?;
        let mut widths = Vec::new();
        let measured = laid.measured(&mut widths, width)?;
        let frame = tooltip_frame(measured.size, tip.at, tip.viewport);
        let align = if starts_right_to_left(text) { Align::End } else { Align::Start };
        let mut lines = Vec::new();
        measured.place([frame.x + 8., frame.y + 4.], align, false, &mut lines)?;
        *drawing = Some(TooltipDrawing::new(frame, fill, border, lines));
        self.block = Some(laid.block);
        self.shown = Some((text.to_owned(), tip));
        Ok(())
    }
}

#[derive(Default)]
pub(in crate::desktop) struct Overlay {
    pub handle: u64,
    pub active: bool,
    pub drawing: Option<TooltipDrawing>,
    tooltip: Tooltip,
    paragraphs: Paragraphs,
}

impl Overlay {
    pub fn prepare(&mut self, handle: u64, text: &str, at: [f64; 2], viewport: [f32; 2], colors: [u32; 3]) -> Result<(), Error> {
        let tip = LiveTooltip {
            text,
            at: Point { x: at[0], y: at[1] },
            viewport: Size { width: viewport[0].into(), height: viewport[1].into() },
            colors,
            resources: (handle, crate::desktop::text::generation()),
        };
        self.handle = handle;
        self.tooltip.prepare_live(&mut self.drawing, &mut self.paragraphs, Some(tip))?;
        self.active = self.drawing.is_some();
        Ok(())
    }

    #[cfg(test)]
    pub fn generation(&self) -> u64 {
        self.tooltip.generation()
    }
}

#[cfg(all(test, feature = "capture"))]
mod tests {
    use super::*;

    fn live(text: &str) -> LiveTooltip<'_> {
        LiveTooltip {
            text,
            at: Point { x: 20., y: 30. },
            viewport: Size { width: 360., height: 240. },
            colors: [0x112233ff, 0x44556680, 0x778899ff],
            resources: (1, 2),
        }
    }

    #[test]
    fn a_live_tooltip_uses_the_hosts_position_colors_and_text_until_dismissed() {
        let _guard = crate::desktop::media::tests::exclusive();
        crate::desktop::text::tests::install_bundled();
        let mut tooltip = Tooltip::default();
        let mut paragraphs = Paragraphs::default();
        let mut drawing = None;
        let mut tip = live("Yesterday");
        tooltip.prepare_live(&mut drawing, &mut paragraphs, Some(tip)).unwrap();
        let list = drawing.as_ref().unwrap().list();
        assert_eq!(list.quads[0].color, 0x445566ff);
        assert_eq!(list.quads[0].border_color, 0x778899ff);
        assert_eq!(list.quads[0].shape.frame.x, 20.);
        assert_eq!(list.quads[0].shape.frame.y, 50.);
        assert_eq!(list.shadows[0].shape, list.quads[0].shape);
        assert_eq!(list.text.len(), 1);
        let generation = tooltip.generation();
        tooltip.prepare_live(&mut drawing, &mut paragraphs, Some(tip)).unwrap();
        assert_eq!(tooltip.generation(), generation);
        tip.text = "Today";
        tooltip.prepare_live(&mut drawing, &mut paragraphs, Some(tip)).unwrap();
        assert_eq!(tooltip.generation(), generation + 1);
        assert_eq!(tooltip.shown.as_ref().unwrap().0, "Today");
        tip.colors[1] = 0xff0000ff;
        tooltip.prepare_live(&mut drawing, &mut paragraphs, Some(tip)).unwrap();
        assert_eq!(drawing.as_ref().unwrap().list().quads[0].color, 0xff0000ff);
        tip.resources.1 += 1;
        tooltip.prepare_live(&mut drawing, &mut paragraphs, Some(tip)).unwrap();
        assert_eq!(tooltip.generation(), generation + 3);
        tooltip.prepare_live(&mut drawing, &mut paragraphs, None).unwrap();
        assert!(drawing.is_none());
        assert!(tooltip.block.is_none());
    }

    #[test]
    fn a_live_tooltip_wraps_and_stays_above_the_pointer_at_the_bottom_edge() {
        let _guard = crate::desktop::media::tests::exclusive();
        crate::desktop::text::tests::install_bundled();
        let mut tooltip = Tooltip::default();
        let mut paragraphs = Paragraphs::default();
        let mut drawing = None;
        let text = "שלום ".repeat(32) + "\nא";
        let mut tip = live(&text);
        tip.at = Point { x: 358., y: 236. };
        tooltip.prepare_live(&mut drawing, &mut paragraphs, Some(tip)).unwrap();
        let list = drawing.as_ref().unwrap().list();
        let frame = list.quads[0].shape.frame;
        assert!(list.text.len() > 1 && list.text.len() <= LINES);
        assert!(frame.x + frame.width <= 356.);
        assert!(frame.y + frame.height <= 230.);
        assert!(list.text.last().unwrap().x > list.text[0].x);
        let many = "line\n".repeat(40);
        tip.text = &many;
        tooltip.prepare_live(&mut drawing, &mut paragraphs, Some(tip)).unwrap();
        assert_eq!(drawing.as_ref().unwrap().list().text.len(), LINES);
        tip.text = "";
        tooltip.prepare_live(&mut drawing, &mut paragraphs, Some(tip)).unwrap();
        assert!(drawing.is_none());
        tip.text = "Visible";
        tooltip.prepare_live(&mut drawing, &mut paragraphs, Some(tip)).unwrap();
        tip.at.x = f64::NAN;
        assert!(tooltip.prepare_live(&mut drawing, &mut paragraphs, Some(tip)).is_err());
        assert!(drawing.is_none());
    }
}
