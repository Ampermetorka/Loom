use loom_svg::{Limits, compile};
use std::fmt::Write as _;

#[test]
fn clip_paths_nest_as_deep_as_use() {
    for (limits, most) in [(Limits::APP, 8), (Limits::UNTRUSTED, 4), (Limits::SKIN_ICON, 2)] {
        for count in [most, most + 1, 5_000] {
            if count * 60 >= limits.max_source_bytes {
                continue;
            }
            for on_shape in [false, true] {
                let mut source = String::from("<svg viewBox='0 0 60 60'>");
                for index in 0..count {
                    let next =
                        if index + 1 < count { format!("clip-path='url(#c{})'", index + 1) } else { String::new() };
                    let (clip, shape) = if on_shape { ("", next.as_str()) } else { (next.as_str(), "") };
                    write!(source, "<clipPath id='c{index}' {clip}><rect width='9' height='9' {shape}/></clipPath>")
                        .unwrap();
                }
                source.push_str("<rect width='9' height='9' clip-path='url(#c0)'/></svg>");
                let result = compile(&source, &limits);
                if count == most {
                    let picture = result.unwrap().vector;
                    let clips: Vec<_> = picture.nodes.iter().map(|node| node.clip).collect();
                    assert_eq!(clips, (0..most as i32).collect::<Vec<_>>(), "clip on shape {on_shape}");
                } else {
                    assert_eq!(
                        result.err().unwrap().message,
                        format!("clip paths nested deeper than {most}"),
                        "depth {count}, clip on shape {on_shape}"
                    );
                }
            }
        }
    }
}

#[test]
fn doubling_clip_paths_are_refused() {
    for (limits, levels) in [(Limits::APP, 24), (Limits::UNTRUSTED, 12), (Limits::SKIN_ICON, 8)] {
        let mut source = String::from("<svg viewBox='0 0 60 60'>");
        for index in 0..levels {
            let next = if index == 0 { String::new() } else { format!("clip-path='url(#c{})'", index - 1) };
            write!(source, "<clipPath id='c{index}' {next}><rect width='9' height='9' {next}/></clipPath><rect width='9' height='9' clip-path='url(#c{index})'/>").unwrap();
        }
        source.push_str("</svg>");
        let actual = compile(&source, &limits).err().map(|error| error.message);
        assert_eq!(actual, Some(format!("more than {} clip paths", limits.max_clips)), "levels {levels}");
    }
}
