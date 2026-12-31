#![forbid(unsafe_code)]

use loom_tools::{Value, check::Environment, json, protocol::Fields, runner::drive::serve};
use std::fs;

mod support;

fn drive(source: &str, steps: &str) -> Vec<Value> {
    let folder = support::Folder::new();
    let file = folder.join("page.loom");
    fs::write(&file, source).unwrap();
    let mut replies = vec![];
    serve(&file, &Environment::default(), "default", steps.as_bytes(), &mut replies).unwrap();
    String::from_utf8(replies).unwrap().lines().map(|line| json::parse(line).unwrap()).collect()
}

fn row<'a>(report: &'a Value, id: &str) -> &'a Value {
    let rows = report.field("rows").as_list().unwrap();
    rows.iter().find(|row| row.field("id").as_str() == Some(id)).unwrap()
}

fn frame(report: &Value, id: &str) -> Vec<i64> {
    let sides = row(report, id).field("frame").as_list().unwrap();
    sides.iter().map(|side| side.as_double().unwrap() as i64).collect()
}

fn names(report: &Value, key: &str) -> Vec<String> {
    report.field(key).as_list().unwrap().iter().map(Value::text).collect()
}

#[test]
fn bodies_move_and_answer_questions_about_them() {
    let page = r#"import p2d
state seen = "-"
state missing = nil
state steps = 0
on fixedTick(dt) { steps += 1 }
VStack(spacing: 0, alignment: .leading) {
    Rect().frame(width: 40, height: 20).id("go").onTap {
        seen = "\(p2d.time())"
        missing = p2d.body("ball") == nil
        p2d.velocity("ball", 90, 0)
    }
    Text(seen).id("seen")
    Text("\(missing)").id("missing")
    Text("\(steps)").id("steps")
    Physics(gravity: [0, 900], tickHz: 30) {
        Rect().frame(width: 12, height: 12).offset(x: 20, y: 60).body(.dynamic).id("ball")
    }.frame(width: 200, height: 100).id("field")
}"#;
    let steps = r#"{}
{"action":"tap","target":"@0.0"}
{"action":"advance","value":100}
{"action":"advance","value":100}
{"action":"advance","value":100}
{"action":"advance","value":100}
{"action":"tap","target":"@0.0"}
"#;
    let reports = drive(page, steps);
    let field = frame(&reports[0], "field");
    let places = reports.iter().map(|report| {
        let ball = frame(report, "ball");
        [ball[0] - field[0], ball[1] - field[1]]
    });
    assert_eq!(places.collect::<Vec<_>>(), [[19, 60], [19, 60], [22, 60], [25, 61], [28, 63], [31, 67], [31, 67]]);
    let counted = reports.iter().map(|report| row(report, "steps").field("text").text());
    assert_eq!(counted.collect::<Vec<_>>(), ["0", "0", "1", "2", "3", "4", "4"]);
    let last = reports.last().unwrap();
    assert_eq!(row(last, "seen").field("text").text(), "0.1333");
    assert_eq!(row(last, "missing").field("text").text(), "false");
    assert_eq!(names(last, "calls"), ["p2d.velocity"]);
    assert_eq!(names(&reports[2], "changed"), ["steps"]);
}

#[test]
fn a_3d_scene_runs_its_fixed_steps_and_answers_questions() {
    let page = r#"import g3d
state steps = 0
state seen = "-"
on fixedTick(dt) { steps += 1; g3d.force("ball", [1, 0, 0]) }
VStack(spacing: 0, alignment: .leading) {
    Rect().frame(width: 40, height: 20).id("go").onTap { seen = "\(g3d.time()) \(g3d.position("ball"))" }
    Text(seen).id("seen")
    Text("\(steps)").id("steps")
    Scene3D(camera: .perspective(fov: 45, position: [0, 3, 8], target: [0, 1, 0])) {
        Mesh(.box).size(1).position([0, 3, 0]).body3d(.dynamic).id("ball")
    }.frame(width: 60, height: 60)
}"#;
    let steps = r#"{}
{"action":"advance","value":500}
{"action":"tap","target":"@0.0"}
{"action":"advance","value":500}
{"action":"tap","target":"@0.0"}
"#;
    let reports = drive(page, steps);
    assert_eq!(names(&reports[1], "calls"), ["g3d.force"; 4]);
    assert!(names(&reports[2], "calls").is_empty());
    assert_eq!(row(&reports[2], "steps").field("text").text(), "4");
    assert_eq!(row(&reports[2], "seen").field("text").text(), "0.1 [0.001, 2.987, 0]");
    assert_eq!(row(&reports[4], "steps").field("text").text(), "8");
    assert_eq!(row(&reports[4], "seen").field("text").text(), "0.2 [0.007, 2.931, 0]");
}

#[test]
fn a_focused_field_scrolls_into_view() {
    let page = r#"state name = ""
ScrollView {
    VStack(spacing: 0, alignment: .leading) {
        Rect().frame(width: 40, height: 40)
        TextField("A", text: $name).frame(width: 100, height: 30).id("top")
        Rect().frame(width: 40, height: 900)
        TextField("B", text: $name).frame(width: 100, height: 30).id("low")
    }
}"#;
    let steps = r#"{}
{"action":"scroll","target":"@0","value":60}
{"action":"focus","target":"@0.0.1"}
{"action":"key","value":"tab"}
{"action":"key","value":"tab"}
"#;
    let tops = drive(page, steps).iter().map(|report| [frame(report, "top")[1], frame(report, "low")[1]]).collect::<Vec<_>>();
    assert_eq!(tops, [[40, 970], [-20, 910], [8, 938], [-260, 670], [8, 938]]);
}

#[test]
fn a_turned_pager_reports_its_position_and_comes_to_rest() {
    let page = r#"state page = 0
state log = []
VStack(spacing: 0) {
    Pager(selection: page) {
        for t in range(3) key t { Rect().fillWidth().fillHeight().id("p\(t)") }
    }.fillWidth().fillHeight().onChange { page = newValue }.onPage {
        log = log + [position, animated]
        emit("paging", position)
    }
    Text("\(page) \(log)").id("log")
}"#;
    let steps = r#"{}
{"action":"scroll","target":"@0.0","value":120}
{"action":"advance","value":240}
{"action":"advance","value":20}
{"action":"scroll","target":"@0.0","value":100}
{"action":"advance","value":200}
{"action":"scroll","target":"@0.0","value":60}
{"action":"advance","value":200}
{"action":"sample","value":4}
{"action":"scroll","target":"@0.0","value":900}
{"action":"advance","value":1000}
"#;
    let reports = drive(page, steps);
    let places = reports.iter().map(|report| ["p0", "p1", "p2"].map(|id| frame(report, id)[0]));
    let still = [0, 400, 400];
    let first = [-400, 0, 400];
    let turned = [-120, 280, 280];
    let half = [-100, 300, 300];
    let further = [-160, 240, 240];
    assert_eq!(
        places.collect::<Vec<_>>(),
        [still, turned, turned, still, half, half, further, further, first, [-800, -400, 0], [-400, -400, 0]]
    );
    let told = reports.iter().map(|report| names(report, "events").len()).collect::<Vec<_>>();
    assert_eq!(told, [0, 1, 0, 1, 1, 0, 1, 0, 1, 1, 1]);
    assert_eq!(names(&reports[8], "changed"), ["page", "log"]);
    let log = row(reports.last().unwrap(), "log").field("text").text();
    assert_eq!(log, "2 [0.3, false, 0, true, 0.25, false, 0.4, false, 1, true, 2, false, 2, true]");
}

#[test]
fn views_on_a_panel_of_a_scene_are_where_the_scene_shows_them_and_take_taps_there() {
    let page = r#"state turned = false
Scene3D(camera: .perspective(fov: 60, position: [0, 0, 4], target: [0, 0, 0])) {
    Panel3D(.texture, width: 1) {
        ZStack(alignment: .topLeading) {
            Rect().background("red").frame(width: 100, height: 100)
            Button("Go").onTap { turned = !turned; emit("go") }.id("go")
        }.frame(width: 100, height: 100)
    }.position([turned ? 0.5 : -0.5, 0.5, 0]).id("left")
    Panel3D(width: 1) {
        Rect().background("blue").frame(width: 100, height: 100).id("card").onTap { emit("card") }
    }.position([0.5, -0.8, 0]).rotation([0, 60, 0])
}.id("scene")"#;
    let steps = r#"{}
{"action":"tap","target":"@0.1.0"}
{"action":"tap","target":"@0.0.0.1"}
{"action":"advance","value":500}
{"action":"tap","target":"@0.0.0.1"}
"#;
    let reports = drive(page, steps);
    let told = reports.iter().map(|report| (frame(report, "left"), names(report, "events"))).collect::<Vec<_>>();
    let [left, right] = [vec![48, 198, 151, 151], vec![199, 198, 151, 151]];
    let [none, card, go] = [vec![], vec!["card".to_owned()], vec!["go".to_owned()]];
    assert_eq!(told, [(left.clone(), none.clone()), (left.clone(), card), (right.clone(), go.clone()), (right, none), (left, go)]);
    assert!(reports.iter().all(|report| frame(report, "card") == [246, 382, 59, 177]));
}
