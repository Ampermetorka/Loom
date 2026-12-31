use crate::page::*;
use loom_compiler::{Document, Value};
use loom_runtime::{environment::Environment, model::{self, Trust}};

const FUNCTIONS: &str = r##"state farm = [:]
state now = 0

func plotsOf(f) = filter(f.plots, p => p.visible != false)
func cropTint(f, p) = p.crop == "wheat" ? (f.weather == "rain" ? "#AAAA00" : "#FFFF00") : (p.crop == "corn" ? (f.season == "winter" ? "#886600" : "#FFAA00") : (p.stage > 2 ? "#00AA00" : "#006600"))
func sceneLight(f) = f.weather == "rain" ? 0.6 : (f.season == "winter" ? 0.8 : (f.season == "autumn" ? 0.9 : 1.0))
func crowsOf(f) = filter(f.crows ?? [], c => c.alive != false)
func ownerLabel(f) = f.me != nil && f.owner == f.me.id ? "home of " + f.me.name : "visiting " + (f.owner ?? "?")
func hudCoins(f) = "$" + str(f.me?.coins ?? 0) + " · " + str(count(f.me?.inventory?.seeds ?? []))
func hudLevel(f) = "L" + str(f.me?.level ?? 1) + " " + str(floor((f.me?.xp ?? 0) * 100 / max(1, f.catalog?.levelXp ?? 100))) + "%"
func catalogItems(f) = map(f.catalog?.items ?? [], it => [it.id, it.name, it.price, it.stock])
func windowTitle(f) = f.view == "shop" ? "Shop (" + str(count(f.catalog?.items ?? [])) + ")" : f.view
func rowMark(f, k) = k == f.sel ? ">" : " "
func farmCalm(f) = [...f, "sel": nil, "hover": nil, "scroll": nil]
"##;

const COMPONENTS: &str = r##"component FarmScene(f, t) {
    let g = f
    let light = sceneLight(g)
    let plots = plotsOf(g)
    ZStack {
        for p in plots key p.id {
            ZStack {
                Rect().frame(width: 10 + p.x, height: 10 + p.y).background(cropTint(g, p)).opacity(light).id("plot:" + p.id)
                Text(p.crop + " " + str(p.stage)).opacity(light).id("plotlabel:" + p.id)
                Rect().frame(width: 4, height: 4 + p.stage).offset(x: p.x, y: p.y).background(g.weather == "rain" ? "#0000FF" : "#FFFFFF")
            }
        }
        for c in crowsOf(g) key c.id {
            Circle().frame(width: c.size, height: c.size).offset(x: c.x + t, y: c.y)
        }
        Text(ownerLabel(g)).id("owner")
    }
}
component FarmHud(f) {
    let g = f
    let me = g.me
    HStack {
        Text(hudCoins(g)).id("coins")
        Text(hudLevel(g)).id("level")
        Text(me?.name ?? "").id("name")
        Text(g.weather).id("weather")
    }
}
component FarmWindow(f) {
    let items = catalogItems(f)
    VStack {
        Text(windowTitle(f)).id("title")
        ScrollView {
            VStack {
                for it, k in items key it[0] {
                    HStack {
                        Text(it[1]).id("item:" + it[0])
                        Text(str(it[2])).background(k == f.sel ? "#333333" : "#000000")
                        Text(rowMark(f, k)).id("mark:" + it[0])
                    }
                }
            }
        }
    }
}
"##;

fn farms() -> [(&'static str, Document); 3] {
    let plain = COMPONENTS.replace("    let g = f\n", "").replace("(g)", "(f)").replace("(g, p)", "(f, p)").replace("g.", "f.");
    let view = |scene: &str| {
        format!("VStack {{\n    {scene}\n    if farm.view == \"shop\" {{ FarmWindow(f: farm) }}\n}}")
    };
    let page = |components: &str, scene: &str| compile(&format!("{FUNCTIONS}{components}{}", view(scene)));
    [
        ("plain", page(&plain, "FarmScene(f: farm, t: now)\n    FarmHud(f: farm)")),
        ("aliased", page(COMPONENTS, "let shown = farm\n    FarmScene(f: shown, t: now)\n    FarmHud(f: shown)")),
        ("calm", page(&plain, "let f3 = farmCalm(farm)\n    FarmScene(f: f3, t: now)\n    FarmHud(f: f3)")),
    ]
}

#[derive(Clone, Copy)]
struct Farm {
    plots: i64,
    items: i64,
    sel: i64,
    coins: i64,
    weather: &'static str,
    stage: i64,
    hover: i64,
}

const FARM: Farm = Farm { plots: 60, items: 40, sel: 0, coins: 100, weather: "sun", stage: 1, hover: -1 };

impl Farm {
    fn value(self) -> Value {
        let plots = (0..self.plots).map(|i| {
            record([
                ("id", format!("p{i}").as_str().into()),
                ("x", (i % 10 * 12).into()),
                ("y", (i / 10 * 12).into()),
                ("crop", ["wheat", "corn", "beet"][(i % 3) as usize].into()),
                ("stage", if i == 7 { self.stage } else { 1 + i % 4 }.into()),
            ])
        });
        let crows = (0..6).map(|i| record([("id", format!("c{i}").as_str().into()), ("x", (i * 20).into()), ("y", 5.into()), ("size", (6 + i).into())]));
        let items = (0..self.items).map(|i| {
            record([("id", format!("i{i}").as_str().into()), ("name", format!("Item {i}").as_str().into()), ("price", (10 + i).into()), ("stock", (i % 7).into())])
        });
        let me = record([
            ("id", "me".into()),
            ("name", "Pepe".into()),
            ("coins", self.coins.into()),
            ("level", 4.into()),
            ("xp", 40.into()),
            ("inventory", record([("seeds", list(["wheat", "corn"]))])),
        ]);
        record([
            ("me", me),
            ("owner", "me".into()),
            ("plots", list(plots)),
            ("crows", list(crows)),
            ("catalog", record([("items", list(items)), ("levelXp", 120.into())])),
            ("view", "shop".into()),
            ("weather", self.weather.into()),
            ("season", "summer".into()),
            ("sel", self.sel.into()),
            ("hover", self.hover.into()),
            ("scroll", (self.sel * 22).into()),
        ])
    }
}

type Shown = (Option<u32>, u32, Vec<(u16, Value)>, Vec<Value>);

fn shown(page: &Page) -> Vec<Shown> {
    let (session, values) = (&page.session, page.session.values());
    (0..session.instances().len())
        .map(|at| {
            let instance = session.instances()[at];
            let properties = instance.properties.slice(session.properties()).unwrap().iter().map(|property| (property.key, read(values, property.value)));
            let locals = session.instance_locals(at as u32).unwrap().iter().map(|&value| match value {
                model::Value::Record(_) | model::Value::List(_) => Value::Null,
                value => read(values, value),
            });
            (instance.parent, instance.node.0, properties.collect(), locals.collect())
        })
        .collect()
}

fn open(document: &Document, trust: Trust, farm: Farm) -> Page {
    Page::open(document, trust, &[("farm", farm.value())], &[], Environment::default())
}

#[test]
fn a_farm_that_changes_shows_what_a_new_page_shows() {
    let changes: [(&str, Farm); 8] = [
        ("sel", Farm { sel: 3, ..FARM }),
        ("coins", Farm { sel: 3, coins: 250, ..FARM }),
        ("weather", Farm { sel: 3, coins: 250, weather: "rain", ..FARM }),
        ("stage", Farm { sel: 3, coins: 250, weather: "rain", stage: 9, ..FARM }),
        ("hover", Farm { sel: 3, coins: 250, weather: "rain", stage: 9, hover: 4, ..FARM }),
        ("plots", Farm { plots: 30, sel: 3, coins: 250, weather: "rain", stage: 9, hover: 4, ..FARM }),
        ("items", Farm { plots: 30, items: 12, sel: 11, coins: 250, weather: "rain", stage: 9, hover: 4 }),
        ("all", Farm { plots: 61, items: 41, sel: 0, coins: 1, weather: "sun", stage: 2, hover: -1 }),
    ];
    for (name, document) in farms() {
        for trust in [Trust::App, Trust::Untrusted] {
            let mut page = open(&document, trust, FARM);
            for (label, farm) in changes {
                page.set("farm", farm.value());
                assert!(shown(&page) == shown(&open(&document, trust, farm)), "{name} {trust:?} after {label}");
            }
        }
    }
}

#[test]
fn choosing_another_item_of_a_farm_costs_the_same_each_time() {
    for (name, document) in farms() {
        let mut page = open(&document, Trust::App, FARM);
        let costs: Vec<_> = (1..=40)
            .map(|k| {
                let before = page.session.evaluations();
                page.set("farm", Farm { sel: k * 7 % 40, ..FARM }.value());
                page.session.evaluations() - before
            })
            .collect();
        assert!(shown(&page) == shown(&open(&document, Trust::App, FARM)), "{name}");
        assert!(costs[1..39].iter().all(|cost| *cost == costs[1]), "{name}: {costs:?}");
        assert!(costs[1] < shown(&page).len() as u64, "{name}: {costs:?}");
    }
}
