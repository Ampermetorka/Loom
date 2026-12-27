#![forbid(unsafe_code)]

use loom_gpui::runtime_render::{DesktopMeasurer, DesktopPictures, NativePage, with_glyphs};
use loom_render::{
    Frame, TableRange,
    list::{Command, DisplayList},
    scene_drawing::SceneDrawing,
    software::paint_with_pictures,
};
use loom_tools::runner::shot::{HostedShot, command_with_host};
use std::process::ExitCode;

fn main() -> ExitCode {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    loom_tools::driver::run_with_shot(&args, |shot_args| {
        command_with_host(shot_args, |shot| {
            with_glyphs(|glyphs| {
                let mut host = DesktopMeasurer::new(HostedShot::BACKING);
                host.proof(shot.scenario.theme.as_deref() == Some("dark"));
                shot.capture(&mut host, |surface, snapshot| {
                    let mut native = NativePage::default();
                    let prepared = native.proof_scene(&snapshot)?;
                    let runtime = prepared.frame();
                    let viewport = Frame {
                        width: surface.width.into(),
                        height: surface.height.into(),
                        ..Frame::default()
                    };
                    let pixels = if let Some(scene) = snapshot.display.drawing() {
                        let drawing =
                            SceneDrawing::new(scene, viewport, runtime.resources, snapshot.display)
                                .map_err(|error| {
                                    format!("could not prepare screenshot: {error:?}")
                                })?;
                        paint_with_pictures(
                            surface,
                            drawing.list(),
                            drawing.frame(runtime),
                            Some(glyphs),
                            &DesktopPictures,
                        )
                    } else {
                        let count = runtime.display.layers.len() as u32;
                        let commands = [Command::Layers(TableRange { start: 0, count })];
                        let list = DisplayList {
                            commands: if count == 0 { &[] } else { &commands },
                            ..Default::default()
                        };
                        paint_with_pictures(surface, list, runtime, Some(glyphs), &DesktopPictures)
                    };
                    pixels.map_err(|error| format!("could not paint screenshot: {error:?}"))
                })
            })
        })
    })
}
