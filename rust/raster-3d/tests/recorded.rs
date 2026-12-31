#![forbid(unsafe_code)]
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]

mod scene;
#[path = "../../ascii-3d/tests/swift/mod.rs"]
mod swift;

use loom_raster_3d::{Image, Renderer};
use loom_wire_bytes::crc32;
use scene::{Input, Result};
use std::sync::Arc;
use swift::Swift;

const BAND: usize = 16;
const CUTOUTS: [(&str, u32, u32); 7] = [
    ("models 21, 64x64, pixels from row 32", 0xd587_efc6, 0x0de0_8e9c),
    ("models 41, 64x64, pixels from row 48", 0x2e15_f950, 0x1153_22d4),
    ("models 86, 64x64, pixels from row 0", 0x502a_b803, 0x9631_0ce1),
    ("models 86, 64x64, pixels from row 16", 0xda42_bc82, 0x924d_7b37),
    ("models 94, 64x64, pixels from row 0", 0xc628_eb03, 0x3c52_c450),
    ("models 94, 64x64, pixels from row 16", 0x3eaf_dcfe, 0xccd6_b45e),
    ("models 94, 64x64, pixels from row 32", 0x274c_0f23, 0x2c54_42e1),
];

fn block(swift: &mut Swift) -> Vec<u8> {
    let size = swift.word();
    swift.take(size as usize).to_vec()
}

fn words(rows: &[[f32; 4]]) -> Vec<u8> {
    rows.as_flattened().iter().flat_map(|value| value.to_bits().to_le_bytes()).collect()
}

fn buffers(image: &Image<'_>, width: usize) -> Vec<(String, Vec<u8>)> {
    let depth: Vec<u8> = image.depth.iter().flat_map(|depth| depth.to_bits().to_le_bytes()).collect();
    let mut buffers = Vec::new();
    for (name, bytes) in [("pixels", image.pixels), ("depth", &depth[..]), ("info", image.info.as_flattened())] {
        for (i, rows) in bytes.chunks(width * 4 * BAND).enumerate() {
            buffers.push((format!("{name} from row {}", i * BAND), rows.to_vec()));
        }
    }
    buffers.extend([("sets".into(), words(image.sets)), ("tints".into(), words(image.tints))]);
    buffers
}

#[test]
fn pictures_are_the_same_as_in_swift_except_at_the_alpha_cutoff() -> Result<()> {
    let mut cutouts = CUTOUTS.iter();
    let mut swift = Swift::new(include_bytes!("swift.zlib"), "83b3c375109c64009e87b3e310ed47b1994a0a7c\n");
    let (mut pool, mut renderer) = (Renderer::default(), Renderer::default());
    pool.set_lanes(6);
    for _ in 0..swift.word() {
        let name = String::from_utf8(block(&mut swift))?;
        let input = block(&mut swift);
        let mut input = Input(&input);
        let (width, height) = (input.count()?, input.count()?);
        let scene = Arc::new(input.scene().map_err(|error| format!("{name}: {error}"))?);
        assert!(input.0.is_empty(), "{name}: {} bytes left", input.0.len());
        let drawn = buffers(&pool.draw_shared(&scene, width, height)?, width);
        for (part, rust) in &drawn {
            let place = format!("{name}, {width}x{height}, {part}");
            match cutouts.as_slice().first() {
                Some(&(cutout, old, new)) if cutout == place => {
                    assert_eq!([swift.word(), swift.word(), crc32(rust)], [u32::MAX, old, new], "{place}");
                    cutouts.next();
                }
                _ => swift.check(place, rust),
            }
        }
        for lanes in [1, 6] {
            renderer.set_lanes(lanes);
            let image = renderer.draw(&scene, width, height)?;
            assert!(buffers(&image, width) == drawn, "{name}: {lanes} lanes without the pool");
        }
    }
    swift.finish();
    assert!(cutouts.as_slice().is_empty(), "{cutouts:?}");
    Ok(())
}
