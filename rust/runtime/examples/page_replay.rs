#![forbid(unsafe_code)]
#[allow(dead_code)]
#[path = "page_layout.rs"]
mod page_layout;
#[path = "support/display_rows.rs"]
mod display_rows;
#[allow(dead_code)]
#[path = "../../runtime-proof/session.rs"]
mod proof;

use loom_runtime::display::Theme;
use loom_runtime::layout::box_model::Size;
use loom_runtime::layout::page::PageLayout;
use loom_runtime::session::Session;
use std::collections::BTreeMap;
use std::io::Read;

#[derive(Default, Debug, PartialEq)]
struct Row {
    kind: String,
    node: String,
    frame: String,
    scroll: String,
}

type Step = (Rows, display_rows::Shown, display_rows::Shown);
type Rows = BTreeMap<String, Row>;

fn bits(v: f64) -> String {
    format!("d{:016x}", v.to_bits())
}

fn numbers(values: &[f64]) -> String {
    let all: Vec<String> = values.iter().map(|&v| bits(v)).collect();
    format!("[{}]", all.join(","))
}

fn number(text: &str) -> f64 {
    u64::from_str_radix(text.trim_start_matches('d'), 16).map_or(0.0, f64::from_bits)
}

fn shown(list: &str) -> String {
    let all: Vec<String> =
        list.trim_matches(['[', ']']).split(',').map(|n| number(n).to_string()).collect();
    all.join(" ")
}

fn transcript(text: &str) -> Vec<Step> {
    let mut steps: Vec<Step> = Vec::new();
    for line in text.lines() {
        let fields: Vec<&str> = line.split('\t').collect();
        let [step, path, property, payload] = fields[..] else { continue };
        let Ok(step) = step.parse::<usize>() else { continue };
        if steps.len() <= step {
            steps.resize_with(step + 1, Default::default);
        }
        if !path.starts_with('@') {
            continue;
        }
        if property.starts_with("display.") || property.starts_with("paint.") {
            steps[step].1.push([path, property, payload].map(str::to_owned));
            continue;
        }
        if property.starts_with("access.") {
            steps[step].2.push([path, property, payload].map(str::to_owned));
            continue;
        }
        let field = match property {
            "kind" | "node" | "frame" | "scroll" => property,
            _ => continue,
        };
        let row = steps[step].0.entry(path.to_owned()).or_default();
        *match field {
            "kind" => &mut row.kind,
            "node" => &mut row.node,
            "frame" => &mut row.frame,
            _ => &mut row.scroll,
        } = payload.to_owned();
    }
    steps
}

fn plain(kind: &str) -> String {
    const LETTERS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let (mut out, mut store, mut held) = (String::new(), 0u32, 0);
    for b in kind.trim_start_matches('s').bytes().filter(|&b| b != b'=') {
        store = store << 6 | LETTERS.iter().position(|&l| l == b).unwrap_or(0) as u32;
        held += 6;
        if held >= 8 {
            held -= 8;
            out.push((store >> held) as u8 as char);
            store &= (1 << held) - 1;
        }
    }
    out.to_lowercase()
}

fn own(page: &PageLayout, session: &Session<'_>, e: u32, path: String, rows: &mut Rows) {
    let node = page.layout.n(e);
    let f = node.frame;
    let (offset, content) = (page.layout.offset(e), page.layout.content(e));
    let instance = page.instance(e).unwrap() as usize;
    for (i, &child) in page.layout.children(e).iter().enumerate() {
        own(page, session, child, format!("{path}.{i}"), rows);
    }
    rows.insert(
        path,
        Row {
            kind: format!("{:?}", node.kind).to_lowercase(),
            node: format!("i{}", session.instances()[instance].node.0),
            frame: numbers(&[f.x, f.y, f.width, f.height]),
            scroll: numbers(&[offset.x, offset.y, content.width, content.height]),
        },
    );
}

fn first_scrollable(page: &PageLayout, e: u32, x: f64, y: f64, view: Size) -> Option<u32> {
    use loom_runtime::layout::style::flag;
    use loom_runtime::layout::tree::Kind;
    let node = page.layout.n(e);
    if page.layout.style(e).has(flag::HIDDEN) {
        return None;
    }
    let (x, y) = (x + node.frame.x, y + node.frame.y);
    let furthest = match node.kind {
        Kind::Scroll => page.layout.max_offset(e),
        Kind::HScroll => page.layout.content(e).width - node.frame.width,
        _ => 0.0,
    };
    let shown = x < view.width
        && y < view.height
        && x + node.frame.width > 0.0
        && y + node.frame.height > 0.0;
    if furthest > 0.0 && shown {
        return Some(e);
    }
    let offset = page.layout.offset(e);
    let children = page.layout.children(e).iter();
    children
        .copied()
        .find_map(|child| first_scrollable(page, child, x - offset.x, y - offset.y, view))
}

fn difference(want: &Rows, got: &Rows) -> Option<String> {
    let mut paths: Vec<&String> = want.keys().chain(got.keys()).collect();
    paths.sort();
    paths.dedup();
    let mut found = paths.into_iter().filter_map(|path| {
        let (Some(w), Some(g)) = (want.get(path), got.get(path)) else {
            let side = if want.contains_key(path) { "swift" } else { "rust" };
            return Some(format!("{path} only in {side}"));
        };
        let kind = plain(&w.kind);
        if kind != g.kind || w.node != g.node {
            return Some(format!("{path} {kind} {} against {} {}", w.node, g.kind, g.node));
        }
        let sides = [("frame", &w.frame, &g.frame), ("scroll", &w.scroll, &g.scroll)];
        sides.into_iter().find(|(_, w, g)| w != g).map(|(what, w, g)| {
            format!("{path} {kind} {what} {} against {}", shown(w), shown(g))
        })
    });
    let first = found.next();
    if first.is_some() && std::env::var_os("EVERY").is_some() {
        found.for_each(|text| eprintln!("{text}"));
        eprintln!("--");
    }
    first
}

fn fresh(mirrored: bool) -> PageLayout {
    let mut page = PageLayout::default();
    page.layout.scale = 2.0;
    page.row_keep = Some(4.0);
    page.layout.right_to_left = mirrored;
    page
}

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let (bundle, record, words) = match &arguments[..] {
        [bundle, record] => (bundle, record, String::new()),
        [bundle, record, strings] => (bundle, record, std::fs::read_to_string(strings).unwrap()),
        _ => {
            eprintln!("page_replay BUNDLE TRANSCRIPT [STRINGS] < CORE");
            std::process::exit(2);
        }
    };
    let words: Vec<&str> = words.split_terminator('\0').collect();
    let strings: Vec<_> = words.as_chunks::<2>().0.iter().map(|&[key, text]| (key, text)).collect();
    let bytes = std::fs::read(format!("{bundle}/page.loomb")).unwrap();
    let steps = transcript(&String::from_utf8(std::fs::read(record).unwrap()).unwrap());
    let mut input = Vec::new();
    std::io::stdin().lock().read_to_end(&mut input).unwrap();
    let mut rest = &input[..];
    let mirrored = std::fs::read_to_string(format!("{bundle}/directions")).unwrap_or_default();
    let mut mirrored = mirrored.lines().map(|line| line == "rtl");
    let mut session = None;
    let mut mirror = false;
    let mut page = PageLayout::default();
    let (mut same, mut elements, mut index) = (0, 0, 0);
    let (mut blocked, mut given) = (0, 0);
    let mut refused: Option<String> = None;
    let mut stopped: Option<String> = None;
    let mut first: Option<String> = None;
    let (mut drawn, mut undrawn) = (0, None);
    let (mut spoken, mut unspoken) = (0, None);
    let mut display = loom_runtime::display::Display::default();
    while let Some((length, tail)) = rest.split_first_chunk::<4>() {
        let (frame, tail) = tail.split_at(u32::from_le_bytes(*length) as usize);
        rest = tail;
        let opens = frame.get(5..9) == Some(b"open");
        if opens {
            mirror = mirrored.next().unwrap_or(false);
            page = fresh(mirror);
        }
        let (want, want_shown, want_spoken) = &steps[index];
        let sides: Vec<f64> = want.get("@0").map_or(vec![0.0; 4], |root| {
            root.frame.trim_matches(['[', ']']).split(',').map(number).collect()
        });
        let viewport = Size { width: sides[2] + 2.0 * sides[0], height: sides[3] + 2.0 * sides[1] };
        let scrolls = frame.get(5..).is_some_and(|f| f.starts_with(b"scrollIfPresent"));
        if scrolls && session.is_some() {
            let target = first_scrollable(&page, page.root(), 0.0, 0.0, viewport);
            if let Some(target) = target {
                page.scroll_by(target, 240.0);
            }
        }
        let mut laid = Ok(());
        let step = proof::step_with(&mut session, &bytes, frame, &strings, scrolls, |session| {
            for _ in 0..1 + opens as usize {
                if laid.is_ok() {
                    laid = page
                        .show(session, &mut page_layout::Cells, viewport)
                        .map_err(|e| format!("{e:?}"));
                }
            }
            Ok(())
        });
        let handed = step != Ok(true);
        if handed {
            if let Err(error) = step {
                stopped.get_or_insert(match &laid {
                    Ok(()) => error,
                    Err(cause) => format!("layout: {cause}"),
                });
            }
            laid = Ok(());
            if opens || session.is_none() {
                page = fresh(mirror);
            }
            if let Err(error) = proof::give(&mut session, &bytes, frame, &strings) {
                refused.get_or_insert(error);
                blocked += 1;
                index += 1;
                session = None;
                continue;
            }
            given += 1;
            for _ in 0..1 + opens as usize {
                if laid.is_ok() {
                    laid = page
                        .show(session.as_mut().unwrap(), &mut page_layout::Cells, viewport)
                        .map_err(|e| format!("{e:?}"));
                }
            }
        }
        let open = session.as_ref().unwrap();
        let outcome = laid.and_then(|()| {
            let mut got = Rows::new();
            own(&page, open, page.root(), "@0".to_owned(), &mut got);
            match difference(want, &got) {
                Some(text) => Err(text),
                None => Ok(got.len()),
            }
        });
        match outcome {
            Ok(count) => {
                same += 1;
                elements += count;
                let mut compare = |page: &mut PageLayout| {
                    let host = &mut page_layout::Cells;
                    let got = display_rows::rows(page, open, viewport, &mut display, host);
                    display_rows::difference(want_shown, &got)
                };
                let mut found = compare(&mut page);
                if opens && found.is_some() {
                    page.wear(Theme::standard(true), open).unwrap();
                    if compare(&mut page).is_none() {
                        found = None;
                    } else {
                        page.wear(Theme::standard(false), open).unwrap();
                    }
                }
                match display_rows::difference(want_spoken, &display_rows::spoken(&mut page, open)) {
                    None => spoken += 1,
                    Some(text) => {
                        unspoken.get_or_insert_with(|| format!("step {index}: {text}"));
                    }
                }
                match found {
                    None => drawn += 1,
                    Some(text) => {
                        undrawn.get_or_insert_with(|| format!("step {index}: {text}"));
                    }
                }
            }
            Err(error) => {
                let how = if handed { " given" } else { "" };
                first.get_or_insert_with(|| format!("step {index}{how}: {error}"));
            }
        }
        index += 1;
    }
    let all = index > 0 && same == index && index == steps.len();
    println!(
        "{}\t{same}/{}\t{blocked}\t{elements}\t{}\t{}\t{drawn}\t{}\t{spoken}\t{}\t{given}\t{}",
        if all {
            "same"
        } else if first.is_none() {
            "blocked"
        } else {
            "differs"
        },
        steps.len(),
        first.unwrap_or_default(),
        stopped.unwrap_or_default(),
        undrawn.unwrap_or_default(),
        unspoken.unwrap_or_default(),
        refused.unwrap_or_default()
    );
    std::process::exit(!all as i32);
}
