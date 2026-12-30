use super::*;

const FARM: &str = r#"
import g3d
state layout = [[0, 0, 12, 1], [6, 6, 1.5]]
state route = []
state ok = false
state spot = []
on go(x, z) {
    route = g3d.path("farm", [-8, -8], [x, z], 0.3) ?? []
    ok = g3d.reachable("farm", [-8, -8], [x, z], 0.3) ?? false
    spot = g3d.nearestFree("farm", [x, z], 0.3) ?? []
}
Scene3D(camera: .perspective(position: [0, 14, 14])) {
    NavGrid("farm", origin: [-10, -10], size: [20, 20], cell: 0.5, blocked: layout, open: [[0, 0, 1.6, 3]])
    Mesh(.plane).size([20, 1, 20])
}.frame(height: 200)
"#;

fn spot(found: &Found) -> [f64; 2] {
    let items = found.list();
    assert_eq!(items.len(), 2);
    [0, 1].map(|i| items[i].number())
}

fn way(found: &Found) -> Vec<[f64; 2]> {
    found.list().iter().map(spot).collect()
}

fn crossing(way: &[[f64; 2]]) -> f64 {
    let ends = way
        .windows(2)
        .find(|ends| (ends[0][1] < 0.) != (ends[1][1] < 0.))
        .unwrap();
    let ([x, z], [to, end]) = (ends[0], ends[1]);
    x + (to - x) * -z / (end - z)
}

fn goes_round_the_wall(way: &[[f64; 2]]) {
    assert_eq!((way[0], way[way.len() - 1]), ([-8., -8.], [-2., 8.]));
    let x = crossing(way);
    assert!(x < -6.2 || x.abs() < 0.5, "{x}");
}

fn ask(game: &Game<'_>, name: &str, grid: &str, from: &[f64], to: &[f64], radius: Option<f64>) -> Found {
    let (from, to) = (numbers(from), numbers(to));
    let mut arguments = vec![Input::Text(grid), Input::List(&from), Input::List(&to)];
    arguments.extend(radius.map(Input::Double));
    game.ask(name, &arguments)
}

#[test]
fn a_handler_gets_a_route_around_the_layout_and_follows_its_changes() {
    let bytes = compile(FARM);
    let mut game = Game::open(&bytes, Trust::User);
    game.send("go", &numbers(&[-2., 8.]));
    goes_round_the_wall(&way(&game.state("route")));
    assert_eq!(game.state("ok"), Flag(true));
    assert_eq!(spot(&game.state("spot")), [-2., 8.]);

    for (tree, goal) in [(6., [-2., 8.]), (5.5, [-2., 8.]), (6., [6., 6.])] {
        let (wall, tree) = (numbers(&[0., 0., 20., 1.]), numbers(&[tree, 6., 1.5]));
        game.set("layout", Input::List(&[Input::List(&wall), Input::List(&tree)]));
        game.send("go", &numbers(&goal));
        near(crossing(&way(&game.state("route"))), 0., 0.5);
    }

    let from_the_tree = |[x, z]: [f64; 2]| (x - 6.).hypot(z - 6.);
    assert_eq!(game.state("ok"), Flag(false));
    assert!(from_the_tree(spot(&game.state("spot"))) > 1.75);
    let end = from_the_tree(*way(&game.state("route")).last().unwrap());
    assert!(end > 1.75 && end < 2.6, "{end}");
}

#[test]
fn a_grid_takes_records_and_points_of_three_numbers() {
    let records = r#"[["x": 0, "z": 0, "w": 1, "d": 12, "rot": 90], ["x": 6, "z": 6, "r": 1.5]]"#;
    let source = FARM.replace("[[0, 0, 12, 1], [6, 6, 1.5]]", records);
    assert!(source.contains(records));
    let bytes = compile(&source);
    let game = Game::open(&bytes, Trust::User);
    let route = ask(&game, "g3d.path", "farm", &[-8., 0., -8.], &[-2., 8.], Some(0.3));
    goes_round_the_wall(&way(&route));
    assert_eq!(ask(&game, "g3d.path", "nope", &[0., 0.], &[1., 1.], None), Nil);
    assert_eq!(ask(&game, "g3d.path", "farm", &[0.], &[1., 1.], None), Nil);
    assert_eq!(ask(&game, "g3d.reachable", "farm", &[-8., -8.], &[8., -8.], None), Flag(true));
}

#[test]
fn an_untrusted_page_gets_no_huge_grid_and_a_limited_number_of_routes() {
    let huge = FARM.replace("size: [20, 20], cell: 0.5", "size: [400, 400], cell: 0.5");
    assert!(huge.contains("size: [400, 400]"));
    let bytes = compile(&huge);
    let game = Game::open(&bytes, Trust::Untrusted);
    assert_eq!(ask(&game, "g3d.path", "farm", &[-8., -8.], &[8., 8.], None), Nil);
    let bytes = compile(FARM);
    let game = Game::open(&bytes, Trust::Untrusted);
    let began = std::time::Instant::now();
    let answered = (0..400)
        .map(|i| [f64::from(i % 16) - 8., 8.])
        .filter(|goal| ask(&game, "g3d.path", "farm", &[-8., -8.], goal, Some(0.3)) != Nil)
        .count() as f64;
    assert!(answered < 400., "{answered}");
    let limit = 120. * (1. + began.elapsed().as_secs_f64());
    assert!(answered > 20. && answered <= limit, "{answered} of {limit}");
}
