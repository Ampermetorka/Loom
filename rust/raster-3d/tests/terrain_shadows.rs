#![forbid(unsafe_code)]

use loom_raster_3d::{IDENTITY, ShadowMap, ShadowProjection};

fn cast(map: &mut ShadowMap, [x, y, z]: [f32; 3], [u, v, w]: [f32; 3]) {
    let depth = z.max(0.);
    assert!(depth < w);
    let [a, b, c, d] = [[x, y, depth], [u, y, depth], [u, v, depth], [x, v, depth]];
    map.cast([a, b, c], false, None);
    map.cast([a, c, d], false, None);
}

#[test]
fn moving_and_removing_a_caster_leaves_no_shadow_behind() {
    let mut map = ShadowMap::default();
    let mut frame = |moved: bool, second: bool| {
        map.begin(ShadowProjection { matrix: IDENTITY, texel: 0., bias: 0. }).unwrap();
        let dx = if moved { 0.4 } else { 0. };
        cast(&mut map, [-0.6 + dx, 0.2, -1.], [-0.5 + dx, 0.3, 1.]);
        if second {
            cast(&mut map, [-0.4, 0.1, -1.], [-0.3, 0.2, 1.]);
        }
        cast(&mut map, [2., 3., 0.], [4., 5., 1.]);
        [[-0.55, 0.25], [-0.15, 0.25], [-0.35, 0.15], [3., 4.]].map(|[x, y]| map.visibility([x, y, 0.5], [0., 0., 1.]))
    };
    assert_eq!(frame(false, true), [0., 1., 0., 1.]);
    assert_eq!(frame(false, true), [0., 1., 0., 1.]);
    assert_eq!(frame(true, true), [1., 0., 0., 1.]);
    assert_eq!(frame(true, false), [1., 0., 1., 1.]);
}
