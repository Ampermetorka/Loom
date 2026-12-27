use super::{
    Prepared, Screen,
    drive::{bounds, everything, validation},
    prepare, registry, sites,
};
use crate::{
    Record, Value,
    arguments::{Arguments, Configured, OPTIONS},
    check::Environment,
    files,
    protocol::{encode, object, printed},
    scenario::{Scenario, Scenarios},
};
use loom_render::{
    Frame,
    list::Surface,
    picture_layer::PictureLayer,
    runtime::{Display, Grid},
    scene_drawing::SceneDrawing,
    software::{PaintError, paint},
};
use loom_runtime::{display::Scene, layout::page::TextHost, page::Snapshot as PageSnapshot};
use std::{
    fs,
    io::{ErrorKind, Write},
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicU64, AtomicUsize, Ordering},
};

mod png;

pub struct Snapshot {
    pub width: u32,
    pub height: u32,
    pub png: Vec<u8>,
    inspection: Option<Inspection>,
}

struct Inspection {
    tree: String,
    layout: String,
}

pub fn capture(file: &Path, env: &Environment, scenario: &Scenario) -> Result<Snapshot, String> {
    let libraries = registry(file, env)?;
    let page = prepare_capture(file, env, &libraries, false)?;
    capture_page(&page, scenario, false)
}

fn prepare_capture<'a>(
    file: &Path,
    env: &'a Environment,
    libraries: &'a loom_compiler::libraries::Libraries,
    include_tree: bool,
) -> Result<Prepared<'a>, String> {
    let source = fs::read_to_string(file).map_err(|error| error.to_string())?;
    let root = files::module_root(file);
    let resolve = |name: &str, from: Option<&str>| env.resolve(root, name, from);
    let options = loom_compiler::Options {
        libraries,
        trust: env.trust,
        prelude: env.prelude.as_ref(),
        resolver: Some(&resolve),
        source_id: file.to_str(),
        lints: false,
        pixels: false,
    };
    let source = source.trim_start_matches('\u{feff}');
    let compiled = if include_tree {
        files::compile_symbols(file, source, &options)
    } else {
        files::compile_file(source, &options, false)
    }
    .map_err(|error| error.to_string())?;
    let source_sites = include_tree.then(|| {
        sites(&compiled, |module| {
            let path = module.map_or(file, Path::new);
            let relative = file
                .parent()
                .and_then(|folder| path.strip_prefix(folder).ok());
            relative.unwrap_or(path).display().to_string()
        })
    });
    let mut page = prepare(
        compiled.document,
        libraries,
        env,
        compiled.document_functions,
    )?;
    if let Some(sites) = source_sites {
        page.sites = sites;
    }
    Ok(page)
}

fn capture_page(
    page: &Prepared<'_>,
    scenario: &Scenario,
    include_tree: bool,
) -> Result<Snapshot, String> {
    scenario.validate(&page.compiled, page.registry)?;
    Screen::run(page, scenario, |screen| {
        for action in &scenario.actions {
            screen.action(action)?;
        }
        let size = screen.viewport.size;
        let frame = Frame {
            width: size.width,
            height: size.height,
            ..Frame::default()
        };
        let surface = Surface {
            width: size.width as f32,
            height: size.height as f32,
            scale: 2.,
            effects: true,
        };
        let grid = Grid {
            backing: f64::from(surface.scale),
            ..Grid::default()
        };
        let mut scene = Scene::default();
        screen.snapshot_scene(grid, &mut scene);
        let drawing = SceneDrawing::new(&scene, frame, &(), &Display::default())
            .map_err(|error| format!("could not prepare screenshot: {error:?}"))?;
        let image =
            paint(surface, drawing.list(), &drawing.content).map_err(|error| match error {
                PaintError::Unsupported(feature) => format!("screenshot cannot draw {feature}"),
                PaintError::Invalid(error) => format!("could not draw screenshot: {error:?}"),
            })?;
        snapshot(&image, screen, include_tree)
    })
}

fn snapshot(
    image: &PictureLayer,
    screen: &mut Screen<'_>,
    include_tree: bool,
) -> Result<Snapshot, String> {
    let area = image.area();
    let width = (area.columns.end - area.columns.start) as u32;
    let height = (area.rows.end - area.rows.start) as u32;
    let png = png::encode(width, height, image.bgra()).ok_or("could not encode screenshot PNG")?;
    let inspection = include_tree.then(|| inspect(screen)).transpose()?;
    Ok(Snapshot {
        width,
        height,
        png,
        inspection,
    })
}

fn inspect(screen: &mut Screen<'_>) -> Result<Inspection, String> {
    let rows = everything(screen, true)?;
    let layout = validation::validate(screen, &rows, bounds(screen));
    let tree = rows.into_iter().map(|row| snapshot_row(&row.fields));
    Ok(Inspection {
        tree: printed(&Value::list(tree.collect())),
        layout: printed(&Value::list(
            layout.iter().map(|issue| issue.value()).collect(),
        )),
    })
}

fn snapshot_row(row: &Value) -> Value {
    let Some(fields) = row.as_record() else {
        return Value::Record(Record::empty());
    };
    let mut selected = Record::from_pairs(
        fields
            .iter()
            .filter(|(name, _)| {
                matches!(
                    name.as_ref(),
                    "id" | "kind"
                        | "path"
                        | "frame"
                        | "text"
                        | "visible"
                        | "label"
                        | "role"
                        | "more"
                )
            })
            .map(|(name, value)| (name.clone(), value.clone())),
    );
    if let Some(style) = fields.get("style").and_then(Value::as_record) {
        let details = style
            .iter()
            .filter(|(name, _)| !name.ends_with("From"))
            .map(|(name, value)| (name.clone(), value.clone()));
        selected.set("style", Value::Record(Record::from_pairs(details)));
    }
    Value::Record(selected)
}

pub fn command(args: &[String]) -> Result<String, String> {
    command_using(args, capture_page)
}

pub fn command_with_host(
    args: &[String],
    mut capture: impl FnMut(HostedShot<'_>) -> Result<Snapshot, String>,
) -> Result<String, String> {
    command_using(args, |page, scenario, include_tree| {
        capture(HostedShot {
            page,
            scenario,
            include_tree,
        })
    })
}

pub struct HostedShot<'a> {
    page: &'a Prepared<'a>,
    pub scenario: &'a Scenario,
    include_tree: bool,
}

impl HostedShot<'_> {
    pub const BACKING: f64 = 2.;

    pub fn capture(
        self,
        host: &mut impl TextHost,
        paint: impl FnOnce(Surface, PageSnapshot<'_, '_>) -> Result<PictureLayer, String>,
    ) -> Result<Snapshot, String> {
        static NEXT_ID: AtomicU64 = AtomicU64::new(0);
        let Self {
            page,
            scenario,
            include_tree,
        } = self;
        scenario.validate(&page.compiled, page.registry)?;
        Screen::run_measured(page, scenario, host, Self::BACKING, |screen| {
            for action in &scenario.actions {
                screen.action(action)?;
            }
            let size = screen.viewport.size;
            let surface = Surface {
                width: size.width as f32,
                height: size.height as f32,
                scale: Self::BACKING as f32,
                effects: true,
            };
            surface
                .validate()
                .map_err(|error| format!("invalid screenshot surface: {error:?}"))?;
            let grid = Grid {
                backing: Self::BACKING,
                ..Grid::default()
            };
            let mut display = Display::default();
            screen.draw_at(grid, &mut display);
            if !display.is_complete() {
                return Err("could not prepare complete screenshot display".into());
            }
            let session_id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
            let frame = PageSnapshot {
                session_id,
                seconds: screen.seconds(),
                moves_on: false,
                pager_turns: &[],
                resources: 0,
                revision: screen.runtime.revision(),
                session: &screen.runtime,
                layout: &screen.viewport.page,
                display: &display,
                access: &[],
                viewport: size,
                tooltip: None,
            };
            snapshot(&paint(surface, frame)?, screen, include_tree)
        })
    }
}

fn command_using(
    args: &[String],
    mut capture: impl FnMut(&Prepared<'_>, &Scenario, bool) -> Result<Snapshot, String>,
) -> Result<String, String> {
    let mut options = OPTIONS.to_vec();
    options.extend(["--scenario", "--all"]);
    let parsed = Arguments::parse("shot", args, &options, &["--dark", "--rtl"])?;
    let all = parsed.values.get("--all");
    let selected = parsed.values.get("--scenario").copied();
    let dark = parsed.flags.contains("--dark");
    let rtl = parsed.flags.contains("--rtl");
    parsed.require("shot", if all.is_some() { 1..=1 } else { 2..=2 })?;
    if all.is_some() && (selected.is_some() || dark) {
        return Err(
            "--all renders every scenario in both themes; leave out --scenario and --dark".into(),
        );
    }
    let include_tree = std::env::var("LOOM_SHOT_TREE").as_deref() == Ok("1");
    let configured = parsed.runtime_environment()?;
    let file = files::screen(configured.root.as_deref(), parsed.words[0])
        .ok_or_else(|| format!("screen or path not found: {}", parsed.words[0]))?;
    let protected = if include_tree {
        protected_inputs(&file, &parsed, &configured)
    } else {
        Vec::new()
    };
    let scenarios = Scenarios::load(&file)?;
    let render = |name, dark| -> Result<Scenario, String> {
        let mut scenario = scenarios.resolve(name)?.clone();
        if dark {
            scenario.theme = Some("dark".into());
        }
        if rtl {
            scenario.direction = Some("rtl".into());
        }
        Ok(scenario)
    };
    if let Some(folder) = all {
        let folder = output_path(folder)?;
        let stem = file
            .file_stem()
            .and_then(|stem| stem.to_str())
            .ok_or("invalid screen name")?;
        let mut outputs = Vec::new();
        for scenario_name in scenarios.names() {
            let scenario = render(scenario_name, false)?;
            let themes = if scenario.theme.is_some() {
                &[false][..]
            } else {
                &[false, true][..]
            };
            for &dark in themes {
                let filename = format!(
                    "{stem}-{scenario_name}{}{}.png",
                    if dark { "-dark" } else { "" },
                    if rtl { "-rtl" } else { "" },
                );
                let path = Path::new(&filename);
                if path.file_name() != Some(path.as_os_str()) || filename.contains(['/', '\\']) {
                    return Err(format!("invalid output name for scenario {scenario_name}"));
                }
                let scenario = render(scenario_name, dark)?;
                let theme = scenario.theme.as_deref().unwrap_or("light");
                let owner = format!("scenario {scenario_name:?} ({theme})");
                outputs.push((filename, scenario, owner));
            }
        }
        let libraries = registry(&file, &configured.env)?;
        let page = prepare_capture(&file, &configured.env, &libraries, include_tree)?;
        fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
        for (filename, _, _) in &outputs {
            for path in output_paths(&folder.join(filename), include_tree) {
                check_output(&path, &protected)?;
            }
        }
        let stage = OutputStage::new(&folder)?;
        for (filename, _, owner) in &outputs {
            let path = stage.0.join(filename);
            match fs::File::create_new(&path) {
                Ok(mut file) => file
                    .write_all(owner.as_bytes())
                    .map_err(|error| format!("{filename}: {error}"))?,
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {
                    let previous =
                        fs::read_to_string(path).map_err(|error| format!("{filename}: {error}"))?;
                    return Err(format!(
                        "shot --all would write {filename} for both {previous} and {owner}. Rename one of the scenarios."
                    ));
                }
                Err(error) => return Err(format!("{filename}: {error}")),
            }
        }
        for (filename, scenario, _) in &outputs {
            stage.write_shot(
                Path::new(filename),
                &capture(&page, scenario, include_tree)?,
            )?;
        }
        let mut written = Vec::new();
        for (filename, _, _) in &outputs {
            let path = folder.join(filename);
            stage.publish_shot(Path::new(filename), &path, include_tree)?;
            written.push(Value::string(&path.to_string_lossy()));
        }
        if parsed.json {
            return Ok(encode(&object([
                ("ok", Value::Bool(true)),
                ("png", Value::list(written)),
            ])));
        }
        let names = outputs
            .iter()
            .map(|(name, _, _)| format!("  {name}"))
            .collect::<Vec<_>>();
        return Ok(format!(
            "Rendered {} shots into {}:\n{}",
            outputs.len(),
            folder.display(),
            names.join("\n")
        ));
    }

    let name = selected.unwrap_or("default");
    let scenario = render(name, dark)?;
    let destination = parsed.words[1];
    if matches!(
        destination.rsplit(std::path::is_separator).next(),
        Some("" | "." | "..")
    ) {
        return Err("the output path must name a file".into());
    }
    let path = output_path(destination)?;
    let source = file.canonicalize().ok();
    if source.is_some()
        && output_paths(&path, include_tree).any(|output| output.canonicalize().ok() == source)
    {
        return Err("the output path would overwrite the input source".into());
    }
    if include_tree {
        for output in output_paths(&path, true) {
            check_output(&output, &protected)?;
        }
    }
    let libraries = registry(&file, &configured.env)?;
    let page = prepare_capture(&file, &configured.env, &libraries, include_tree)?;
    let shot = capture(&page, &scenario, include_tree)?;
    let stage = OutputStage::new(path.parent().ok_or("invalid screenshot path")?)?;
    let name_in_stage = Path::new("image.png");
    stage.write_shot(name_in_stage, &shot)?;
    stage.publish_shot(name_in_stage, &path, include_tree)?;
    let theme = scenario.theme.as_deref().unwrap_or("light");
    if parsed.json {
        return Ok(encode(&object([
            ("ok", Value::Bool(true)),
            ("png", Value::string(&path.to_string_lossy())),
            ("width", Value::Int(i64::from(shot.width))),
            ("height", Value::Int(i64::from(shot.height))),
            ("scenario", Value::string(name)),
            ("theme", Value::string(theme)),
        ])));
    }
    Ok(format!(
        "Rendered {} ({}×{}, scenario {name}, theme {theme})",
        path.display(),
        shot.width,
        shot.height
    ))
}

fn output_path(path: &str) -> Result<PathBuf, String> {
    let path = std::path::absolute(path).map_err(|error| error.to_string())?;
    let mut output = PathBuf::new();
    for component in path.components() {
        match component {
            Component::ParentDir => {
                output.pop();
            }
            Component::CurDir => {}
            part => output.push(part),
        }
    }
    Ok(output)
}

fn sidecar_paths(path: &Path) -> [PathBuf; 2] {
    [
        path.with_added_extension("json"),
        path.with_added_extension("layout"),
    ]
}

fn output_paths(path: &Path, include_tree: bool) -> impl Iterator<Item = PathBuf> {
    std::iter::once(path.to_owned()).chain(
        include_tree
            .then(|| sidecar_paths(path))
            .into_iter()
            .flatten(),
    )
}

fn protected_inputs(file: &Path, parsed: &Arguments<'_>, configured: &Configured) -> Vec<PathBuf> {
    let neighbors = ["mock.json", "mock.loom", "libraries.json"]
        .map(|extension| file.with_extension(extension));
    let profile = parsed
        .values
        .get("--profile")
        .map(|dir| Path::new(dir).join("profile.json"));
    let prelude = configured
        .prelude
        .as_ref()
        .and_then(|(path, _)| path.clone());
    std::iter::once(file.to_owned())
        .chain(neighbors)
        .chain(parsed.libraries.iter().copied().map(PathBuf::from))
        .chain(profile)
        .chain(prelude)
        .filter_map(|input| input.canonicalize().ok())
        .collect()
}

fn check_output(path: &Path, protected: &[PathBuf]) -> Result<(), String> {
    match fs::symlink_metadata(path) {
        Ok(_)
            if !protected.is_empty()
                && path
                    .canonicalize()
                    .is_ok_and(|resolved| protected.contains(&resolved)) =>
        {
            Err(format!("{}: would overwrite an input file", path.display()))
        }
        Ok(metadata) if metadata.is_file() => Ok(()),
        Ok(_) => Err(format!(
            "{}: expected a regular output file",
            path.display()
        )),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!("{}: {error}", path.display())),
    }
}

struct OutputStage(PathBuf);

impl OutputStage {
    fn new(parent: &Path) -> Result<Self, String> {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        loop {
            let index = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = parent.join(format!(".loom-shot-{}-{index}", std::process::id()));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
                Err(error) => return Err(format!("{}: {error}", path.display())),
            }
        }
    }

    fn write_shot(&self, name: &Path, shot: &Snapshot) -> Result<(), String> {
        let write = |path: &Path, bytes: &[u8]| {
            fs::write(self.0.join(path), bytes)
                .map_err(|error| format!("{}: {error}", path.display()))
        };
        write(name, &shot.png)?;
        if let Some(inspection) = &shot.inspection {
            let [tree, layout] = sidecar_paths(name);
            write(&tree, inspection.tree.as_bytes())?;
            write(&layout, inspection.layout.as_bytes())?;
        }
        Ok(())
    }

    fn publish_shot(&self, name: &Path, path: &Path, include_tree: bool) -> Result<(), String> {
        for (name, path) in output_paths(name, include_tree).zip(output_paths(path, include_tree)) {
            fs::rename(self.0.join(name), &path)
                .map_err(|error| format!("{}: {error}", path.display()))?;
        }
        Ok(())
    }
}

impl Drop for OutputStage {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
