#![forbid(unsafe_code)]

use loom_gpui::runtime_render::{DesktopMeasurer, DesktopPictures, NativePage, with_glyphs};
use loom_render::{
    runtime::Blanked,
    Frame, TableRange,
    list::{Command, DisplayList, Surface},
    picture_layer::PictureLayer,
    scene_drawing::SceneDrawing,
    software::{GlyphSource, paint_on_background},
};
use loom_tools::{
    runner::{
        Fonts, LayoutHost, previews,
        shot::{self, HostedShot, PageSnapshot},
    },
    scenario::Scenario,
};
use std::{cell::RefCell, process::ExitCode};

fn main() -> ExitCode {
    loom_tools::driver::with_deep_stack(run)
}

fn run() -> ExitCode {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    loom_tools::driver::run_with_desktop(
        &args,
        |command| {
            with_glyphs(|glyphs| {
                let page = RefCell::new(NativePage::default());
                command(
                    Fonts::Host(fonts),
                    Some(&|surface, snapshot, background| {
                        paint_page(&mut page.borrow_mut(), surface, snapshot, glyphs, background, false)
                    }),
                )
            })
        },
        |args| {
            shot::command_with_host(args, |shot| {
                hosted(shot, |shot, host, glyphs| {
                    let background = shot.background();
                    let blank = shot.blanks_protected();
                    shot.capture(host, |surface, snapshot| {
                        paint(surface, snapshot, glyphs, background, blank)
                    })
                })
            })
        },
        |args| {
            previews::command_with_host(args, |shot| {
                hosted(shot, |shot, host, glyphs| {
                    let background = shot.background();
                    shot.preview_raster(host, |surface, snapshot| {
                        paint(surface, snapshot, glyphs, background, false)
                    })
                })
            })
        },
    )
}

fn fonts(scenario: &Scenario) -> Box<dyn LayoutHost> {
    Box::new(measurer(scenario, HostedShot::BACKING))
}

fn measurer(scenario: &Scenario, backing: f64) -> DesktopMeasurer {
    let mut host = DesktopMeasurer::new(backing);
    host.proof(scenario.theme.as_deref() == Some("dark"));
    host
}

fn hosted<T>(
    shot: HostedShot<'_>,
    capture: impl FnOnce(HostedShot<'_>, &mut DesktopMeasurer, &dyn GlyphSource) -> Result<T, String>,
) -> Result<T, String> {
    with_glyphs(|glyphs| {
        let mut host = measurer(shot.scenario, shot.backing());
        capture(shot, &mut host, glyphs)
    })
}

fn paint(
    surface: Surface,
    snapshot: PageSnapshot<'_, '_>,
    glyphs: &dyn GlyphSource,
    background: Option<[f32; 4]>,
    blank: bool,
) -> Result<PictureLayer, String> {
    paint_page(&mut NativePage::default(), surface, snapshot, glyphs, background, blank)
}

fn paint_page(
    native: &mut NativePage,
    surface: Surface,
    snapshot: PageSnapshot<'_, '_>,
    glyphs: &dyn GlyphSource,
    background: Option<[f32; 4]>,
    blank: bool,
) -> Result<PictureLayer, String> {
    let blanked = if blank { Blanked::of(&snapshot)? } else { None };
    let snapshot = match &blanked {
        Some(blanked) => blanked.over(&snapshot),
        None => snapshot,
    };
    let prepared = match &blanked {
        Some(blanked) => native.blanked_scene(&snapshot, blanked)?,
        None => native.shot_scene(&snapshot)?,
    };
    let runtime = prepared.frame();
    let (width, height) = if background.is_some() {
        (snapshot.viewport.width, snapshot.viewport.height)
    } else {
        (surface.width.into(), surface.height.into())
    };
    let viewport = Frame {
        width,
        height,
        ..Frame::default()
    };
    let pixels = if let Some(scene) = snapshot.display.drawing() {
        let drawing = SceneDrawing::new(scene, viewport, runtime.resources, snapshot.display)
            .map_err(|error| format!("could not prepare screenshot: {error:?}"))?;
        paint_on_background(
            surface,
            drawing.list(),
            drawing.frame(runtime),
            glyphs,
            &DesktopPictures,
            background,
        )
    } else {
        let count = runtime.display.layers.len() as u32;
        let commands = [Command::Layers(TableRange { start: 0, count })];
        let list = DisplayList {
            commands: if count == 0 { &[] } else { &commands },
            ..Default::default()
        };
        paint_on_background(surface, list, runtime, glyphs, &DesktopPictures, background)
    };
    pixels.map_err(|error| format!("could not paint screenshot: {error:?}"))
}

#[test]
fn native_metrics_truncate_eighteen_wide_letters_in_both_themes_and_the_tree() {
    use loom_tools::{json, protocol::Fields, runner::drive};
    use std::fs;

    let file = std::env::temp_dir().join(format!("loom-width-{}.loom", std::process::id()));
    fs::write(
        &file,
        r#"VStack(spacing: 8) {
    Text("Illinois hill lilt till it fills").font(size: 15).lineLimit(1).frame(width: 220).id("narrow")
    Text("WWWWWWWWWWWWWWWWWW").font(size: 15).lineLimit(1).frame(width: 220).id("wide")
}.padding(8)"#,
    )
    .unwrap();
    let words = [file.to_str().unwrap(), "--json"].map(str::to_owned);
    let (tree, issues) = with_glyphs(|_| {
        let host = Fonts::Host(fonts);
        (drive::tree(&words, host), drive::validate(&words, host))
    });
    fs::remove_file(file).unwrap();
    let tree = json::parse(&tree.unwrap()).unwrap();
    let elements = tree.field("elements").as_list().unwrap();
    for (id, truncated) in [("wide", true), ("narrow", false)] {
        let text = elements.iter().find(|row| row.string("id") == Some(id)).unwrap();
        let metrics = text.field("measurement");
        assert_eq!(metrics.field("truncated").is_truthy(), truncated, "{id}");
        assert_eq!(metrics.field("availableWidth").as_double(), Some(220.));
    }
    let report = json::parse(&issues.unwrap()).unwrap();
    let themes = report.field("findings").as_list().unwrap().iter()
        .filter(|row| row.string("rule") == Some("truncation"))
        .map(|row| (row.string("element").unwrap(), row.string("theme").unwrap()))
        .collect::<Vec<_>>();
    assert_eq!(themes, [("wide", "light"), ("wide", "dark")]);
}

#[test]
fn only_a_tool_shot_leaves_a_protected_place_empty() {
    use std::fs;

    let folder = std::env::temp_dir().join(format!("loom-blank-{}", std::process::id()));
    fs::create_dir(&folder).unwrap();
    let source = folder.join("page.loom");
    let output = folder.join("page.png");
    let args = [source.display().to_string(), output.display().to_string()];
    let taken = |field: &str, value: &str| {
        fs::write(&source, format!("state code = \"{value}\"\nVStack {{\n    Text(\"Sign in\")\n    {field}.frame(width: 200, height: 24)\n}}\n")).unwrap();
        shot::command_with_host(&args, |shot| {
            hosted(shot, |shot, host, glyphs| {
                let background = shot.background();
                let blank = shot.blanks_protected();
                shot.capture(host, |surface, snapshot| {
                    let mut native = NativePage::default();
                    let strict = native.shot_scene(&snapshot).is_err();
                    assert_eq!(strict, field.contains("preventsCapture"), "{field}");
                    let blanked = Blanked::of(&snapshot)?.ok_or("nothing was withheld")?;
                    native.blanked_scene(&snapshot, &blanked)?;
                    assert_eq!(native.shot_scene(&snapshot).is_err(), strict, "{field}");
                    assert_eq!(NativePage::default().shot_scene(&snapshot).is_err(), strict, "{field}");
                    paint_page(&mut native, surface, snapshot, glyphs, background, blank)
                })
            })
        })
        .unwrap();
        fs::read(&output).unwrap()
    };
    for field in ["TextField(\"Password\", text: $code).secure()", "TextField(\"Password\", text: $code).preventsCapture()"] {
        assert!(taken(field, "") == taken(field, "correct horse"), "{field}");
    }
    taken("TextField(code).secretField(\"demo\")", "");
    fs::remove_dir_all(folder).unwrap();
}
