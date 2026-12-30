use super::*;
use loom_scene_3d::{GridQuery, Id, NavGrids, generated_mesh};
use loom_terrain_particles::{Mesh, primitives::Primitive, rig_math};

#[test]
fn a_three_cell_grid_upload_keeps_every_vertex_and_index_word() {
    let mut grid = Mesh::default();
    Primitive::CardGrid { cells: 3 }.build(&mut grid).unwrap();
    let mesh = generated_mesh(grid.clone(), Trust::App).unwrap();
    let upload = metal::Resource::Mesh(mesh).upload().unwrap();
    assert_eq!(upload.shape, [0, 20, 36, 54, 0]);
    let mut words = upload
        .bytes
        .chunks_exact(4)
        .map(|w| u32::from_le_bytes(w.try_into().unwrap()));
    for v in grid.vertices {
        for part in v
            .position
            .map(f32::to_bits)
            .into_iter()
            .chain([v.normal, v.color])
        {
            assert_eq!(words.next(), Some(part));
        }
    }
    assert!(words.eq(grid.indices));
}

#[test]
fn removed_grid_generations_cannot_resolve_to_the_next_grid() {
    let mut full = loom_game::NavGrid::new([0.; 2], [1000.; 2], 1., 1_000_000, None).unwrap();
    assert_eq!(full.update(&[], &[]), 1_000_000);
    assert_eq!(full.cell_count(), 1_000_000);
    drop(full);
    let mut grids = NavGrids::default();
    let id = |generation| Id {
        index: 1,
        generation,
    };
    let query = |grids: &mut NavGrids, generation, now| {
        grids.query(
            id(generation),
            Trust::App,
            now,
            GridQuery::NearestFree([999.5, 999.5]),
            0.,
        )
    };
    for generation in 0..200 {
        let now = f64::from(generation);
        assert!(grids.configure(
            id(generation),
            Trust::App,
            [0.; 2],
            [1000.; 2],
            1.,
            &[],
            &[]
        ));
        assert!(query(&mut grids, generation, now).is_some());
        grids.remove(id(generation));
        assert_eq!(query(&mut grids, generation, now), None);
    }
    assert!(grids.configure(id(200), Trust::App, [0.; 2], [1000.; 2], 1., &[], &[]));
    for old in 0..200 {
        assert_eq!(query(&mut grids, old, 200.), None);
    }
    assert!(query(&mut grids, 200, 200.).is_some());
}

#[test]
fn transposition_and_a_quarter_turn_agree_across_scene_and_rig_matrices() {
    use loom_physics::math::{F4, transpose4};
    let matrix =
        std::array::from_fn::<_, 4, _>(|i| std::array::from_fn(|j| (4 * i + j + 1) as f32));
    let [a, b, c, d] = matrix.map(F4);
    let (x, y, z, w) = transpose4(a, b, c, d);
    assert_eq!(y.0, [2., 6., 10., 14.]);
    assert_ne!([x.0, y.0, z.0, w.0], matrix);
    let (x, y, z, w) = transpose4(x, y, z, w);
    assert_eq!([x.0, y.0, z.0, w.0], matrix);
    let q = rig_math::axis_angle(std::f32::consts::FRAC_PI_2, [0., 0., 1.]);
    let rig = rig_math::compose([0.; 3], q, [1.; 3]);
    let scene = loom_scene_3d::Pose {
        rotation: [0., 0., 90.],
        ..Default::default()
    }
    .matrix();
    for (before, after) in [
        ([1., 0., 0., 1.], [0., 1., 0., 1.]),
        ([1., 2., 3., 1.], [-2., 1., 3., 1.]),
    ] {
        for result in [
            rig_math::transform(rig, before),
            loom_raster_3d::math::transform(scene, before),
        ] {
            assert!(
                result
                    .into_iter()
                    .zip(after)
                    .all(|(a, b)| (a - b).abs() < 1e-5),
                "{result:?}"
            );
        }
    }
}
