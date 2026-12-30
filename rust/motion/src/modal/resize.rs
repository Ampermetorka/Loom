use crate::{Rect, Size};

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Place {
    pub bounds: Size,
    pub current: Rect,
    pub bordered: bool,
    pub sheet: bool,
    pub top: bool,
    pub bottom: bool,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Resize {
    pub content: Size,
    pub container: Rect,
    pub duration: f64,
    pub animates: bool,
    pub moves: bool,
}

pub fn resize(size: Size, animated: bool, opening: bool, place: Place) -> Resize {
    let content = Size { width: size.width.max(2.), height: size.height.max(2.) };
    let border = if place.bordered { 2. } else { 0. };
    let bounds = place.bounds;
    let (mut width, mut height) = (content.width + border, content.height + border);
    if place.sheet {
        (width, height) = (width.min(bounds.width), height.min(bounds.height));
    }
    let x = ((bounds.width - width) / 2.).round();
    let y = match (place.top, place.bottom) {
        (true, _) => 0.,
        (_, true) => bounds.height - height,
        _ => ((bounds.height - height) / 2.).round(),
    };
    let container = Rect::new(x, y, width, height);
    Resize { content, container, duration: 0.2, animates: animated && !opening, moves: container != place.current }
}
