use loom_vectors::geometry::Transform;
use loom_vectors::table::{self, Entry, MAX_ENTRIES, Scaling, Table, TableIndex, scaling_of_svg};
use loom_vectors::vector::{Clip, Gradient, Limits, Node, Paint, Picture};
use loom_vectors::vector_effect::{VectorEffect, VectorShadow};

fn triangle() -> Picture<'static> {
    let shape = Node { end: 2, verb_count: 4, ..Node::default() };
    Picture {
        width: 24.0,
        height: 24.0,
        view_box: [0.0, 0.0, 24.0, 24.0],
        verbs: vec![0, 1, 1, 4].into(),
        points: [1.0, 2.0, 20.0, 2.0, 10.0, 22.0].into_iter().collect(),
        nodes: vec![Node { is_group: true, end: 2, effect: 0, ..Node::default() }, shape].into(),
        effects: vec![VectorEffect {
            blur: 1.5,
            shadows: vec![VectorShadow { dx: -2.0, dy: 3.0, color: 0x1234_5678, ..VectorShadow::default() }],
            ..VectorEffect::default()
        }]
        .into(),
        ..Picture::default()
    }
}

#[test]
fn a_picture_is_the_same_after_writing_and_reading() {
    let bytes = triangle().encode();
    let picture = Picture::decode(&bytes, &Limits::SKIN_ICON).unwrap();
    assert_eq!(picture, triangle());
    assert_eq!(picture.encode(), bytes);
}

#[test]
fn every_shortened_picture_is_refused() {
    let bytes = triangle().encode();
    for end in 0..bytes.len() {
        assert!(Picture::decode(&bytes[..end], &Limits::APP).is_err(), "{end}");
    }
    let error = Picture::decode(&[&bytes[..], &[0]].concat(), &Limits::APP).unwrap_err();
    assert_eq!(error.to_string(), format!("loom decode error at {}: trailing bytes", bytes.len()));
}

fn rich() -> Picture<'static> {
    let mut picture = triangle();
    picture.transforms = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0].into_iter().collect();
    picture.dashes = [3.0, 2.0].into_iter().collect();
    picture.gradients = vec![Gradient {
        is_radial: true,
        is_user_space: true,
        spread: 2,
        transform: 0,
        coordinates: [1.0, 2.0, 3.0, 4.0, 5.0, 6.0],
        stops: vec![(0.25, 0x1234_5678), (0.75, 0xff)],
    }]
    .into();
    picture.clips = vec![Clip { is_user_space: true, transform: 0, start: 0, end: 1 }].into();
    picture.clip_nodes = vec![Node { end: 1, verb_count: 4, ..Node::default() }].into();
    let shape = &mut picture.nodes.to_mut()[1];
    (shape.transform, shape.clip, shape.dash_count) = (0, 0, 2);
    (shape.fill, shape.stroke) = (Paint::Gradient(0), Paint::Color(0x1122_33ff));
    picture
}

#[test]
fn a_damaged_picture_that_still_opens_is_the_same_after_writing() {
    let bytes = rich().encode();
    assert_eq!(Picture::decode(&bytes, &Limits::APP).unwrap(), rich());
    let mut opened = 0;
    for place in 0..bytes.len() {
        for value in [0, 1, 2, 3, 0x7f, 0x80, 0xff, bytes[place] ^ 1, bytes[place] ^ 0x80] {
            let mut damaged = bytes.clone();
            damaged[place] = value;
            let Ok(picture) = Picture::decode(&damaged, &Limits::UNTRUSTED) else { continue };
            opened += 1;
            let written = picture.encode();
            assert_eq!(Picture::decode(&written, &Limits::UNTRUSTED).unwrap(), picture, "{place} {value}");
        }
    }
    assert!(opened > bytes.len());
}

#[test]
fn numbers_keep_their_bits() {
    let coordinates = [-0.0, 0.125, -2.75, f32::from_bits(1)];
    for count in [1, 33] {
        let points: Vec<f32> = coordinates.iter().copied().cycle().take(4 * count).collect();
        let shape = Node {
            end: 1,
            verb_count: 2 * count as i32,
            transform: 0,
            stroke: Paint::Current,
            dash_count: 3,
            ..Node::default()
        };
        let picture = Picture {
            view_box: [0.0, 0.0, 32.0, 32.0],
            verbs: [vec![0], vec![1; 2 * count - 1]].concat().into(),
            points: points.iter().copied().collect(),
            transforms: [1.0, -0.0, 0.0, 1.0, -3.25, 0.5].into_iter().collect(),
            dashes: [-0.0, 1.5, 2.25].into_iter().collect(),
            nodes: vec![shape].into(),
            ..Picture::default()
        };
        let bytes = picture.encode();
        let read = Picture::decode(&bytes, &Limits::APP).unwrap();
        assert_eq!(read.points.bytes(), picture.points.bytes());
        assert_eq!(read.transforms.bytes(), picture.transforms.bytes());
        assert_eq!(read.dashes.bytes(), picture.dashes.bytes());
        assert_eq!(read.nodes, picture.nodes);
    }
}

#[test]
fn a_picture_that_contradicts_itself_is_refused() {
    let refusal = |change: &dyn Fn(&mut Picture<'static>)| {
        let mut picture = rich();
        change(&mut picture);
        Picture::decode(&picture.encode(), &Limits::APP).unwrap_err().message
    };
    assert_eq!(refusal(&|p| p.points = [0.0, 0.0].into_iter().collect()), "vector: path past its points");
    assert_eq!(refusal(&|p| p.nodes.to_mut()[1].fill = Paint::Gradient(3)), "vector: bad paint reference");
    assert_eq!(refusal(&|p| p.gradients.to_mut()[0].stops.truncate(1)), "vector: bad gradient stops");
    assert_eq!(refusal(&|p| p.gradients.to_mut()[0].coordinates[5] = f32::NAN), "vector: bad gradient");
    assert_eq!(refusal(&|p| p.view_box[3] = f32::NAN), "vector: bad viewBox");
}

#[test]
fn a_transform_is_found_by_its_number() {
    let picture = rich();
    let expected = Transform { a: 1.0, b: 2.0, c: 3.0, d: 4.0, tx: 5.0, ty: 6.0 };
    assert_eq!([0, -1, 1].map(|index| picture.transform(index)), [expected, Transform::IDENTITY, Transform::IDENTITY]);
}

#[test]
fn a_picture_of_one_color_knows_it() {
    let color = |nodes: &[Node]| Picture { nodes: nodes.into(), ..Picture::default() }.solid_color();
    let filled = |fill| Node { fill, ..Node::default() };
    let blue = filled(Paint::Color(0x1122_3380));
    let stroked = |stroke, stroke_width, stroke_opacity| Node { stroke, stroke_width, stroke_opacity, ..blue };
    let red = Paint::Color(0x4455_66ff);
    assert_eq!(color(&[]), Some(0xff));
    assert_eq!(color(&[blue]), Some(0x1122_33ff));
    assert_eq!(color(&[blue, filled(red)]), None);
    assert_eq!(color(&[blue, filled(Paint::Color(0x4455_6600))]), Some(0x1122_33ff));
    assert_eq!(color(&[filled(Paint::Current)]), Some(0xff));
    assert_eq!(color(&[filled(Paint::None)]), Some(0xff));
    assert_eq!(color(&[filled(Paint::Gradient(0))]), None);
    assert_eq!(color(&[stroked(Paint::Color(0x1122_33ff), 1.0, 1.0)]), Some(0x1122_33ff));
    assert_eq!(color(&[stroked(red, 1.0, 1.0)]), None);
    assert_eq!(color(&[stroked(red, 0.0, 1.0)]), Some(0x1122_33ff));
    assert_eq!(color(&[stroked(red, 1.0, 0.0)]), Some(0x1122_33ff));
    assert_eq!(color(&[blue, Node { fill_opacity: 0.0, ..filled(red) }]), Some(0x1122_33ff));
    assert_eq!(color(&[Node { is_group: true, ..filled(red) }, blue]), Some(0x1122_33ff));
}

#[test]
fn limits_of_untrusted_pictures_stay() {
    let mut picture = triangle();
    picture.nodes = (1..=2_001).map(|end| Node { end, ..Node::default() }).collect();
    picture.effects.to_mut().clear();
    assert_eq!(picture.validate(&Limits::APP), Ok(()));
    assert_eq!(picture.validate(&Limits::UNTRUSTED), Err("too many elements"));
}

#[test]
fn a_picture_may_use_all_of_a_limit() {
    let with = |change: &dyn Fn(&mut Picture<'static>)| {
        let mut picture = triangle();
        change(&mut picture);
        picture.validate(&Limits { max_points: 6, ..Limits::APP })
    };
    let shapes = |count| {
        move |picture: &mut Picture<'static>| {
            picture.nodes = (1..=count).map(|end| Node { end, verb_count: 4, ..Node::default() }).collect();
        }
    };
    assert_eq!(with(&shapes(3)), Ok(()));
    assert_eq!(with(&shapes(4)), Err("too many path references"));
    assert_eq!(with(&|picture| picture.align = 9), Ok(()));
    assert_eq!(with(&|picture| picture.align = 10), Err("bad alignment"));
    let stops = |second| {
        move |picture: &mut Picture<'static>| {
            let stops = vec![(0.5, 1), (second, 2)];
            let coordinates = [0.0; 6];
            picture.gradients =
                vec![Gradient { is_radial: false, is_user_space: false, spread: 0, transform: -1, coordinates, stops }]
                    .into();
        }
    };
    assert_eq!(with(&stops(0.5)), Ok(()));
    assert_eq!(with(&stops(0.4)), Err("bad gradient offset"));
}

#[test]
fn a_table_finds_its_pictures_by_name() {
    let picture = triangle().encode();
    let entry = |name, scaling| Entry { name, scaling, picture: &picture };
    let bytes = table::encode(&[entry("small-1.dot", Scaling::Raster), entry("Icon_Check", Scaling::Vector)]).unwrap();
    let table = Table::open(bytes.clone(), Limits::APP).unwrap();
    assert_eq!(table.names(), ["Icon_Check", "small-1.dot"]);
    assert_eq!(table.scaling("small-1.dot"), Some(Scaling::Raster));
    assert_eq!(table.picture("Icon_Check"), Some(triangle()));
    assert_eq!(table.picture("Icon_Missing"), None);
    for end in 0..bytes.len() {
        assert!(Table::open(bytes[..end].into(), Limits::APP).is_err(), "{end}");
    }
    let same = [entry("a", Scaling::Vector), entry("a", Scaling::Vector)];
    assert_eq!(table::encode(&same).unwrap_err(), "duplicate vector name a");
    assert_eq!(table::encode(&[entry("../a", Scaling::Vector)]).unwrap_err(), "bad vector name ../a");
    let long = "x".repeat(129);
    assert!(table::encode(&[entry(&long[1..], Scaling::Vector)]).is_ok());
    assert!(table::encode(&[entry(&long, Scaling::Vector)]).is_err());
}

#[test]
fn scaling_comes_from_the_root_element() {
    for (text, scaling) in [
        (r#"<svg width="4" height="4"></svg>"#, Some(Scaling::Vector)),
        (r#"<svg data-loom-scaling="raster" width="4"></svg>"#, Some(Scaling::Raster)),
        (r#"<svg data-loom-scaling='raster' width="4"></svg>"#, Some(Scaling::Raster)),
        (r#"<svg data-loom-scaling = "raster" width="4"></svg>"#, Some(Scaling::Raster)),
        (r#"<svg data-loom-scaling-extra="raster"></svg>"#, Some(Scaling::Vector)),
        (r#"<svg data-loom-scaling="vector"><g data-loom-scaling="raster"/></svg>"#, Some(Scaling::Vector)),
        (r#"<svg width="4"><g data-loom-scaling="raster"/></svg>"#, Some(Scaling::Vector)),
        (r#"<svg data-loom-scaling = 'bitmap'></svg>"#, None),
        ("<svg data-loom-scaling = 'raster' width=\"4\"></svg>", Some(Scaling::Raster)),
        ("<svg width='a \" b' data-loom-scaling='raster'></svg>", Some(Scaling::Raster)),
        ("<!-- <svg data-loom-scaling=\"raster\"> --> <svg></svg>", Some(Scaling::Vector)),
        ("<svg><g data-loom-scaling=\"raster\"/></svg>", Some(Scaling::Vector)),
        ("<!DOCTYPE svg [[ ]><svg> ]><svg data-loom-scaling=\"raster\"></svg>", Some(Scaling::Raster)),
        ("<svg data-loom-scaling=\"bitmap\"></svg>", None),
        ("<svg data-loom-scaling=\"raster></svg>", None),
    ] {
        assert_eq!(scaling_of_svg(text), scaling, "{text}");
    }
}

#[test]
fn a_table_remembers_pictures_and_refusals() {
    let picture = triangle().encode();
    let broken = [&picture[..], &[0]].concat();
    let names: Vec<_> = (0..1000).map(|number| format!("icon.{number}")).collect();
    let entry = |(place, name)| {
        let picture = if place % 7 == 0 { &broken } else { &picture };
        Entry { name, scaling: Scaling::Vector, picture }
    };
    let entries: Vec<_> = names.iter().map(String::as_str).enumerate().map(entry).collect();
    let table = Table::open(table::encode(&entries).unwrap(), Limits::APP).unwrap();
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                for _ in 0..3 {
                    for (place, name) in names.iter().enumerate() {
                        assert_eq!(table.picture(name), (place % 7 != 0).then(triangle), "{name}");
                    }
                }
            });
        }
    });
}

#[test]
fn a_byte_order_mark_does_not_belong_to_a_name() {
    let picture = triangle().encode();
    let entry = |name| Entry { name, scaling: Scaling::Vector, picture: &picture };
    let mut bytes = table::encode(&[entry("abcd")]).unwrap();
    bytes[9..12].copy_from_slice("\u{feff}".as_bytes());
    let table = Table::open(bytes, Limits::APP).unwrap();
    assert_eq!(table.names(), ["d"]);
    assert!(table.contains("d") && !table.contains("\u{feff}d"));
}

#[test]
fn table_index_handles_empty_max_and_damaged_inputs() {
    let empty = table::encode(&[]).unwrap();
    let index = TableIndex::open(&empty).unwrap();
    assert_eq!(index.len(), 0);
    assert!(index.is_empty());
    assert!(index.names(&empty).is_empty());
    assert!(!index.contains(&empty, "a"));

    let picture = triangle().encode();
    let names: Vec<_> = (0..MAX_ENTRIES).map(|i| format!("i{i:05}")).collect();
    let entries: Vec<_> = names
        .iter()
        .enumerate()
        .map(|(i, name)| Entry {
            name,
            scaling: if i % 2 == 0 { Scaling::Vector } else { Scaling::Raster },
            picture: &picture,
        })
        .collect();
    let full = table::encode(&entries).unwrap();
    let full_index = TableIndex::open(&full).unwrap();
    assert_eq!(full_index.len(), MAX_ENTRIES);
    assert_eq!(full_index.names(&full).len(), MAX_ENTRIES);
    for (i, name) in names.iter().enumerate() {
        let place = full_index.find(&full, name).unwrap();
        let (scaling, start, length) = full_index.entry_span(&full, place).unwrap();
        assert_eq!(scaling, (i % 2) as u8);
        assert_eq!(&full[start as usize..start as usize + length as usize], picture.as_slice());
    }
    assert!(full_index.entry_span(&[], 0).is_none());
    assert!(full_index.find(&[], "i00000").is_none());

    let mut overflow = entries;
    overflow.push(Entry { name: "extra", scaling: Scaling::Vector, picture: &picture });
    assert_eq!(table::encode(&overflow).unwrap_err(), format!("more than {MAX_ENTRIES} vectors"));

    let mut state: u64 = 0x5eed_3954;
    for _ in 0..256 {
        let mut random = vec![0u8; 64];
        for byte in &mut random {
            state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            *byte = (state >> 56) as u8;
        }
        assert!(TableIndex::open(&random).is_err());
    }
}

fn square_picture() -> Vec<u8> {
    let encoded = concat!(
        "000000a0410000a04100000000000000000000a0410000a04105000500010101040800",
        "00000000000000000080400000000000008040000080400000000000008040000000",
        "00000100000000803f0000050001000000ff0000803f00",
    );
    encoded
        .as_bytes()
        .chunks_exact(2)
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect()
}

#[test]
fn each_entry_keeps_its_scaling() {
    let picture = square_picture();
    let bytes = table::encode(&[
        Entry { name: "drawn", scaling: Scaling::Vector, picture: &picture },
        Entry { name: "bitmap", scaling: Scaling::Raster, picture: &picture },
    ])
    .unwrap();
    let table = Table::open(bytes.clone(), Limits::APP).unwrap();
    assert_eq!(table.scaling("drawn"), Some(Scaling::Vector));
    assert_eq!(table.scaling("bitmap"), Some(Scaling::Raster));
    assert_eq!(table.scaling("missing"), None);
    let mut damaged = bytes;
    let flag = 4 + 4 + 1 + "bitmap".len();
    assert_eq!(damaged[flag], Scaling::Raster as u8);
    damaged[flag] = 7;
    assert!(Table::open(damaged, Limits::APP).is_err());
}

#[test]
fn scaling_ignores_svg_text_in_the_prolog() {
    for (source, expected) in [
        (
            r#"<?xml version="1.0"?> <!-- <svg data-loom-scaling="raster"> --> <svg data-loom-scaling="vector"></svg>"#,
            Scaling::Vector,
        ),
        (
            r#"<?xml version="1.0"?> <!-- <svg data-loom-scaling="vector"> --> <svg data-loom-scaling="raster"></svg>"#,
            Scaling::Raster,
        ),
        (r#"<!DOCTYPE svg><!-- <svg data-loom-scaling="raster"> --><svg></svg>"#, Scaling::Vector),
    ] {
        assert_eq!(scaling_of_svg(source), Some(expected), "{source}");
    }
}

#[test]
fn invalid_names_are_refused() {
    let picture = square_picture();
    let entry = |name| Entry { name, scaling: Scaling::Vector, picture: &picture };
    assert_eq!(table::encode(&[entry("a"), entry("a")]).unwrap_err(), "duplicate vector name a");
    assert_eq!(table::encode(&[entry("../a")]).unwrap_err(), "bad vector name ../a");
    let long = "x".repeat(129);
    for name in ["", long.as_str()] {
        assert!(table::encode(&[entry(name)]).is_err(), "{name}");
    }
}

#[test]
fn damaged_tables_are_refused() {
    let picture = square_picture();
    let entry = |name| Entry { name, scaling: Scaling::Vector, picture: &picture };
    let good = table::encode(&[entry("a"), entry("b")]).unwrap();
    let mut oversized = good.clone();
    oversized[4] = 0xff;
    oversized[5] = 0xff;
    for bytes in [[b"LVT0", &good[4..]].concat(), good[..6].to_vec(), oversized] {
        assert!(Table::open(bytes, Limits::APP).is_err());
    }
    for (bytes, expected) in
        [(good[..good.len() - 1].to_vec(), "truncated vector b"), ([good.as_slice(), &[0]].concat(), "trailing bytes")]
    {
        assert_eq!(Table::open(bytes, Limits::APP).err().unwrap(), expected);
    }
}
