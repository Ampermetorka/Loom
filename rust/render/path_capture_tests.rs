use super::*;

#[test]
fn text_path_variants_change_the_pixels_and_travel_matches_an_offset() {
    let _guard = media::tests::exclusive();
    crate::desktop::text::tests::install_bundled();
    let source = |arguments: &str| format!(r#"ZStack {{ Text("Along the edge").font(size: 14).frame(width: 140, height: 100){arguments} }}.frame(width: 200, height: 160)"#);
    for dark in [false, true] {
        let surface = PageSurface { viewport: Size { width: 200., height: 160. }, dark, ..Default::default() };
        let shot = |source: &str, times: &[f64]| {
            let bytes = scroll_document(source);
            let surface = PageSurface { now: times[0], ..surface };
            let mut capture = Capture::open_on(200., 160., 1., Some(if dark { 0x111111ff } else { 0xffffffff })).unwrap();
            let mut measure = DesktopMeasurer::new(1.);
            let mut page = Page::open_bytes(&bytes, Trust::App, &[], &[], surface, &mut measure).unwrap();
            let mut native = NativePage::default();
            for &now in times {
                let snapshot = page.step(&[], &[], PageSurface { now, ..surface }, &mut measure).unwrap();
                let scene = native.proof_scene(&snapshot).unwrap();
                capture.render(scene.revision(), Input::Runtime(scene.frame())).unwrap();
            }
            capture.expose().unwrap()
        };
        let mut seen = std::collections::HashSet::new();
        seen.insert(shot(&source(""), &[0.]).into_raw());
        for argument in [
            "radius: 20", "radius: 50", "radius: 20, offset: 30", "radius: 20, inset: 12",
            r#"radius: 20, anchor: "center""#, "radius: 20, tracking: 3", "radius: 20, repeat: 2",
            "radius: 20, rect: [10, 10, 100, 70]",
        ] {
            assert!(seen.insert(shot(&source(&format!(".alongPath({argument})")), &[0.]).into_raw()), "{argument} dark={dark}");
        }
        let moving = shot(&source(".alongPath(radius: 20, speed: 40)"), &[1., 1.5]);
        let offset = shot(&source(".alongPath(radius: 20, offset: 20)"), &[0.]);
        assert!(moving == offset);
        let label = r#"Text { Span("Plain "); Span("filled").background(.red) }.frame(width: 140, height: 100)"#;
        assert!(shot(&format!("{label}.alongPath(radius: 20)"), &[0.]) == shot(label, &[0.]));
    }
}

#[test]
fn text_path_keeps_the_shaped_clusters_and_repeats_each_line_in_order() {
    use crate::desktop::text;
    use icu_segmenter::GraphemeClusterSegmenter;
    use loom_render::text_path::{Letter, TextPath, layouts};
    let _guard = media::tests::exclusive();
    text::tests::install_bundled();
    let surface = PageSurface { viewport: Size { width: 200., height: 160. }, ..Default::default() };
    let show = |value: &str, copies: usize| {
        let source = |suffix: &str| format!(r#"ZStack {{ Text("{value}").font(size: 14).frame(width: 140, height: 100){suffix} }}.frame(width: 200, height: 160)"#);
        let query = |suffix: &str, read: &mut dyn FnMut(loom_render::page_text::TextLayer<'_>, [f64; 2])| {
            let bytes = scroll_document(&source(suffix));
            let mut measure = DesktopMeasurer::new(1.);
            let mut page = Page::open_bytes(&bytes, Trust::App, &[], &[], surface, &mut measure).unwrap();
            let snapshot = page.step(&[], &[], surface, &mut measure).unwrap();
            assert!(!snapshot.moves_on, "{value}");
            let mut native = NativePage::default();
            let scene = native.proof_scene(&snapshot).unwrap();
            let frame = scene.frame();
            let layer = frame.display.layers.iter().enumerate().find_map(|(i, layer)| {
                frame.display.ops(i).iter().any(|op| matches!(op, loom_render::runtime::Op::Text { .. })).then_some(layer)
            }).unwrap();
            read(frame.resources.text_layer(layer).unwrap().unwrap(), [layer.frame.x, layer.frame.y]);
        };
        let mut widths = Vec::new();
        let mut starts = Vec::new();
        let mut letters = Vec::new();
        let plain = value.replace(r"\n", "\n");
        query("", &mut |row, _| {
            for (index, line) in row.lines.iter().enumerate() {
                starts.push(widths.iter().sum::<f64>());
                widths.push(f64::from(text::loom_text_line_width(line.block, line.line)));
                let range = text::line_bytes(line.block, line.line);
                let mut start = range.start;
                for end in GraphemeClusterSegmenter::new().segment_str(&plain[range.clone()]).skip(1) {
                    let end = range.start + end;
                    let extent = text::loom_text_extent(line.block, line.line, start as u32, end as u32);
                    letters.push(Letter {
                        line: index,
                        start,
                        left: f64::from(extent.left),
                        right: f64::from(extent.right),
                        origin: [f64::from(line.x), f64::from(line.baseline)],
                        is_drawn: !plain[start..end].trim().is_empty(),
                    });
                    start = end;
                }
            }
        });
        let path = TextPath { rect: None, radius: 20., offset: 0., speed: 0., inset: 0., is_centered: false, copies, tracking: 0. };
        let records = layouts(&path, &Default::default(), &starts, &letters);
        let place = path.places([140., 100.], 0.);
        query(&format!(".alongPath(radius: 20, repeat: {copies})"), &mut |row, origin| {
            assert_eq!(row.lines.len(), row.turns.len(), "{value}");
            assert_eq!(row.turns.len(), records.len(), "{value}");
            for (turn, &(glyph, copy, center, distance)) in row.turns.iter().zip(&records) {
                let letter = &letters[glyph];
                let advance = (letter.left + letter.right) / 2.;
                assert!((distance - starts[letter.line] - advance).abs() < 0.001, "{value}: {distance}");
                assert!((turn.origin[0] + advance - center[0]).abs() < 0.001 && (turn.origin[1] - center[1]).abs() < 0.001,
                    "{value}: glyph {glyph}, origin {:?}, center {center:?}", turn.origin);
                let (x, y) = turn.turn.apply(turn.origin[0] + advance, turn.origin[1]);
                let point = place(distance, copy).point;
                assert!((x - origin[0] - point[0]).abs() < 0.001 && (y - origin[1] - point[1]).abs() < 0.001,
                    "{value}: glyph {glyph}, copy {copy}, ({x}, {y}), frame {origin:?}, point {point:?}");
            }
        });
        (widths, records)
    };
    for (value, count) in [("AVATAR", 6), ("مرحبا", 5), ("A👩‍👧e\u{301}B", 4), ("AB שלום", 6)] {
        let (widths, points) = show(value, 1);
        assert_eq!(points.len(), count, "{value}");
        let mut distances: Vec<_> = points.iter().map(|point| point.3).collect();
        distances.sort_by(f64::total_cmp);
        assert!(distances[0] > 0. && distances[count - 1] < widths[0], "{value}: {points:?} {widths:?}");
    }
    let (_, copies) = show("Loop", 3);
    assert_eq!(copies.len(), 12);
    assert_eq!(copies.iter().map(|point| point.1).collect::<Vec<_>>(), [0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2]);
    assert!(copies.chunks_exact(4).all(|group| group.windows(2).all(|pair| pair[0].3 < pair[1].3)));
    let (_, wrapped) = show(r"One\nTwo", 1);
    assert_eq!(wrapped.len(), 6);
    assert!(wrapped.windows(2).all(|pair| pair[0].3 <= pair[1].3));
}
