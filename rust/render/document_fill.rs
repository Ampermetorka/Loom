use super::{
    Batch, Canvas, DisplayList, Draw, Error, Painter, Picture, Shell, host::soft, list, placement,
    shape,
};
use loom_render::scene_drawing::SceneDrawing;

#[path = "shader_blob.rs"]
mod shader_blob;

enum Source {
    Document(u32),
    Raster(u32),
    Blob,
    Instances(SceneDrawing),
}

fn raster(
    batch: &Batch<'_>,
    canvas: Canvas,
    shell: Shell,
    program: &super::drawing::SceneShader,
    kind: u32,
) {
    use crate::desktop::shader::{loom_shader_argument, loom_shader_paint};

    let frame = canvas.t.bounds(shell.frame);
    let [ix, iy, iw, ih] = placement(frame);
    if iw <= 0. || ih <= 0. {
        return;
    }
    let radii = shell.radii.map(|r| r * canvas.t.magnitude());
    let paint = |bounds, corners: [f64; 4], alpha: f64| {
        let [x, y, w, h] = placement(bounds);
        let [a, b, c, d] = corners.map(|r| r as f32);
        for [u, v, z, t] in program.arguments {
            loom_shader_argument(u, v, z, t);
        }
        loom_shader_paint(
            kind,
            program.seconds,
            x,
            y,
            w,
            h,
            ix,
            iy,
            iw,
            ih,
            a,
            b,
            c,
            d,
            alpha as f32,
        );
    };
    if batch.depth == 0 {
        return paint(frame, radii, canvas.alpha);
    }
    let scale = super::stage(|s| f64::from(s.scale));
    let whole = super::Edges::frame(frame).device(scale, false);
    let mut view = super::RoundedRect {
        rect: whole,
        radii: radii.map(|r| r * scale),
        smooth: shell.smooth,
    };
    let clips = &batch.clips[..batch.depth];
    let mut exact = true;
    for clip in clips {
        let (cut, fits) = clip.quad(view);
        view = cut;
        exact &= fits;
    }
    if !view.rect.positive() {
        return;
    }
    if !exact && soft::loom_turn_begin() {
        paint(frame, radii, 1.);
        for clip in clips {
            let shape = clip.points(scale);
            let [x, y, w, h] = placement(shape.frame);
            let [a, b, c, d] = shape.radii;
            soft::loom_turn_clip(x, y, w, h, a, b, c, d);
        }
        if soft::loom_turn_end(1., 0., 0., 1., 0., 0., canvas.alpha as f32) {
            return;
        }
    }
    let shown = if view.rect == whole {
        frame
    } else {
        view.rect.points(scale)
    };
    paint(shown, view.radii.map(|r| r / scale), canvas.alpha);
}

impl Painter<'_> {
    pub(super) fn document_fill(
        &self,
        batch: &mut Batch<'_>,
        canvas: Canvas,
        instance: u32,
        shell: Shell,
        shader: u32,
    ) -> Result<(), Error> {
        let program = self
            .scene
            .shaders
            .get(shader as usize)
            .ok_or(Error::Index)?;
        let source = match self.frame.resources.scene_picture(instance) {
            Some(handle) => Source::Document(handle),
            None if program.instances.is_some() => {
                let text = self.frame.resources.shader_text(instance).unwrap_or_default();
                Source::Instances(SceneDrawing::instances(program, shell, text))
            }
            None => match &*program.name {
                "gradient" => Source::Raster(0),
                "aurora" => Source::Raster(1),
                "meshGradient" => Source::Raster(2),
                "blob" => Source::Blob,
                _ => return Ok(()),
            },
        };
        let paint = |batch: &mut Batch<'_>, shell: Shell, alpha: f64| {
            let handle = match source {
                Source::Document(handle) => handle,
                Source::Instances(ref drawing) => return list(batch, canvas, drawing.list(), alpha),
                Source::Raster(kind) => {
                    raster(batch, Canvas { alpha, ..canvas }, shell, program, kind);
                    return Ok(());
                }
                Source::Blob => {
                    shader_blob::paint(
                        &program.arguments,
                        program.seconds,
                        shell,
                        Canvas { alpha, ..canvas },
                    );
                    return Ok(());
                }
            };
            let picture = Picture {
                handle,
                time: 0.,
                shape: shape(shell),
                image: shell.frame,
                tint: None,
                opacity: alpha as f32,
                grows: 0.,
            };
            list(
                batch,
                canvas,
                DisplayList {
                    commands: &[Draw::Picture(0)],
                    pictures: &[picture],
                    ..Default::default()
                },
                1.,
            )
        };
        let scale = super::stage(|s| s.scale);
        let visible = || program.blurs.iter().filter(|p| p.radius[0].max(p.radius[1]) * scale > 0.01);
        if visible().next().is_some() && canvas.t.straight() {
            let [x, y, w, h] = placement(canvas.t.bounds(shell.frame));
            let [a, b, c, d] = shell.radii.map(|r| (r * canvas.t.magnitude()) as f32);
            soft::loom_fill_begin(x, y, w, h);
            let plain = Shell {
                radii: [0.; 4],
                ..shell
            };
            let result = match source {
                Source::Document(_) => paint(batch, plain, 1.),
                _ => super::unclipped(batch, |batch| paint(batch, plain, 1.)),
            };
            for pass in visible() {
                let [left, top, width, height] = pass.within;
                soft::loom_fill_pass(
                    pass.radius[0],
                    pass.radius[1],
                    pass.flags,
                    left,
                    top,
                    width,
                    height,
                    pass.scale[0],
                    pass.scale[1],
                );
            }
            let ready = soft::loom_fill_end(
                x,
                y,
                w,
                h,
                a,
                b,
                c,
                d,
                canvas.alpha as f32,
                shell.frame.width as f32,
                shell.frame.height as f32,
            );
            result?;
            if ready {
                return Ok(());
            }
        }
        paint(batch, shell, canvas.alpha)
    }
}
