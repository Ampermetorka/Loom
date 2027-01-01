use super::{Cap, Join, with_layer};
use loom_render::{
    context::{
        bitmap::decode_path,
        codec::{Reader, Writer},
    },
    picture_layer::{
        Element,
        context::{Command, Mode, Shape, Source},
    },
};

fn color(reader: &mut Reader<'_>) -> Option<[f32; 4]> {
    let [b, g, r, a] = reader.color_f64()?;
    Some(loom_pixels::premultiplied([b as f32, g as f32, r as f32, a as f32]))
}

fn path_ok(elements: &[Element]) -> bool {
    elements.iter().all(|e| match *e {
        Element::Move(p) | Element::Line(p) => p[0].is_finite() && p[1].is_finite(),
        Element::Curve(a, b, c) => [a, b, c].into_iter().flatten().all(f64::is_finite),
        Element::Close => true,
    })
}

pub(crate) fn batch(reader: &mut Reader<'_>) -> Option<Vec<u8>> {
    let id = reader.u64()?;
    let count = reader.u32()? as usize;
    if count > reader.remaining() {
        return None;
    }
    with_layer(id, |stack| {
        let layer = stack.last_mut()?;
        for _ in 0..count {
            match reader.u8()? {
                0 => layer.paint(Command::Save),
                1 => layer.paint(Command::Restore),
                2 => layer.paint(Command::Concat(reader.affine()?)),
                3 => layer.paint(Command::Fill(color(reader)?)),
                4 => layer.paint(Command::Stroke(color(reader)?)),
                5 => layer.paint(Command::Width(reader.f64()?)),
                6 => layer.paint(Command::End(match reader.u8()? {
                    0 => Cap::Butt,
                    1 => Cap::Round,
                    2 => Cap::Square,
                    _ => return None,
                })),
                7 => layer.paint(Command::Corner(match reader.u8()? {
                    0 => Join::Miter,
                    1 => Join::Round,
                    2 => Join::Bevel,
                    _ => return None,
                })),
                8 => {
                    let n = reader.u32()? as usize;
                    if n > reader.remaining() / 8 {
                        return None;
                    }
                    let mut dash = Vec::with_capacity(n.min(64));
                    for _ in 0..n {
                        dash.push(reader.f64()?);
                    }
                    layer.paint(Command::Dash(&dash));
                }
                9 => {
                    let mode = match reader.u8()? {
                        0 => Mode::Clip,
                        1 => Mode::Fill,
                        2 => Mode::Stroke(reader.f64()?),
                        _ => return None,
                    };
                    let path;
                    let shape = match reader.u8()? {
                        0 => Shape::Rect(reader.frame()?),
                        1 => Shape::Ellipse(reader.frame()?),
                        2 => {
                            path = decode_path(reader)?;
                            if !path_ok(&path) {
                                return None;
                            }
                            Shape::Path(&path)
                        }
                        _ => return None,
                    };
                    layer.paint(Command::Draw(mode, shape));
                }
                10 => {
                    let source = match reader.u8()? {
                        0 => Source::Mask,
                        1 => Source::Text,
                        2 => Source::Image,
                        _ => return None,
                    };
                    let frame = reader.frame()?;
                    let width = reader.u32()? as usize;
                    let height = reader.u32()? as usize;
                    let stride = reader.u32()? as usize;
                    let pixels = reader.bytes_vec()?;
                    let image = loom_pixels::Image::new(pixels, width, height, stride)?;
                    layer.paint(Command::Image(image, frame, source));
                }
                _ => return None,
            }
        }
        if reader.remaining() != 0 {
            return None;
        }
        let (frame, scale) = layer.ink_bounds();
        let mut out = Writer::with_capacity(40);
        out.frame(frame);
        out.f64(scale);
        Some(out.into_bytes())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::picture_layer::{Rect, open, read};
    use loom_render::{Frame, geometry::Affine};

    #[test]
    fn batch_paints_and_reports_bounds() {
        let canvas = open(Rect { x: 0., y: 0., width: 6., height: 4. }, None).unwrap();
        let id = canvas.answer.id;
        let mut w = Writer::new();
        w.u64(id);
        w.u32(6);
        w.u8(3);
        for v in [0., 0., 1., 1.] { w.f64(v); }
        w.u8(0);
        w.u8(2);
        w.affine(Affine { a: 2., d: 2., tx: 2., ..Affine::IDENTITY });
        w.u8(9);
        w.u8(0);
        w.u8(0);
        w.frame(Frame { x: 0., y: 0., width: 1., height: 2. });
        w.u8(3);
        for v in [1., 0., 0., 1.] { w.f64(v); }
        w.u8(9);
        w.u8(1);
        w.u8(0);
        w.frame(Frame { x: 0., y: 0., width: 6., height: 4. });
        let reply = batch(&mut Reader::new(&w.into_bytes())).unwrap();
        let mut r = Reader::new(&reply);
        let bounds = r.frame().unwrap();
        let scale = r.f64().unwrap();
        assert_eq!((bounds.x, bounds.y, bounds.width, bounds.height, scale), (0., 0., 1., 2., 2.));

        let mut restore = Writer::new();
        restore.u64(id);
        restore.u32(2);
        restore.u8(1);
        restore.u8(9);
        restore.u8(1);
        restore.u8(0);
        restore.frame(Frame { x: 1., y: 0., width: 1., height: 4. });
        let reply2 = batch(&mut Reader::new(&restore.into_bytes())).unwrap();
        let mut r2 = Reader::new(&reply2);
        let bounds2 = r2.frame().unwrap();
        assert_eq!((bounds2.width, bounds2.height, r2.f64().unwrap()), (6., 4., 1.));

        let mut bytes = [0u8; 96];
        assert!(read(id, |b| crate::read(b, &mut bytes)));
        assert_eq!(&bytes[4..16], &[0, 0, 255, 255, 255, 0, 0, 255, 255, 0, 0, 255]);
        assert!(batch(&mut Reader::new(&[0; 4])).is_none());
        assert!(crate::free(id));
    }
}
