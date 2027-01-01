use super::{
    Input, Reason,
    frame::Writer,
    input::{list, number, packet},
};
use crate::{LoomBridgeAnswer, bytes, keep};
use loom_runtime::{
    controls::{
        Point,
        popover::{HoverArea, Leaving, Popover, PopoverRequest},
    },
    layout::box_model::Size,
    model::Frame,
};
use std::sync::Mutex;

#[derive(Default)]
pub(super) struct HeldPopover(Mutex<Popover>);

pub(super) fn open() -> LoomBridgeAnswer {
    keep(|_| 0, || Some(HeldPopover::default()))
}

impl HeldPopover {
    pub(super) fn ask(&self, data: &[u8]) -> LoomBridgeAnswer {
        let Ok(mut popover) = self.0.try_lock() else { return Reason::Busy.refused() };
        let mut out = Writer(Vec::new());
        match packet(data, |root| command(&mut popover, list(root)?, &mut out)) {
            Some(()) => bytes(|| Some(out.0)),
            None => Reason::Invalid.refused(),
        }
    }
}

fn numbers<const N: usize>(value: Input<'_>) -> Option<[f64; N]> {
    let values: [Input<'_>; N] = list(value)?.try_into().ok()?;
    let mut found = [0.; N];
    for (found, value) in found.iter_mut().zip(values) {
        *found = number(value).filter(|n| n.is_finite())?;
    }
    Some(found)
}

fn point(value: Input<'_>) -> Option<Point> {
    numbers(value).map(|[x, y]| Point { x, y })
}

fn size(value: Input<'_>) -> Option<Size> {
    numbers(value).map(|[width, height]| Size { width, height })
}

fn area(value: Input<'_>) -> Option<HoverArea> {
    let Input::Record(fields) = value else { return None };
    let field = |name| fields.iter().find(|(known, _)| *known == name).and_then(|&(_, value)| number(value)).filter(|n| n.is_finite());
    Some(HoverArea { margin: field("margin"), top: field("top"), bottom: field("bottom"), delay: field("delay") })
}

fn command(popover: &mut Popover, request: &[Input<'_>], out: &mut Writer) -> Option<()> {
    match *request {
        [
            Input::Text("place"),
            natural,
            height,
            page,
            anchor,
            Input::List(&[Input::Bool(grows_up), Input::Bool(from_top), Input::Bool(ends_at_anchor), Input::Bool(hangs), Input::Bool(is_hovered), Input::Bool(is_static)]),
            inset,
            corner,
            hover,
            pointer,
        ] => {
            let [x, y, width, height_at] = numbers(anchor)?;
            let asked = PopoverRequest {
                size: size(natural)?,
                height: if matches!(height, Input::Null) { None } else { Some(number(height)?) },
                page: size(page)?,
                anchor: Frame { x, y, width, height: height_at },
                inset: point(inset)?,
                corner: number(corner)?,
                area: area(hover),
                pointer: point(pointer)?,
                grows_up,
                from_top,
                ends_at_anchor,
                hangs,
                is_hovered,
                is_static,
            };
            if let Some((frame, corner)) = popover.place(&asked) {
                out.floats(&[frame.x, frame.y, frame.width, frame.height, corner])?;
            }
        }
        [Input::Text("holds"), at, Input::Bool(has_question)] => out.floats(&[f64::from(popover.holds(point(at)?, has_question))])?,
        [Input::Text("pointer"), at, Input::Bool(has_question), Input::Bool(is_busy), now] => match popover.pointer(point(at)?, has_question, is_busy, number(now)?) {
            Leaving::Stays => {}
            Leaving::AsksAfter(delay) => out.floats(&[delay])?,
            Leaving::Closes => out.floats(&[-1.])?,
        },
        [Input::Text("focus"), Input::Bool(is_asked), Input::Bool(has_focus), Input::Bool(is_elsewhere)] => {
            out.floats(&[f64::from(Popover::gives_focus_back(is_asked, has_focus, is_elsewhere))])?;
        }
        _ => return None,
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use crate::{find, free, page::{Output, stage::packet, step}};
    use loom_runtime::session::Input::{self, Bool, Double, Int, List, Null, Record, Text};

    fn told(id: u64, command: &[Input<'_>]) -> Option<Vec<f64>> {
        let answer = step(id, Some(&packet(b"LPS1LPI1", command)), Output::Advance);
        if answer.state != crate::DONE {
            return None;
        }
        let data = if answer.id == 0 { Vec::new() } else { find::<Vec<u8>>(answer.id).unwrap().to_vec() };
        free(answer.id);
        Some(data.chunks(8).map(|n| f64::from_le_bytes(n.try_into().unwrap())).collect())
    }

    #[test]
    fn the_app_asks_where_its_popover_stands_and_when_it_closes() {
        let opened = step(0, Some(&packet(b"LPS1LPI1", &[Text("popover")])), Output::Advance);
        assert_eq!(opened.state, crate::DONE);
        let id = opened.id;
        let hover = [("margin", Int(4)), ("delay", Double(0.5))];
        let place = |height, inset, pointer| {
            told(id, &[
                Text("place"),
                List(&[Int(120), Int(80)]),
                height,
                List(&[Int(400), Int(300)]),
                List(&[Int(100), Int(200), Int(40), Int(20)]),
                List(&[Bool(false), Bool(true), Bool(false), Bool(false), Bool(false), Bool(false)]),
                inset,
                Int(18),
                Record(&hover),
                List(pointer),
            ])
        };
        let zero = List(&[Int(0), Int(0)]);
        assert_eq!(place(Null, zero, &[Int(0), Int(0)]), Some(vec![]));
        assert_eq!(place(Null, zero, &[Int(110), Int(210)]), Some(vec![107., 113., 120., 80., 18.]));
        assert_eq!(place(Int(30), zero, &[Int(0), Int(0)]), Some(vec![107., 163., 120., 30., 15.]));
        assert_eq!(place(Null, Null, &[Int(0), Int(0)]), None);
        let at = |x, y| [Int(x), Int(y)];
        assert_eq!(told(id, &[Text("holds"), List(&at(110, 160)), Bool(false)]), Some(vec![1.]));
        assert_eq!(told(id, &[Text("holds"), List(&at(10, 10)), Bool(true)]), Some(vec![0.]));
        let pointer = |now, busy| told(id, &[Text("pointer"), List(&at(10, 10)), Bool(false), Bool(busy), Double(now)]);
        assert_eq!(pointer(1., false), Some(vec![0.5]));
        assert_eq!(pointer(1.2, false), Some(vec![]));
        assert_eq!(pointer(1.6, true), Some(vec![0.5]));
        assert_eq!(pointer(2.2, false), Some(vec![-1.]));
        assert_eq!(told(id, &[Text("focus"), Bool(true), Bool(false), Bool(true)]), Some(vec![0.]));
        assert_eq!(told(id, &[Text("focus"), Bool(true), Bool(true), Bool(true)]), Some(vec![1.]));
        assert_eq!(told(id, &[Text("sideways")]), None);
        free(id);
        assert_eq!(told(id, &[Text("holds"), List(&at(0, 0)), Bool(false)]), None);
    }
}
