#![forbid(unsafe_code)]
#![allow(non_snake_case)]
use loom_scene_3d::voxel_mesh;
use loom_terrain_particles::{Mesh, Vertex, primitives::VoxelModel};
#[test]
fn testAQuadIsSplitAlongTheAskedDiagonal() {
    let v = std::array::from_fn(|i| Vertex::new([i as f32, 0., 0.], [0., 1., 0.], i as u32));
    let mut m = Mesh::default();
    for flip in [false, true] {
        m.quad_vertices(v, flip).unwrap()
    }
    assert_eq!(m.vertices, [v, v].concat());
    assert_eq!(m.indices, [0, 1, 2, 0, 2, 3, 5, 6, 7, 5, 7, 4])
}
#[test]
fn testBoundsCoverOnlyTheFilledCells() {
    let mut cells = [0; 120];
    for x in 2..=3 {
        for z in 0..2 {
            cells[24 + z * 6 + x] = 7
        }
    }
    let m = voxel_mesh([6, 5, 4], &cells, &[0; 64], 0.5, true);
    assert_eq!(m.triangles(), 12);
    assert_eq!(m.lo, [-0.5, 0.5, -1.]);
    assert_eq!(m.hi, [0.5, 1., 0.])
}
#[test]
fn testEmptyAndInvalidModelsHaveNoTriangles() {
    for (size, cells) in [
        ([3, 4, 5], vec![0; 60]),
        ([65, 1, 1], vec![1; 65]),
        ([usize::MAX; 3], vec![]),
        ([1; 3], vec![2]),
    ] {
        let m = voxel_mesh(size, &cells, &[0, 1], 1., true);
        assert!(m.vertices.is_empty() && m.indices.is_empty());
        assert_eq!([m.lo, m.hi], [[0.; 3]; 2])
    }
}

struct Dice(u64);
impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 33) as usize % sides
    }
}
fn compare_cells(size: [usize; 3], cells: &[u8], ao: bool) {
    let palette: Vec<_> = (0u32..64).map(|x| x.wrapping_mul(0x9e3779b1)).collect();
    let actual = voxel_mesh(size, cells, &palette, 0.37, ao);
    let mut expected = Mesh::default();
    let at = |p: [isize; 3]| {
        if (0..3).any(|a| p[a] < 0 || p[a] >= size[a] as isize) {
            0
        } else {
            cells[p[0] as usize + size[0] * (p[2] as usize + size[2] * p[1] as usize)]
        }
    };
    for axis in 0..3 {
        let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
        let (width, height) = (size[u], size[v]);
        for direction in [1, -1] {
            for slice in 0..size[axis] {
                let mut sides = vec![None; width * height];
                for j in 0..height {
                    for i in 0..width {
                        let mut p = [0isize; 3];
                        p[axis] = slice as isize;
                        p[u] = i as isize;
                        p[v] = j as isize;
                        let color = at(p);
                        p[axis] += direction;
                        if color == 0 || at(p) != 0 {
                            continue;
                        }
                        let levels = [(-1, -1), (1, -1), (1, 1), (-1, 1)].map(|(a, b)| {
                            let (mut x, mut y, mut xy) = (p, p, p);
                            x[u] += a;
                            y[v] += b;
                            xy[u] += a;
                            xy[v] += b;
                            let (x, y, z) = (at(x) > 0, at(y) > 0, at(xy) > 0);
                            if !ao {
                                3
                            } else if x && y {
                                0
                            } else {
                                3 - x as u8 - y as u8 - z as u8
                            }
                        });
                        sides[j * width + i] = Some((color, levels))
                    }
                }
                for j in 0..height {
                    for i in 0..width {
                        let key = sides[j * width + i];
                        let Some((color, levels)) = key else { continue };
                        let mut w = 1;
                        let mut h = 1;
                        while i + w < width && sides[j * width + i + w] == key {
                            w += 1
                        }
                        while j + h < height
                            && (i..i + w).all(|k| sides[(j + h) * width + k] == key)
                        {
                            h += 1
                        }
                        for y in j..j + h {
                            sides[y * width + i..y * width + i + w].fill(None)
                        }
                        let mut n = [0.; 3];
                        n[axis] = direction as f32;
                        let corners = [(i, j), (i + w, j), (i + w, j + h), (i, j + h)];
                        let mut verts = std::array::from_fn(|k| {
                            let mut p = [-(size[0] as f32) / 2., 0., -(size[2] as f32) / 2.];
                            p[u] += corners[k].0 as f32;
                            p[v] += corners[k].1 as f32;
                            p[axis] += (slice + (direction > 0) as usize) as f32;
                            let shade = [0.55, 0.72, 0.87, 1.][levels[k] as usize];
                            Vertex::new(
                                p.map(|v| v * 0.37),
                                n,
                                (palette[color as usize] & 0xffffff)
                                    | (((shade * 255.) as u32) << 24),
                            )
                        });
                        if direction < 0 {
                            verts.swap(1, 3)
                        }
                        expected
                            .quad_vertices(verts, levels[0] + levels[2] < levels[1] + levels[3])
                            .unwrap();
                    }
                }
            }
        }
    }
    expected.compute_bounds();
    assert_eq!(actual.vertices, expected.vertices);
    assert_eq!(actual.indices, expected.indices);
    assert_eq!([actual.lo, actual.hi], [expected.lo, expected.hi])
}
#[test]
fn testRandomModelsMatchTheCellByCellMesh() {
    let mut dice = Dice(41);
    for _ in 0..150 {
        let size = [0; 3].map(|_| 1 + dice.roll(12));
        let full = 1 + dice.roll(8);
        let colors = [1, 2, 63][dice.roll(3)];
        let ao = dice.roll(4) != 0;
        let cells = (0..size.iter().product())
            .map(|_| {
                if dice.roll(8) < full {
                    1 + dice.roll(colors) as u8
                } else {
                    0
                }
            })
            .collect::<Vec<_>>();
        compare_cells(size, &cells, ao)
    }
}
#[test]
fn testTheLargestSidesMatchTheCellByCellMesh() {
    for size in [
        [64, 3, 2],
        [2, 64, 3],
        [3, 2, 64],
        [64, 64, 1],
        [1, 63, 64],
        [64, 1, 63],
    ] {
        let mut dice = Dice((size[0] * 64 + size[1]) as u64);
        for holes in [0, 40, 3] {
            let cells = (0..size.iter().product())
                .map(|_| !(holes > 0 && dice.roll(holes) == 0) as u8)
                .collect::<Vec<_>>();
            compare_cells(size, &cells, true)
        }
    }
}

#[test]
fn a_damaged_voxel_record_makes_no_mesh_or_a_whole_one() {
    let mut dice = Dice(17);
    let [mut drawn, mut refused] = [0; 2];
    for _ in 0..20_000 {
        let size = [(); 3].map(|_| {
            if dice.roll(20) == 0 {
                dice.roll(70)
            } else {
                dice.roll(7)
            }
        });
        let palette: Vec<_> = (0..dice.roll(71))
            .map(|_| dice.roll(1 << 24) as u32)
            .collect();
        let count = size.iter().product::<usize>().min(400) + [0, 0, 0, 1][dice.roll(4)];
        let signs = [&b"AB"[..], b"ABC", b"ABCD0123456789xyz"][dice.roll(3)];
        let grid: Vec<_> = (0..count).map(|_| signs[dice.roll(signs.len())]).collect();
        let scale = [0.5, 0., -1., 1e30, f32::INFINITY, f32::NAN][dice.roll(6)];
        let Some(model) = VoxelModel::decode(size, &palette, &grid, scale) else {
            refused += 1;
            continue;
        };
        assert_eq!(model.cells().len(), size.iter().product());
        assert!(
            model
                .cells()
                .iter()
                .all(|&cell| usize::from(cell) < palette.len())
        );
        let mesh = voxel_mesh(
            model.size(),
            model.cells(),
            model.palette(),
            model.scale(),
            true,
        );
        drawn += usize::from(!mesh.indices.is_empty());
        assert!(
            mesh.indices
                .iter()
                .all(|&i| (i as usize) < mesh.vertices.len())
        );
        assert!(
            [mesh.lo, mesh.hi]
                .as_flattened()
                .iter()
                .all(|x| x.is_finite()),
            "{size:?} {scale}"
        );
    }
    assert!(drawn > 100 && refused > 100, "{drawn} {refused}");
}

#[test]
fn raw_voxels_round_meshes_and_height_samples_survive_damaged_inputs() {
    use loom_physics::heightfield::HeightSamples;
    use loom_terrain_particles::primitives::Primitive;
    let mut dice = Dice(117);
    let extreme = [
        0.,
        0.125,
        -1.,
        1e30,
        f32::MAX,
        f32::MIN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::NAN,
    ];
    let mut mesh = Mesh::default();
    let mut visible = [0; 3];
    for _ in 0..20_000 {
        let size = [
            dice.roll(10).saturating_sub(1),
            dice.roll(10).saturating_sub(1),
            {
                let limit = if dice.roll(20) == 0 { 66 } else { 10 };
                dice.roll(limit).saturating_sub(1)
            },
        ];
        let count = size.iter().product::<usize>();
        let adjust = |dice: &mut Dice, n: usize| {
            if dice.roll(5) == 0 {
                (n + dice.roll(5)).saturating_sub(2)
            } else {
                n
            }
        };
        let colors = dice.roll(6);
        let limit = if dice.roll(2) == 0 { colors.max(1) } else { 9 };
        let cells = (0..adjust(&mut dice, count))
            .map(|_| dice.roll(limit) as u8)
            .collect();
        let palette = (0..colors).map(|_| dice.roll(1 << 24) as u32).collect();
        let model = VoxelModel::from_cells(size, cells, palette, extreme[dice.roll(extreme.len())]);
        let raw = voxel_mesh(
            model.size(),
            model.cells(),
            model.palette(),
            model.scale(),
            true,
        );
        assert!(
            raw.indices
                .iter()
                .all(|&i| (i as usize) < raw.vertices.len())
        );
        visible[0] += usize::from(!raw.indices.is_empty());
        let segments = if dice.roll(100) < 97 {
            dice.roll(38)
        } else {
            dice.roll(306)
        } as isize
            - 5;
        let rings = if dice.roll(100) < 97 {
            dice.roll(30)
        } else {
            dice.roll(306)
        } as isize
            - 5;
        let shape = if dice.roll(2) == 0 {
            Primitive::Sphere { segments, rings }
        } else {
            Primitive::Cylinder { segments }
        };
        shape.build(&mut mesh).unwrap();
        assert!(
            mesh.indices
                .iter()
                .all(|&i| (i as usize) < mesh.vertices.len())
        );
        visible[1] += usize::from(!mesh.indices.is_empty());
        let [cols, rows] = [(); 2].map(|_| dice.roll(27).saturating_sub(2));
        let heights = (0..adjust(&mut dice, cols * rows))
            .map(|_| extreme[dice.roll(extreme.len())])
            .collect();
        let mut samples =
            HeightSamples::new(heights, cols, rows, extreme[dice.roll(extreme.len())]);
        assert_eq!(samples.heights.len(), samples.columns * samples.rows);
        assert!(samples.heights.iter().all(|v| v.is_finite()));
        samples.set_height(
            extreme[dice.roll(extreme.len())],
            dice.roll(2006).wrapping_sub(5),
        );
        assert!(samples.heights.iter().all(|v| v.is_finite()));
        visible[2] += usize::from(!samples.heights.is_empty());
    }
    assert!(visible.iter().all(|&n| n > 100), "{visible:?}");
}

#[test]
fn a_solid_four_cell_cube_merges_to_six_quads_with_the_full_surface_area() {
    let mesh = voxel_mesh([4; 3], &[1; 64], &[0, 0xff0000], 1., true);
    assert_eq!(mesh.triangles(), 12);
    assert_eq!(mesh.vertices.len(), 24);
    assert_eq!([mesh.lo, mesh.hi], [[-2., 0., -2.], [2., 4., 2.]]);
    assert!((outward_area(&mesh) - 96.).abs() < 1e-3);
}

fn outward_area(mesh: &Mesh) -> f32 {
    mesh.indices
        .chunks_exact(3)
        .map(|indices| {
            let [a, b, c] = [0, 1, 2].map(|i| mesh.vertices[indices[i] as usize].position);
            let packed = mesh.vertices[indices[0] as usize].normal;
            let normal = [0, 8, 16].map(|shift| (packed >> shift) as i8 as f32);
            let cross = [0, 1, 2].map(|i| {
                let j = (i + 1) % 3;
                let k = (i + 2) % 3;
                (b[j] - a[j]) * (c[k] - a[k]) - (c[j] - a[j]) * (b[k] - a[k])
            });
            let dot = (0..3).map(|i| cross[i] * normal[i]).sum::<f32>();
            assert!(dot > 0., "{cross:?} {normal:?}");
            0.5 * cross.iter().map(|x| x * x).sum::<f32>().sqrt()
        })
        .sum()
}

#[test]
fn the_surface_of_random_voxels_covers_the_exposed_faces_and_points_outward() {
    let mut dice = Dice(7);
    for _ in 0..20 {
        let size = [(); 3].map(|_| 1 + dice.roll(7));
        let [sx, sy, sz] = size;
        let cells = (0..sx * sy * sz)
            .map(|_| {
                if dice.roll(3) == 0 {
                    0
                } else {
                    1 + dice.roll(3) as u8
                }
            })
            .collect();
        let model = VoxelModel::from_cells(size, cells, vec![0, 1, 2, 3], 1.);
        let mut exposed = 0;
        for y in 0..sy as isize {
            for z in 0..sz as isize {
                for x in 0..sx as isize {
                    if model.at(x, y, z) == 0 {
                        continue;
                    }
                    for d in [-1, 1] {
                        exposed += usize::from(model.at(x + d, y, z) == 0);
                        exposed += usize::from(model.at(x, y + d, z) == 0);
                        exposed += usize::from(model.at(x, y, z + d) == 0);
                    }
                }
            }
        }
        let mesh = voxel_mesh(size, model.cells(), model.palette(), 1., true);
        assert!((outward_area(&mesh) - exposed as f32).abs() < 1e-2);
    }
}

#[test]
fn only_the_inside_corner_of_a_voxel_step_is_darkened() {
    let mut cells = [0; 18];
    cells[..9].fill(1);
    cells[13] = 1;
    let palette = [0, 0xff0000];
    let mesh = voxel_mesh([3, 2, 3], &cells, &palette, 1., true);
    let top = Vertex::new([0.; 3], [0., 1., 0.], 0).normal;
    for (x, alpha) in [(-1.5, 255), (-0.5, 221)] {
        let mut corners = mesh
            .vertices
            .iter()
            .filter(|v| v.normal == top && v.position == [x, 1., x]);
        assert_eq!(corners.next().map(|v| v.color >> 24), Some(alpha));
        assert!(corners.all(|v| v.color >> 24 == alpha));
    }
    for flat in [
        voxel_mesh([3, 2, 3], &cells, &palette, 1., false),
        voxel_mesh([3, 1, 3], &[1; 9], &palette, 1., true),
    ] {
        assert!(!flat.vertices.is_empty());
        assert!(flat.vertices.iter().all(|v| v.color >> 24 == 255));
    }
}
