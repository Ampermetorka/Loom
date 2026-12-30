use super::*;

#[test]
fn the_first_button_lets_the_pointer_through_and_the_second_covers_it() {
    let mut page = Shown::open(
        r#"
Scene3D(camera: .ortho(size: 4, position: [0, 0, 10]), gravity: [0, 0, 0], shadows: false) {
    Panel3D(.texture, width: 1) { Button("A") {} }.hoverable(false)
    Panel3D(.texture, width: 1) { Button("B") {} }
}
"#,
        Trust::App,
        [100., 100.],
    );
    let [a, b] = page.see(|sight| {
        assert_eq!(sight.frame.panels.len(), 2);
        ["A", "B"].map(|text| {
            let panel = sight.panel(text);
            assert!(panel.hit([50., 50.]).is_some());
            sight.page.session().instances()[panel.element].identity.0
        })
    });
    let panels = page.scene.panels();
    assert_eq!(panels.len(), 2);
    let covers = |key| {
        panels
            .iter()
            .find(|p| p.identity == key)
            .unwrap()
            .takes_hits
    };
    assert!(!covers(a));
    assert!(covers(b));
    let hits: Vec<_> = panels
        .iter()
        .filter(|p| p.takes_hits)
        .map(|p| p.identity)
        .collect();
    assert_eq!(hits, [b]);
}

#[test]
fn a_ticking_scene_resumes_full_rate_when_the_page_clears_idle_fps() {
    let mut page = Shown::open(
        r##"
state quiet = true
state t = 0.0
on tick(dt) { t += dt }
Scene3D(camera: .perspective(fov: 40, position: [0, 4, 8], target: [0, 0, 0]), background: "#000", idleFps: quiet ? 30 : 0) {
    Light(.directional, intensity: 1, direction: [0, -1, -0.5])
    Mesh(.box).position([0, t * 0, 0])
}.frame(width: 200, height: 150)
"##,
        Trust::App,
        [200., 150.],
    );
    page.see(|_| ());
    let driver = &page.scene.driver;
    assert!(driver.ticking);
    let ticks = page.page.session().has_handler("tick");
    assert!(ticks);
    assert_eq!(driver.config.idle_fps, 30.);
    assert_eq!(driver.rate(false, ticks), 30.);
    assert_eq!(driver.rate(true, ticks), 120.);
    page.set("quiet", Input::Bool(false));
    page.see(|_| ());
    let driver = &page.scene.driver;
    assert_eq!(driver.config.idle_fps, 0.);
    assert_eq!(driver.rate(false, ticks), 120.);
}
