#![forbid(unsafe_code)]
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]

mod scene;
#[path = "../../ascii-3d/tests/swift/mod.rs"]
mod swift;

use loom_raster_3d::{Image, Renderer};
use scene::{Input, Result};
use std::sync::Arc;
use swift::Swift;

const BAND: usize = 16;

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
fn pictures_are_the_same_as_in_swift() -> Result<()> {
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
            swift.check(format!("{name}, {width}x{height}, {part}"), rust);
        }
        for lanes in [1, 6] {
            renderer.set_lanes(lanes);
            let image = renderer.draw(&scene, width, height)?;
            assert!(buffers(&image, width) == drawn, "{name}: {lanes} lanes without the pool");
        }
    }
    swift.finish();
    Ok(())
}
