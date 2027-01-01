#![cfg(all(feature = "capture", feature = "desktop-tools"))]

use std::{fs, process::Command};

#[test]
fn a_text_field_has_no_plate_beside_the_libraries_of_telegram() {
    let room = std::env::temp_dir().join(format!("loom-desktop-fields-{}", std::process::id()));
    fs::create_dir_all(&room).unwrap();
    let write = |name: &str, text: &str| fs::write(room.join(name), text).unwrap();
    write("prelude.loom", "");
    let shot = |page: &str| {
        write("page.loom", page);
        let output = Command::new(env!("CARGO_BIN_EXE_LoomDesktop"))
            .current_dir(&room)
            .args(["page.loom", "--prelude", "prelude.loom", "--size", "200x60", "--scale", "1", "--shot", "shot.png"])
            .output()
            .unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        image::open(room.join("shot.png")).unwrap().to_rgba8()
    };
    let field = r#"VStack { TextField("Name").frame(width: 160, height: 40) }"#;
    let text = r#"VStack { Text("Name").frame(width: 160, height: 40) }"#;
    let beside = |page: &str| shot(page).get_pixel(170, 30).0;
    assert_ne!(beside(field), beside(text));
    write("TelegramLibraries.json", "[]");
    assert_eq!(beside(field), beside(text));
    fs::remove_dir_all(&room).unwrap();
}
