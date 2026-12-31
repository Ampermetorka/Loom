use loom_tiled_import::{parse, parse_with_resources};
use std::collections::{BTreeMap, HashMap};

fn shapes(object: &str, properties: &str, tile: usize) -> Result<Vec<Vec<[f32; 2]>>, String> {
    let source = format!(
        r#"{{"width":1,"height":1,"tilewidth":{tile},"tileheight":{tile},"tilesets":[{{"firstgid":1,"tilecount":1,"tiles":[
  {{"id":0,{properties}"objectgroup":{{"objects":[{object}]}}}}]}}]}}"#
    );
    let mut map = parse(source.as_bytes())?;
    Ok(map.tilesets.remove(0).tiles.remove(&0).unwrap().shapes)
}

fn unique_points(points: impl IntoIterator<Item = [f32; 2]>) -> Vec<[f32; 2]> {
    let mut unique = Vec::new();
    for point in points {
        if !unique.contains(&point) {
            unique.push(point);
        }
    }
    unique
}

#[test]
fn an_ellipse_leaves_the_corners_of_its_box_open() {
    let concave = r#""properties":[{"name":"preserveConcavity","type":"bool","value":true}],"#;
    for properties in ["", concave] {
        let polygons = shapes(
            r#"{"x":0,"y":4,"width":16,"height":8,"ellipse":true}"#,
            properties,
            16,
        )
        .unwrap();
        assert_eq!(polygons.len(), 1);
        let points = &polygons[0];
        assert_eq!(points.len(), 8);
        for (value, expected) in [
            (points.iter().map(|p| p[0]).reduce(f32::min).unwrap(), 0.0),
            (points.iter().map(|p| p[0]).reduce(f32::max).unwrap(), 1.0),
            (points.iter().map(|p| p[1]).reduce(f32::min).unwrap(), 0.25),
            (points.iter().map(|p| p[1]).reduce(f32::max).unwrap(), 0.75),
        ] {
            assert!((value - expected).abs() <= 1e-5, "{value} != {expected}");
        }
        for &[x, y] in points {
            assert!((((x - 0.5) / 0.5).hypot((y - 0.5) / 0.25) - 1.0).abs() <= 1e-4);
        }
    }
}

#[test]
fn an_ellipse_across_the_tile_edge_keeps_only_its_part_inside() {
    let polygons = shapes(
        r#"{"x":-15,"y":0,"width":16,"height":16,"ellipse":true}"#,
        "",
        16,
    )
    .unwrap();
    let points = polygons.first().unwrap();
    assert!(points.len() >= 3);
    for &[x, y] in points {
        assert!(x >= 0.0);
        assert!((x + 0.4375).hypot(y - 0.5) <= 0.5001);
    }
}

#[test]
fn an_ellipse_cut_by_the_tile_keeps_its_whole_inside() {
    let object = r#"{"x":-3,"y":0,"width":64,"height":64,"ellipse":true}"#;
    let polygons = shapes(object, "", 64).unwrap();
    assert_eq!(polygons.len(), 2);
    assert!(polygons.iter().all(|points| points.len() <= 8));
    let points = unique_points(polygons.into_iter().flatten());
    assert_eq!(points.len(), 9);
    assert_eq!(points.iter().filter(|p| p[0] == 0.0).count(), 2);
    let box_object = r#"{"x":0,"y":0,"width":8,"height":8}"#;
    let objects = |count| {
        std::iter::once(object)
            .chain(std::iter::repeat_n(box_object, count))
            .collect::<Vec<_>>()
            .join(",")
    };
    assert_eq!(shapes(&objects(6), "", 64).unwrap().len(), 8);
    assert!(shapes(&objects(7), "", 64).is_err());
}

#[test]
fn a_small_ellipse_in_a_large_tile_keeps_its_shape() {
    let polygons = shapes(
        r#"{"x":100,"y":100,"width":2,"height":2,"ellipse":true}"#,
        "",
        4096,
    )
    .unwrap();
    assert_eq!(polygons.first().unwrap().len(), 8);
}

#[test]
fn a_capsule_cut_by_the_tile_keeps_its_whole_inside() {
    let object = r#"{"x":9,"y":-4,"width":16,"height":37,"rotation":30,"capsule":true}"#;
    let polygons = shapes(object, "", 32).unwrap();
    assert_eq!(polygons.len(), 2);
    assert!(polygons.iter().all(|points| points.len() <= 8));
    assert_eq!(unique_points(polygons.into_iter().flatten()).len(), 9);
}

#[test]
fn a_capsule_is_one_octagon_with_straight_sides() {
    let lying = [
        [4.0, 4.0],
        [12.0, 4.0],
        [15.4641016, 6.0],
        [15.4641016, 10.0],
        [12.0, 12.0],
        [4.0, 12.0],
        [0.5358984, 10.0],
        [0.5358984, 6.0],
    ];
    let standing = lying.map(|[x, y]| [y, x]);
    for (fields, expected) in [
        (r#""x":0,"y":4,"width":16,"height":8"#, lying),
        (r#""x":4,"y":0,"width":8,"height":16"#, standing),
        (
            r#""x":4,"y":16,"width":16,"height":8,"rotation":-90"#,
            standing,
        ),
    ] {
        for group in ["", r#""properties":{"preserveConcavity":true},"#] {
            let polygons = shapes(&format!(r#"{{{fields},"capsule":true}}"#), group, 16).unwrap();
            assert_eq!(polygons.len(), 1, "{fields}");
            assert_eq!(polygons[0].len(), 8, "{fields}");
            for [x, y] in expected {
                let near = |p: &[f32; 2]| (p[0] - x / 16.0).hypot(p[1] - y / 16.0) < 1e-6;
                assert!(polygons[0].iter().any(near), "{fields} [{x}, {y}]");
            }
        }
    }
    let row = (0..5)
        .map(|i| {
            format!(
                r#"{{"x":{},"width":2,"height":9.000001,"capsule":true}}"#,
                3 * i
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    assert_eq!(shapes(&row, "", 16).unwrap().len(), 5);
    let round = r#"{"x":2,"y":2,"width":9.93,"height":9.929999,"rotation":30,"capsule":true}"#;
    for group in ["", r#""properties":{"preserveConcavity":true},"#] {
        assert_eq!(shapes(round, group, 32).unwrap().len(), 1);
    }
    let square = |fields: &str| shapes(&format!(r#"{{"width":8,"height":8{fields}}}"#), "", 16);
    assert_eq!(square(r#","capsule":false"#), square(""));
}

#[test]
fn a_rectangle_keeps_its_corners() {
    let polygons = shapes(
        r#"{"x":0,"y":0,"width":16,"height":16,"ellipse":false}"#,
        "",
        16,
    )
    .unwrap();
    let points = unique_points(polygons.first().unwrap().iter().copied());
    assert_eq!(points.len(), 4);
    for point in [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]] {
        assert!(points.contains(&point));
    }
}

#[test]
fn tile_objects_follow_the_object_alignment_of_their_tileset() {
    let box_object = r#""x":100,"y":200,"width":16,"height":32"#;
    let flipped_gid = 12 | 0x8000_0000_u32;
    let map = format!(
        r#"{{"width":1,"height":1,"tilewidth":16,"tileheight":16,"tilesets":[
  {{"firstgid":1,"tilecount":4,"columns":4}},
  {{"firstgid":5,"tilecount":4,"columns":4,"objectalignment":"topleft"}},
  {{"firstgid":9,"tilecount":4,"columns":4,"objectalignment":"center"}},
  {{"firstgid":13,"tilecount":4,"columns":4,"objectalignment":"bottomright"}},
  {{"firstgid":17,"tilecount":4,"columns":4,"objectalignment":"unspecified"}}
],"layers":[{{"type":"objectgroup","offsetx":1,"objects":[
  {{"id":1,"gid":4,{box_object}}},
  {{"id":2,"gid":5,{box_object}}},
  {{"id":3,"gid":{flipped_gid},{box_object}}},
  {{"id":4,"gid":13,{box_object}}},
  {{"id":5,"gid":17,{box_object}}},
  {{"id":6,{box_object}}}
]}}]}}"#
    );
    let objects = parse(map.as_bytes()).unwrap().objects;
    assert_eq!(
        objects.iter().map(|o| o.x).collect::<Vec<_>>(),
        [101.0, 101.0, 93.0, 85.0, 101.0, 101.0]
    );
    assert_eq!(
        objects.iter().map(|o| o.y).collect::<Vec<_>>(),
        [168.0, 200.0, 184.0, 168.0, 168.0, 200.0]
    );

    let external = br#"{"tilewidth":16,"tileheight":16,"tilecount":4,"columns":4,"objectalignment":"top"}"#;
    let reference = format!(
        r#"{{"width":1,"height":1,"tilewidth":16,"tileheight":16,"tilesets":[{{"firstgid":1,"source":"props.tsj"}}],"layers":[{{"type":"objectgroup","objects":[{{"id":1,"gid":2,{box_object}}}]}}]}}"#
    );
    let resources = HashMap::from([("props.tsj".into(), external.to_vec())]);
    let map = parse_with_resources(reference.as_bytes(), "level.tmj", &resources).unwrap();
    let object = map.objects.first().unwrap();
    assert_eq!(object.x, 92.0);
    assert_eq!(object.y, 200.0);
}

#[test]
fn colour_properties_use_the_channel_order_of_loom_colours() {
    let map = br##"{"width":1,"height":1,"tilewidth":16,"tileheight":16,"layers":[{"type":"objectgroup","objects":[{"id":1,"x":0,"y":0,"properties":[
  {"name":"opaque","type":"color","value":"#ff00ff00"},
  {"name":"half","type":"color","value":"#80112233"},
  {"name":"short","type":"color","value":"#112233"},
  {"name":"unset","type":"color","value":""},
  {"name":"code","type":"string","value":"#ff00ff00"}
]}]}]}"##;
    let map = parse(map).unwrap();
    let properties = &map.objects.first().unwrap().properties;
    assert_eq!(
        *properties,
        BTreeMap::from(
            [
                ("opaque", "#00ff00ff"),
                ("half", "#11223380"),
                ("short", "#112233"),
                ("unset", ""),
                ("code", "#ff00ff00"),
            ]
            .map(|(key, value)| (key.to_owned(), value.to_owned()))
        )
    );
}

#[test]
fn legacy_property_types_convert_colour_channel_order() {
    let map = parse(
        br##"{"width":1,"height":1,"tilewidth":16,"tileheight":16,"layers":[{"type":"objectgroup","objects":[{"id":1,"x":0,"y":0,"properties":{"tint":"#80112233","label":"#80112233"},"propertytypes":{"tint":"color","label":"string"}}]}]}"##,
    )
    .unwrap();
    let properties = &map.objects.first().unwrap().properties;
    assert_eq!(
        *properties,
        BTreeMap::from([
            ("tint".to_owned(), "#11223380".to_owned()),
            ("label".to_owned(), "#80112233".to_owned()),
        ])
    );
}

#[test]
fn collision_layer_offsets_move_rotated_shapes_before_clipping() {
    let map = parse(
        br#"{"width":1,"height":1,"tilewidth":32,"tileheight":16,
          "tilesets":[{"firstgid":1,"tilecount":1,"tiles":[{"id":0,"objectgroup":{
            "offsetx":8,"offsety":-4,"objects":[
              {"x":0,"y":4,"width":8,"height":4,"rotation":90},
              {"x":20,"y":12,"width":8,"height":8}
            ]}}]}]}"#,
    )
    .unwrap();
    let shapes = &map.tilesets[0].tiles[&0].shapes;
    assert_eq!(shapes.len(), 2);
    assert!(shapes[0].contains(&[0.125, 0.0]));
    assert!(shapes[0].contains(&[0.25, 0.5]));
    assert!(shapes[1].contains(&[0.875, 0.5]));
    assert!(shapes[1].contains(&[1.0, 1.0]));
}

#[test]
fn rotated_rectangle_and_polygon_use_pixel_coordinates() {
    let map = parse(
        br#"{"width":1,"height":1,"tilewidth":32,"tileheight":16,
         "tilesets":[{"firstgid":1,"tilecount":1,"tiles":[{"id":0,"objectgroup":{"objects":[
           {"x":16,"y":4,"width":8,"height":4,"rotation":90},
           {"x":8,"y":12,"rotation":-90,"polygon":[{"x":0,"y":0},{"x":8,"y":0},{"x":0,"y":4}]}
         ]}}]}]}"#,
    )
    .unwrap();
    let shapes = &map.tilesets[0].tiles[&0].shapes;
    assert_eq!(shapes.len(), 2);
    let rect = &shapes[0];
    assert_eq!(rect.len(), 4);
    assert_eq!(rect.iter().map(|p| p[0]).reduce(f32::min), Some(0.375));
    assert_eq!(rect.iter().map(|p| p[1]).reduce(f32::max), Some(0.75));
    let triangle = &shapes[1];
    assert_eq!(triangle.len(), 3);
    assert!(triangle.contains(&[0.25, 0.25]));
    assert!(triangle.contains(&[0.375, 0.75]));
}
