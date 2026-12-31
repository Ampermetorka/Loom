#![forbid(unsafe_code)]
use loom_tiled_import::{parse, parse_with_resources};
use std::collections::HashMap;

#[test]
fn grouped_layers_keep_unsigned_gids_and_inherited_properties() {
    let map=parse(br#"{"width":2,"height":1,"tilewidth":8,"tileheight":8,"layers":[{"type":"group","name":"a","opacity":0.5,"properties":{"collides":false},"layers":[{"type":"tilelayer","name":"b","opacity":0.5,"data":[4294967295,0]}]}]}"#).unwrap();
    let layer = &map.layers[0];
    assert_eq!(layer.name, "a/b");
    assert_eq!(layer.opacity, 0.25);
    assert!(!layer.collides);
    assert_eq!(layer.gids, [u32::MAX, 0]);
}

#[test]
fn tile_objects_fill_missing_dimensions_before_alignment() {
    let map = parse(
        br#"{"width":1,"height":1,"tilewidth":8,"tileheight":8,
        "tilesets":[{"firstgid":1,"tilecount":1},{"firstgid":5,"tilecount":2,
            "tilewidth":20,"tileheight":12,"objectalignment":"center"}],
        "layers":[{"type":"objectgroup","objects":[
            {"gid":2147483654,"x":40,"y":30},
            {"gid":5,"x":40,"y":30,"width":30,"height":0},
            {"gid":1,"x":40,"y":30,"height":6},
            {"x":40,"y":30,"point":true},
            {"gid":4,"x":40,"y":30}]}]}"#,
    )
    .unwrap();
    let rects: Vec<_> = map
        .objects
        .iter()
        .map(|o| [o.x, o.y, o.width, o.height])
        .collect();
    assert_eq!(
        rects,
        [
            [30., 24., 20., 12.],
            [25., 24., 30., 12.],
            [40., 24., 8., 6.],
            [40., 30., 0., 0.],
            [40., 30., 0., 0.],
        ]
    );
}

#[test]
fn resources_stay_inside_the_supplied_tree() {
    let bytes=br#"{"width":2,"height":1,"tilewidth":8,"tileheight":8,"tilesets":[{"firstgid":1,"source":"../tiles/a.tsj"}]}"#;
    let assets = HashMap::from([(
        "tiles/a.tsj".into(),
        br#"{"tilewidth":4,"tileheight":8,"image":"../icons/a.png"}"#.to_vec(),
    )]);
    let map = parse_with_resources(bytes, "maps/main.tmj", &assets).unwrap();
    assert_eq!(map.tilesets[0].image, "icons/a.png");
    assert_eq!(
        parse_with_resources(bytes, "main.tmj", &assets).unwrap_err(),
        "asset path escapes the resource root"
    );
}
#[test]
fn checks_dimensions_before_cell_storage() {
    assert_eq!(
        parse(br#"{"width":4096,"height":257}"#).unwrap_err(),
        "map has 1052672 cells, limit 1048576"
    );
    let bytes=br#"{"width":2,"height":1,"tilewidth":8,"tileheight":8,"layers":[{"type":"tilelayer","data":[1,4294967296]}]}"#;
    assert_eq!(
        parse(bytes).unwrap_err(),
        "tile layer data holds an invalid gid"
    );
}

#[test]
fn packed_cell_lists_use_the_same_number_and_count_checks() {
    let map = |values: &str| {
        parse(format!(r#"{{"width":10,"height":1,"tilewidth":8,"tileheight":8,"layers":[{{"type":"tilelayer","data":[{values}]}}]}}"#).as_bytes())
    };
    let input = "0,1,2,3,4,5,6,7, 4294967295, 0";
    assert_eq!(
        map(input).unwrap().layers[0].gids,
        [0, 1, 2, 3, 4, 5, 6, 7, u32::MAX, 0]
    );
    for bad in ["01", "4294967296", "-1", "0.25", "true"] {
        assert!(map(&input.replace("4294967295", bad)).is_err())
    }
    assert!(map("0,1,2,3,4,5,6,7,8").is_err());
    if cfg!(target_vendor = "apple") {
        assert_eq!(
            map("0,1,2,3,4,5,6,7,8,-9223372036854775808.5e-92233720368547758088").unwrap_err(),
            "map is not valid JSON"
        );
    }
}

#[test]
fn concave_polygon_shrinking_below_three_vertices_decomposes_cleanly() {
    let bytes = concat!(
        r#"{"width":1,"height":1,"tilewidth":16,"tileheight":16,"tilesets":[{"firstgid":1,"#,
        r#""tilewidth":16,"tileheight":16,"tiles":[{"id":0,"properties":{"preserveConcavity":true},"#,
        r#""objectgroup":{"objects":[{"polygon":[{"x":1000000,"y":1000000},{"x":0,"y":-1e-11},"#,
        r#"{"x":10,"y":-10},{"x":-1,"y":-1}]}]}}]}]}"#,
    )
    .as_bytes();
    let map = parse(bytes).unwrap();
    let shapes = &map.tilesets[0].tiles[&0].shapes;
    assert_eq!(shapes.len(), 1);
    assert!(shapes[0].len() >= 3);
    assert!(shapes[0].iter().flatten().all(|v| (0.0..=1.0).contains(v)));
}
