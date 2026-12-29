#![forbid(unsafe_code)]

use loom_tiled_import::{Collision, Tilemap, parse};

type Point = [f32; 2];

const ELBOW: &[(i32, i32)] = &[(0, 0), (16, 0), (16, 4), (4, 4), (4, 16), (0, 16)];

fn polygon(points: &[(i32, i32)], transform: &str) -> String {
    let values = points
        .iter()
        .map(|&(x, y)| format!(r#"{{"x":{x},"y":{y}}}"#))
        .collect::<Vec<_>>()
        .join(",");
    format!(r#"{{{transform}"polygon":[{values}]}}"#)
}

fn parse_tile(
    objects: &[String],
    gid: u32,
    width: usize,
    height: usize,
    preserve: Option<bool>,
) -> Result<Tilemap, String> {
    let properties = match preserve {
        Some(value) => format!(
            r#"[{{"name":"preserveConcavity","type":"bool","value":{value}}}]"#
        ),
        None => "[]".to_owned(),
    };
    let json = format!(
        r#"{{"width":1,"height":1,"tilewidth":{width},"tileheight":{height},"tilesets":[{{"firstgid":1,"tilecount":1,"tiles":[{{"id":0,"properties":{properties},"objectgroup":{{"objects":[{}]}}}}]}}],"layers":[{{"type":"tilelayer","data":[{gid}]}}]}}"#,
        objects.join(",")
    );
    parse(json.as_bytes())
}

fn cross(a: Point, b: Point) -> f32 {
    a[0] * b[1] - a[1] * b[0]
}

fn sub(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1]]
}

fn contains(polygons: &[Vec<Point>], point: Point) -> bool {
    polygons.iter().any(|p| {
        (0..p.len()).all(|i| cross(sub(p[(i + 1) % p.len()], p[i]), sub(point, p[i])) >= 0.0)
    })
}

fn check(polygons: &[Vec<Point>], area: f32) {
    let mut total = 0.0f32;
    for p in polygons {
        assert!((3..=8).contains(&p.len()));
        for i in 0..p.len() {
            let a = p[i];
            let b = p[(i + 1) % p.len()];
            let c = p[(i + 2) % p.len()];
            assert!((0.0..=1.0).contains(&a[0]) && (0.0..=1.0).contains(&a[1]));
            assert!(cross(sub(b, a), sub(c, b)) > 0.0);
            total += cross(a, b) / 2.0;
        }
    }
    assert!((total - area).abs() <= 0.00001, "{total} != {area}");
}

#[test]
fn default_and_disabled_keep_the_legacy_convex_hull() {
    let outline = polygon(&[(0, 0), (16, 0), (16, 8), (0, 8), (8, 4)], r#""y":8,"#);
    for setting in [None, Some(false)] {
        let map = parse_tile(&[outline.clone()], 1, 16, 16, setting).unwrap();
        assert_eq!(
            map.tilesets[0].tiles[&0].shapes,
            vec![vec![[0.0, 0.5], [1.0, 0.5], [1.0, 1.0], [0.0, 1.0]]]
        );
    }
    let map = parse_tile(&[outline], 1, 16, 16, Some(true)).unwrap();
    check(&map.tilesets[0].tiles[&0].shapes, 0.375);
}

#[test]
fn notch_survives_either_winding_and_redundant_points() {
    let reversed: Vec<_> = ELBOW.iter().rev().copied().collect();
    let mut redundant = vec![(0, 0), (8, 0), (8, 0)];
    redundant.extend_from_slice(&ELBOW[1..]);
    redundant.push((0, 0));
    for points in [ELBOW.to_vec(), reversed, redundant] {
        let map = parse_tile(&[polygon(&points, "")], 1, 16, 16, Some(true)).unwrap();
        let tile = &map.tilesets[0].tiles[&0];
        assert_eq!(tile.collision, Collision::Custom);
        check(&tile.shapes, 7.0 / 16.0);
        assert!(!contains(&tile.shapes, [0.5, 0.5]));
        assert!(contains(&tile.shapes, [0.125, 0.9]));
        assert!(contains(&tile.shapes, [0.9, 0.125]));
    }
}

#[test]
fn multiple_notches_at_every_starting_corner() {
    let comb = [
        (0, 0),
        (16, 0),
        (16, 16),
        (12, 16),
        (12, 4),
        (10, 4),
        (10, 16),
        (6, 16),
        (6, 4),
        (4, 4),
        (4, 16),
        (0, 16),
    ];
    for start in 0..comb.len() {
        let mut outline = comb[start..].to_vec();
        outline.extend_from_slice(&comb[..start]);
        let map = parse_tile(&[polygon(&outline, "")], 1, 16, 16, Some(true)).unwrap();
        let parts = &map.tilesets[0].tiles[&0].shapes;
        check(parts, 13.0 / 16.0);
        assert!(!contains(parts, [5.0 / 16.0, 0.75]));
        assert!(!contains(parts, [11.0 / 16.0, 0.75]));
        assert!(contains(parts, [0.5, 0.75]));
    }
}

#[test]
fn rotation_before_scaling_preserves_concave_geometry() {
    let object = polygon(ELBOW, r#""x":16,"rotation":90,"#);
    let map = parse_tile(&[object], 1, 16, 32, Some(true)).unwrap();
    let parts = &map.tilesets[0].tiles[&0].shapes;
    check(parts, 7.0 / 32.0);
    assert!(!contains(parts, [0.5, 0.25]));
    assert!(contains(parts, [0.1, 0.0625]));
    assert!(contains(parts, [0.9, 0.4]));
}

#[test]
fn clipping_can_disconnect_a_contour() {
    let bridge = [
        (0, -8),
        (16, -8),
        (16, 16),
        (12, 16),
        (12, -4),
        (4, -4),
        (4, 16),
        (0, 16),
    ];
    let map = parse_tile(&[polygon(&bridge, "")], 1, 16, 16, Some(true)).unwrap();
    let parts = &map.tilesets[0].tiles[&0].shapes;
    check(parts, 0.5);
    for row in 0..16 {
        for column in 0..16 {
            let point = [(column as f32 + 0.5) / 16.0, (row as f32 + 0.5) / 16.0];
            assert_eq!(contains(parts, point), !(4..12).contains(&column));
        }
    }
}

#[test]
fn edge_crossings_are_interpolated_not_clamped() {
    let triangle = polygon(&[(-8, 0), (8, 0), (8, 16)], "");
    let outside = polygon(&[(-8, 0), (-4, -8), (0, 0)], "");
    for setting in [None, Some(false), Some(true)] {
        let map = parse_tile(&[triangle.clone(), outside.clone()], 1, 16, 16, setting).unwrap();
        let parts = &map.tilesets[0].tiles[&0].shapes;
        check(parts, 0.375);
        assert_eq!(parts.len(), 1);
        assert!(parts[0].contains(&[0.0, 0.5]));
    }
}

#[test]
fn convex_outline_beyond_vertex_limit_retains_area() {
    let outline = [
        (4, 0),
        (12, 0),
        (15, 2),
        (16, 5),
        (16, 11),
        (15, 14),
        (12, 16),
        (4, 16),
        (1, 14),
        (0, 11),
        (0, 5),
        (1, 2),
    ];
    let map = parse_tile(&[polygon(&outline, "")], 1, 16, 16, Some(true)).unwrap();
    let parts = &map.tilesets[0].tiles[&0].shapes;
    assert_eq!(parts.len(), 2);
    check(parts, 230.0 / 256.0);
}

#[test]
fn rejects_self_intersection_and_non_adjacent_touch() {
    for points in [
        vec![(0, 0), (16, 16), (0, 16), (16, 0)],
        vec![(0, 0), (16, 0), (16, 16), (8, 0), (0, 16)],
    ] {
        let error = parse_tile(&[polygon(&points, "")], 1, 16, 16, Some(true)).unwrap_err();
        assert!(error.contains("intersects"), "{error}");
    }
}

#[test]
fn corner_and_input_limits_are_independent() {
    let many_corners: Vec<(i32, i32)> = (0..51).map(|i| (i, i * i)).collect();
    let maximum = parse_tile(&[polygon(&many_corners[..50], "")], 1, 64, 4096, Some(true)).unwrap();
    let parts = &maximum.tilesets[0].tiles[&0].shapes;
    assert_eq!(parts.len(), 8);
    check(parts, 19_600.0 / (64.0 * 4096.0));
    let error = parse_tile(&[polygon(&many_corners, "")], 1, 64, 4096, Some(true)).unwrap_err();
    assert!(error.contains("50 corners"), "{error}");

    let mut redundant = vec![(0, 0); 250];
    redundant.extend_from_slice(ELBOW);
    let ok = parse_tile(&[polygon(&redundant, "")], 1, 16, 16, Some(true)).unwrap();
    check(&ok.tilesets[0].tiles[&0].shapes, 7.0 / 16.0);
    redundant.push((0, 0));
    let error = parse_tile(&[polygon(&redundant, "")], 1, 16, 16, Some(true)).unwrap_err();
    assert!(error.contains("256 points"), "{error}");
}

#[test]
fn shape_budget_counts_all_objects_after_decomposition() {
    let square = r#"{"width":1,"height":1}"#.to_owned();
    let eight = vec![square.clone(); 8];
    let ok = parse_tile(&eight, 1, 16, 16, Some(true)).unwrap();
    assert_eq!(ok.tilesets[0].tiles[&0].shapes.len(), 8);
    let mut nine = vec![square; 7];
    nine.push(polygon(ELBOW, ""));
    let error = parse_tile(&nine, 1, 16, 16, Some(true)).unwrap_err();
    assert!(error.contains("8 convex shapes"), "{error}");
}
