pub use crate::Size;

/// `CGRect`. A negative size reads as the rectangle on the other side of the origin, as in Core Graphics.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    pub fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Rect { x, y, width, height }
    }
    pub fn of_size(size: Size) -> Self {
        Rect::new(0.0, 0.0, size.width, size.height)
    }
    pub fn min_x(&self) -> f64 {
        self.x.min(self.x + self.width)
    }
    pub fn min_y(&self) -> f64 {
        self.y.min(self.y + self.height)
    }
    pub fn max_x(&self) -> f64 {
        self.x.max(self.x + self.width)
    }
    pub fn max_y(&self) -> f64 {
        self.y.max(self.y + self.height)
    }
    /// `CGRect.width`: never negative.
    pub fn standard_width(&self) -> f64 {
        self.width.abs()
    }
    /// `CGRect.height`: never negative.
    pub fn standard_height(&self) -> f64 {
        self.height.abs()
    }
    pub fn size(&self) -> Size {
        Size::new(self.standard_width(), self.standard_height())
    }
    /// `CGRect.contains(_:)`: the other rectangle lies inside, edges included.
    pub fn contains(&self, other: &Rect) -> bool {
        other.min_x() >= self.min_x()
            && other.max_x() <= self.max_x()
            && other.min_y() >= self.min_y()
            && other.max_y() <= self.max_y()
    }
    /// `CGRect.intersects(_:)`: the rectangles share an area, rectangles that only touch do not.
    pub fn intersects(&self, other: &Rect) -> bool {
        self.min_x() < other.max_x()
            && other.min_x() < self.max_x()
            && self.min_y() < other.max_y()
            && other.min_y() < self.max_y()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameStyle {
    None,
    Sheet,
    FloatingPanel,
    SidePanel,
    Widget,
}

impl From<u8> for FrameStyle {
    fn from(style: u8) -> Self {
        match style {
            1 => Self::Sheet,
            2 => Self::FloatingPanel,
            3 => Self::SidePanel,
            4 => Self::Widget,
            _ => Self::None,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Canvas {
    pub bounds: Size,
    pub device: Size,
    pub preview_width: f64,
    pub zoom: f64,
    pub performance_width: f64,
    pub inspector_width: f64,
    pub target: Rect,
    pub style: u8,
    pub has_width: bool,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StageLayout {
    pub stage: Rect,
    pub header: Rect,
    pub body: Rect,
    pub body_bounds: Rect,
    pub preview: Rect,
    pub performance: Rect,
    pub inspector: Rect,
    pub corner: f64,
    pub body_corner: f64,
}

fn pixel(value: f64) -> f64 {
    if value == f64::from(value as i32) { value } else { value.round() }
}

fn centered(padding: f64, remaining: f64) -> f64 {
    if remaining > padding * 2.0 { (remaining / 2.0).floor() } else { padding }
}

impl StageLayout {
    pub fn new(canvas: &Canvas) -> Self {
        let (bounds, device) = (canvas.bounds, canvas.device);
        let zoom = 2f64.min(0.5f64.max(canvas.zoom));
        let style = FrameStyle::from(canvas.style);
        let header_height = if matches!(style, FrameStyle::FloatingPanel | FrameStyle::SidePanel) { 28.0 } else { 0.0 };
        let padding = if style == FrameStyle::None { 0.0 } else { 18.0 };
        let available_width = 120f64.max(bounds.width - padding * 2.0);
        let available_height = 120f64.max(bounds.height - padding * 2.0);

        let (width, height);
        if canvas.has_width && style == FrameStyle::Sheet {
            width = canvas.preview_width.min(available_width / zoom);
            height = 120f64.max(available_height / zoom);
        } else if style != FrameStyle::None {
            width = device.width;
            height = if device.height > 0.0 { device.height } else { 120f64.max(available_height / zoom) };
        } else {
            width = 120f64.max(bounds.width / zoom);
            height = 120f64.max(bounds.height / zoom);
        }

        let scaled_width = (width * zoom).round();
        let scaled_body = (height * zoom).round();
        let (scaled_height, scaled_header) = if header_height == 0.0 {
            (scaled_body, 0.0)
        } else {
            (((height + header_height) * zoom).round(), (header_height * zoom).round())
        };
        let x = centered(padding, bounds.width - scaled_width);
        let y = if style == FrameStyle::None { 0.0 } else { centered(padding, bounds.height - scaled_height) };
        let corner = Self::corner(style);
        StageLayout {
            stage: Rect::new(x, y, scaled_width, scaled_height),
            header: Rect::new(0.0, 0.0, scaled_width, scaled_header),
            body: Rect::new(0.0, scaled_header, scaled_width, scaled_body),
            body_bounds: Rect::new(0.0, 0.0, scaled_width / zoom, scaled_body / zoom),
            preview: Rect::new(0.0, 0.0, width, height),
            performance: Self::performance_label(canvas.performance_width, bounds),
            inspector: Self::inspector_label(canvas.inspector_width, canvas.target, bounds),
            corner,
            body_corner: if header_height == 0.0 { corner / zoom } else { 0.0 },
        }
    }

    fn corner(style: FrameStyle) -> f64 {
        match style {
            FrameStyle::None => 0.0,
            FrameStyle::Sheet | FrameStyle::SidePanel => 10.0,
            FrameStyle::FloatingPanel => 14.0,
            FrameStyle::Widget => 18.0,
        }
    }

    fn inspector_label(width: f64, target: Rect, bounds: Size) -> Rect {
        let width = (bounds.width - 16.0).min(width);
        let height = 20.0;
        let x = 8f64.max((bounds.width - width - 8.0).min(target.min_x()));
        let above = target.min_y() - height - 6.0;
        let y = if above >= 8.0 { above } else { (bounds.height - height - 8.0).min(target.max_y() + 6.0) };
        Rect::new(pixel(x), pixel(y), pixel(width), height)
    }

    fn performance_label(width: f64, bounds: Size) -> Rect {
        let width = (bounds.width - 16.0).min(width + 16.0);
        Rect::new(8f64.max(bounds.width - width - 10.0), 8.0, width, 22.0)
    }
}
