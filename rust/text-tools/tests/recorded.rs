use loom_text_tools::{
    Kind, Pairs, Window, clusters, each_run, has_complete_tail, is_space_unit, links, marks, needs_parsing, pairs,
    pairs_in, parse, window,
};
use std::ops::Range;

const SOURCE: &str = "1ffcb43a2f7249b769639fd8a0c8e3db905d98bc 5023 cases, seed 3953\n";

fn recorded() -> Vec<u8> {
    let payload = include_bytes!("recorded.bin").strip_prefix(SOURCE.as_bytes()).expect("the recording of this Swift");
    let (size, compressed) = payload.split_first_chunk().unwrap();
    let size = u32::from_le_bytes(*size) as usize;
    assert!(size <= 8 << 20);
    loom_wire_bytes::inflate_zlib(compressed, size).expect("the recorded answers")
}

fn digits(hex: &str, width: usize) -> impl Iterator<Item = u16> {
    hex.as_bytes().chunks_exact(width).map(|digits| {
        digits.iter().fold(0, |value, &digit| value << 4 | u16::from(digit - if digit < 58 { 48 } else { 87 }))
    })
}

fn units(hex: &str) -> Vec<u16> {
    digits(hex, 4).collect()
}

fn string(hex: &str) -> String {
    String::from_utf8(digits(hex, 2).map(|byte| byte as u8).collect()).unwrap()
}

fn number(text: &str) -> usize {
    text.parse().unwrap()
}

fn ranges(list: &str) -> Vec<Range<usize>> {
    let edges = list.split(',').filter_map(|range| range.split_once('-'));
    edges.map(|(start, end)| number(start)..number(end)).collect()
}

fn hex(text: &str) -> String {
    text.bytes().map(|byte| format!("{byte:02x}")).collect()
}

fn show(range: &Range<usize>) -> String {
    format!("{}-{}", range.start, range.end)
}

fn list<T>(items: &[T], separator: &str, show: impl FnMut(&T) -> String) -> String {
    items.iter().map(show).collect::<Vec<_>>().join(separator)
}

fn show_pairs(pairs: Pairs) -> String {
    let each = |run: &loom_text_tools::Run| (0..run.count).map(|at| (run.old + at, run.new + at)).collect::<Vec<_>>();
    let pairs: Vec<_> = pairs.runs().iter().flat_map(each).collect();
    list(&pairs, ",", |(old, new)| format!("{old}-{new}"))
}

fn answer(line: &str) -> String {
    match line.split(' ').collect::<Vec<_>>()[..] {
        ["links", text] => list(&links(&units(text)), " ", show),
        ["tail", start, end, text] => has_complete_tail(&units(text), number(start)..number(end)).to_string(),
        ["markdown", bold, text] => {
            let (text, bold) = (string(text), bold == "1");
            let found = parse(&text, bold);
            let links = list(&found.links, ",", |link| show(&link.range) + "=" + &hex(&link.target));
            format!("{} {} {} {links}", needs_parsing(&text, bold), hex(&found.text), list(&found.bold, ",", show))
        }
        ["runs", keep, text] => {
            let mut runs = Vec::new();
            each_run(&string(text), keep == "1", |run, target| {
                runs.push(hex(run) + "=" + &target.map_or("-".into(), hex));
            });
            runs.join(",")
        }
        ["spans", code, text] => list(&marks(&units(text), &ranges(code)), ",", |mark| {
            format!("{}:{}:{}:{}", mark.open, mark.close, show(&mark.target), mark.end)
        }),
        ["clusters", start, count, text] => {
            let found = clusters(&units(text), number(start)..number(start) + number(count));
            list(&found, ",", |(range, kind)| {
                let letter = match kind {
                    Kind::Word => "w",
                    Kind::Space => "s",
                    Kind::Mark => "m",
                };
                format!("{}+{}{letter}", range.start, range.len())
            })
        }
        ["window", spaces, old, new] => {
            let found = window(&units(old), &units(new), spaces == "1");
            show(&found.old) + " " + &show(&found.new)
        }
        ["pairs", old, new] => show_pairs(pairs(&units(old), &units(new))),
        ["part", old, new, edges] => {
            let edges: Vec<usize> = edges.split(',').map(number).collect();
            let window = Window { old: edges[0]..edges[1], new: edges[2]..edges[3] };
            show_pairs(pairs_in(&units(old), &units(new), &window))
        }
        ["space", text] => {
            let text = units(text);
            (0..text.len()).map(|at| if is_space_unit(&text, at) { '1' } else { '0' }).collect()
        }
        _ => panic!("{line}"),
    }
}

#[test]
fn every_tool_answers_as_the_last_swift() {
    let recorded = String::from_utf8(recorded()).unwrap();
    let mut count = 0;
    for line in recorded.lines() {
        let (input, expected) = line.split_once('\t').unwrap();
        assert_eq!(answer(input), expected, "{input}");
        count += 1;
    }
    assert_eq!(count, 5023);
}
