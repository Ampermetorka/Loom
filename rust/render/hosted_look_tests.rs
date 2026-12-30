use super::{
    lists::{Act, known},
    stills::{alike, still},
    *,
};

const PAGE: [f64; 2] = [400., 300.];

fn host() -> [Vec<u8>; 4] {
    [num(0.), num(0.), int(0), flag(true)]
}

#[test]
fn a_sample_picture_shows_views_at_rest_and_not_their_first_frame() {
    const SAMPLE: i64 = 256;
    let source = r##"
        VStack(spacing: 0) {
            Rect().frame(width: 200, height: 40).background("#204060").keyframes(opacity: [0, 1], duration: 1)
            Rect().frame(width: 200, height: 40).background("#ff8000").keyframes(opacity: [0, 1], duration: 1, repeat: true)
        }.frame(width: 400, height: 300, alignment: .top)
    "##;
    let _guard = exclusive();
    let [at_rest, first] = [SAMPLE, 0].map(|sample| {
        let mut page = still(source, PAGE, &[]);
        (page.scale, page.flags) = (1., page.flags | sample);
        pixels(&play(page, vec![]).1)
    });
    let known = known("RustHostedLooksTests.testASamplePictureOfARustPageShowsViewsAtRestAndNotTheirFirstFrame");
    assert!(at_rest == pixels(&known[0].picture));
    assert!(at_rest != first);
}

fn pull(page: &mut Page, y: f64) {
    page.point([50., y], &[int(6), num(50.), num(y), num(3.)]);
}

fn cancel(page: &mut Page) {
    page.input(&host(), &[list(&[int(7)])]);
}

fn press_again(page: &mut Page) {
    page.act(Act::PressAt([50., 15.]));
    cancel(page);
    page.act(Act::PressAt([50., 45.]));
    pull(page, 15.);
    page.up([50., 15.]);
}

fn escape(page: &mut Page) {
    cancel(page);
    page.input(&host(), &[list(&[int(4), text("escape"), flag(false)])]);
}

#[test]
fn a_row_is_dragged_once() {
    let source = r##"
        state rows = ["#d94a4a", "#4a90d9", "#3fa35b"]
        state log = ""
        func moved(l, from, to) {
            let rest = slice(l, 0, from) + slice(l, from + 1, count(l))
            return slice(rest, 0, to) + [l[from]] + slice(rest, to, count(rest))
        }
        VStack(spacing: 0) {
            for c in rows key c { ZStack { }.frame(width: 200, height: 30).background(c) }.onMove { rows = moved(rows, from, to); log = log + "\(from)>\(to) " }
            Text(log).frame(height: 20)
        }.frame(width: 200, height: 110)
    "##;
    let ends: [(&str, fn(&mut Page)); 4] = [("1>0 ", press_again), ("0>2 ", |page| page.up([50., 67.5])), ("", escape), ("", cancel)];
    let _guard = exclusive();
    let mut known = known("RustHostedLooksTests.testARowOfAHostedPageIsDraggedOnceAsInSwift").into_iter();
    for (moves, end) in ends {
        let mut shown = Vec::new();
        for last in [2, 8, 20, 22, 26].into_iter().chain(30..=50).chain([60]) {
            let mut page = Page::open(source, [200., 110.]);
            (page.flags, page.next) = (SHARP, 0.);
            let steps = (0..last).map(|step| {
                Box::new(move |page: &mut Page| {
                    page.next = f64::from(step + 1) / 60.;
                    page.now = page.next;
                    match step {
                        1 => page.act(Act::PressAt([50., 15.])),
                        2..=16 => pull(page, 15. + f64::from(step - 1) * 3.5),
                        20 => end(page),
                        _ => (),
                    }
                }) as Step
            });
            let (page, _, picture) = film(page, steps.collect());
            alike(&format!("{moves:?} {last}"), &picture, &known.next().unwrap().picture, 0);
            if !shown.contains(&picture) {
                shown.push(picture);
            }
            if last == 60 {
                assert_eq!(page.value("log"), text(moves));
            }
        }
        assert!(shown.len() > if moves.is_empty() { 2 } else { 4 });
    }
    assert!(known.next().is_none());
}
