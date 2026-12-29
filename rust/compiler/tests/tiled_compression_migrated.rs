#![forbid(unsafe_code)]

use loom_compiler::{Options, Trust, compile, libraries::Libraries};

#[test]
fn compressed_tiled_maps_compile_on_portable_targets() {
    let gzip_data = "H4sIAAAAAAAC/2NgYGBgBGImBoYHzEAaAHZoWg8QAAAA";
    let zlib_data = "eJxjYGBgYGRgYGBiYHjAzMDAAAAEmADn";
    let libraries = Libraries::standard();
    let options = Options {
        trust: Trust::App,
        prelude: None,
        libraries: &libraries,
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    for (encoding, payload) in [("gzip", gzip_data), ("zlib", zlib_data)] {
        let map = format!(
            r#"{{"width":4,"height":1,"tilewidth":8,"tileheight":8,"layers":[{{"type":"tilelayer","encoding":"base64","compression":"{encoding}","data":"{payload}"}}]}}"#
        );
        let parsed = loom_tiled_import::parse(map.as_bytes()).expect(encoding);
        assert_eq!(parsed.layers[0].gids, [0, 1, 0xe0000002, 3], "{encoding}");
        let escaped = map.replace('"', "\\\"");
        let source = format!("tilemap m(tiled: \"{escaped}\")\nText(\"ok\")\n");
        let compiled = compile(&source, &options).expect(encoding);
        assert!(!compiled.document.nodes.is_empty(), "{encoding}");
    }
}
