#![forbid(unsafe_code)]

mod scene_page;

#[test]
fn a_page_knows_what_is_near_and_whether_the_hero_stands() {
    let mut page = scene_page::ScenePage::open(
        r#"
import g3d
state first = nil
state stands = nil
state nobody = false
state near = "?"
state layer = "?"
state at = "?"
state region = "?"
state air = false
on tick(dt) {
    stands = g3d.grounded("hero")
    if first == nil { first = stands }
    nobody = g3d.grounded("floor") == nil && g3d.grounded("nobody") == nil
    near = join(g3d.overlap([4, 0.8, 0], 0.1), ",")
    layer = join(g3d.overlap([4, 0, 0], 3, "ground"), ",")
    at = g3d.pointQuery(4, 0.5, 0) ?? ""
    region = join(g3d.regionQuery(5, 1, 1, -1, -1, -1), ",")
    air = g3d.pointQuery(4, 5, 0) == nil && count(g3d.overlap([4, 5, 0], 0.1)) == 0 && count(g3d.overlap(nil, 1)) == 0
}
Scene3D(layers: ["ground", "things"], shadows: false) {
    Mesh(.plane).size([40, 1, 40]).body3d(.static, layer: "ground").id("floor")
    Group {
        Mesh(.box).size(1).position([0, 0.5, 0]).body3d(.custom, mass: 5, layer: "things")
    }.position([4, 0, 0]).id("box")
    Mesh(.sphere).size(1).position([4.4, 0.5, 0]).body3d(.static, layer: "things").id("ball")
    Mesh(.sphere).size(1).position([3, 0.5, 0]).body3d(.soft, pinned: true, gravityScale: 0).id("cushion")
    Mesh(.box).size([0.6, 1.8, 0.6]).position([0, 2, 0]).body3d(.character).id("hero")
}.frame(width: 64, height: 64)
"#,
    );
    let answers = ["false", "true", "true", "ball,box", "floor", "ball", "ball,cushion,floor,hero", "true"];
    assert_eq!(page.state_after(90, &[]), answers);
}
