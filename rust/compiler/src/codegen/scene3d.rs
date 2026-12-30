mod ascii;
mod geometry;
mod navigation;
pub(super) use ascii::scene_ascii;
mod materials;
mod particles;
mod terrain;
mod voxels;
use crate::{Node, NodeKind, Prop, PropKey, PropValue, Value};

use super::views::dedupe;
use super::{Codegen, Result, Scope, error, refuse};
use crate::features::Kind;
use crate::syntax::{Arg, ArgValue, Expr as Ast, Location, Modifier, Stmt, View};

type Fields = Vec<(String, Ast)>;

pub(super) const SCENE_LABELS: [&str; 30] = [
    "camera",
    "background",
    "fog",
    "fogColor",
    "shadows",
    "paused",
    "exposure",
    "gravity",
    "seed",
    "fields",
    "timeScale",
    "tickHz",
    "layers",
    "tickBudget",
    "ascii",
    "vignette",
    "tiltShift",
    "shadowStrength",
    "shadowAmbient",
    "contactShadows",
    "hoverPaused",
    "frost",
    "gust",
    "wetness",
    "mist",
    "cloudShadows",
    "linear",
    "ticks",
    "tickFps",
    "idleFps",
];
const FOLLOW_LABELS: [&str; 15] = [
    "case",
    "_0",
    "id",
    "offset",
    "smoothing",
    "size",
    "fov",
    "target",
    "position",
    "deadZone",
    "lookAhead",
    "lookAheadSmoothing",
    "bounds",
    "shake",
    "shakeDecay",
];
const PLAY_LABELS: [&str; 5] = ["clip", "loop", "blend", "speed", "time"];
const MESH_SHAPES: [&str; 4] = ["box", "sphere", "plane", "cylinder"];
const LIGHT_KINDS: [&str; 3] = ["directional", "ambient", "point"];
const LIGHT_LABELS: [&str; 5] = ["color", "intensity", "direction", "shadow", "range"];

fn node_modifier_key(name: &str) -> Option<&'static str> {
    Some(match name {
        "position" => "position",
        "rotation" => "rotation",
        "scale" => "scale",
        "size" => "size",
        "material" => "material",
        "color" => "color",
        "move" => "move",
        "tag" => "tag",
        "castShadow" | "shadow" => "castShadow",
        "receiveShadow" => "receiveShadow",
        "spin" => "spin",
        "visible" => "visible",
        "speed" => "speed",
        "time" => "time",
        "events" => "events",
        "navmesh" => "navmesh",
        "part" => "part",
        "hoverable" => "hoverable",
        _ => return None,
    })
}

fn sorted(labels: &[&str]) -> Vec<String> {
    let mut out: Vec<String> = labels.iter().map(|s| (*s).to_owned()).collect();
    out.sort();
    out
}

fn set_field(key: &str, value: Ast, fields: &mut Vec<(String, Ast)>) {
    match fields.iter_mut().find(|f| f.0 == key) {
        Some(f) => f.1 = value,
        None => fields.push((key.to_owned(), value)),
    }
}

fn case_of(fields: &[(String, Ast)]) -> Option<&str> {
    fields.iter().find(|f| f.0 == "case").and_then(|f| match &f.1 {
        Ast::Literal(Value::String(s)) => Some(&**s),
        _ => None,
    })
}

fn validated_enum_case(e: &Ast, allowed: &[&str], subject: &str, loc: Location) -> Result<String> {
    match e {
        Ast::EnumCase(choice) if allowed.contains(&choice.as_str()) => Ok(choice.to_string()),
        _ => {
            let options = sorted(allowed).iter().map(|c| format!(".{c}")).collect::<Vec<_>>().join(", ");
            Err(error(format!("{subject} is one of {options}"), Some(loc)))
        }
    }
}

fn validate_tilt_shift(e: &Ast, loc: Location) -> Result<()> {
    let shape = "tiltShift is [focus, band, blur]: the focus line as a share of the height from the top (0…1), the half-height of the sharp band (0…0.5) and the blur radius at the top and bottom edges in points (0…24)";
    match e {
        Ast::List(items) => {
            if items.len() != 3 {
                return Err(error(shape, Some(loc)));
            }
            for (item, high) in items.iter().zip([1.0, 0.5, 24.0]) {
                if let Ast::Literal(v) = item
                    && !v.as_double().is_some_and(|d| (0.0..=high).contains(&d))
                {
                    return Err(error(shape, Some(loc)));
                }
            }
            Ok(())
        }
        Ast::Literal(Value::Null) => Ok(()),
        Ast::Literal(_) => Err(error(shape, Some(loc))),
        _ => Ok(()),
    }
}

impl Codegen<'_> {
    pub(super) fn is_scene_3d(&self, args: &[Arg]) -> bool {
        args.iter().any(|a| a.label.as_deref().is_some_and(|l| SCENE_LABELS.contains(&l)))
    }

    pub(super) fn scene_3d_props(&mut self, args: &[Arg], scope: &Scope, loc: Location) -> Result<Prop> {
        let mut fields = Vec::new();
        let camera = "camera is .perspective(fov:), .ortho(size:) or .follow(\"id\", offset:, smoothing:)";
        for a in args {
            let loc = a.loc.unwrap_or(loc);
            let (ArgValue::Expr(e), Some(label)) = (&a.value, a.label.as_deref()) else {
                return Err(error(
                    format!("Scene3D(camera:) takes labelled values ({})", sorted(&SCENE_LABELS).join(", ")),
                    Some(loc),
                ));
            };
            if !SCENE_LABELS.contains(&label) {
                return Err(error(
                    format!("unknown Scene3D argument {label} ({})", sorted(&SCENE_LABELS).join(", ")),
                    Some(loc),
                ));
            }
            if label == "camera" {
                if self.lints
                    && let Ast::Record(fields) = e
                    && let Some(kind @ ("perspective" | "ortho")) = case_of(fields)
                {
                    let known =
                        if kind == "ortho" { ["size", "position", "target"] } else { ["fov", "position", "target"] };
                    for (key, _) in fields {
                        if key != "case" && !key.starts_with('_') {
                            self.check_option(key, &format!("the camera .{kind}"), &known, "scene3d", loc, scope);
                        }
                    }
                }
                match e {
                    Ast::Record(r) => {
                        if let Some(kind) = case_of(r) {
                            if !["perspective", "ortho", "follow"].contains(&kind) {
                                return Err(error(camera, Some(loc)));
                            }
                            if kind == "follow"
                                && let Some(k) = r.iter().map(|f| f.0.as_str()).find(|k| !FOLLOW_LABELS.contains(k))
                            {
                                let names = sorted(&FOLLOW_LABELS)
                                    .into_iter()
                                    .filter(|l| !l.starts_with('_') && l != "case")
                                    .collect::<Vec<_>>()
                                    .join(", ");
                                return Err(error(format!("unknown follow camera argument {k} ({names})"), Some(loc)));
                            }
                        }
                    }
                    Ast::EnumCase(kind) if kind != "perspective" && kind != "ortho" => {
                        return Err(error(camera, Some(loc)));
                    }
                    _ => {}
                }
            }
            if label == "fields" {
                check_physics_fields(e, loc)?;
            }
            if label == "tiltShift" {
                validate_tilt_shift(e, loc)?;
            }
            fields.push((label.to_owned(), e.clone()));
        }
        Ok(Prop::new(PropKey::Scene3d, self.prop_value(&Ast::Record(fields), scope)?))
    }

    pub(super) fn node_3d(
        &mut self,
        name: &str,
        args: &[Arg],
        children: Option<&[View]>,
        trailing: Option<&[Stmt]>,
        modifiers: &[Modifier],
        scope: &Scope,
        loc: Location,
    ) -> Result<Option<Vec<i32>>> {
        let mut fields: Vec<(String, Ast)> = Vec::new();
        let string = |s: &str| Ast::Literal(Value::string(s));
        let mut panel = None;
        match name {
            "NavGrid" => {
                if children.is_some() || trailing.is_some() {
                    return Err(error("NavGrid takes no children or action", Some(loc)));
                }
                let (fields, id) = navigation::grid(args, modifiers, loc)?;
                let mut props = vec![Prop::new(PropKey::Node3d, self.prop_value(&Ast::Record(fields), scope)?)];
                if let Some(m) = id {
                    self.modifier(&m, &mut props, scope)?;
                }
                return Ok(Some(vec![self.add(Node::new(NodeKind::Rect, dedupe(props), Vec::new()))]));
            }
            "Panel3D" => {
                panel = Some(panel_fields(args, loc)?);
                if children.is_none() {
                    return Err(error("Panel3D { … } needs its views", Some(loc)));
                }
                self.panel_3d = true;
                set_field("kind", string("panel"), &mut fields);
            }
            "Mesh" => {
                set_field("kind", string("mesh"), &mut fields);
                for (i, a) in args.iter().enumerate() {
                    let loc = a.loc.unwrap_or(loc);
                    let ArgValue::Expr(e) = &a.value else { return Err(error("Mesh takes values", Some(loc))) };
                    match a.label.as_deref() {
                        None if i == 0 => {
                            let shape = validated_enum_case(e, &MESH_SHAPES, "Mesh shape", loc)?;
                            set_field("shape", string(&shape), &mut fields);
                        }
                        Some(label @ ("size" | "color" | "material")) => {
                            let value = if label == "material" { self.material(e, loc)? } else { e.clone() };
                            set_field(label, value, &mut fields);
                        }
                        Some("geometry") => set_field("geometry", self.mesh_geometry(e, scope, loc)?, &mut fields),
                        _ => {
                            return Err(error(
                                "Mesh takes a shape, then size:, color:, material: and geometry:",
                                Some(loc),
                            ));
                        }
                    }
                }
                if !fields.iter().any(|f| f.0 == "shape") {
                    set_field("shape", string("box"), &mut fields);
                }
            }
            "Light" => {
                set_field("kind", string("light"), &mut fields);
                for (i, a) in args.iter().enumerate() {
                    let loc = a.loc.unwrap_or(loc);
                    let ArgValue::Expr(e) = &a.value else { return Err(error("Light takes values", Some(loc))) };
                    match a.label.as_deref() {
                        None if i == 0 => {
                            let kind = validated_enum_case(e, &LIGHT_KINDS, "Light", loc)?;
                            set_field("light", string(&kind), &mut fields);
                        }
                        Some(label) if LIGHT_LABELS.contains(&label) => set_field(label, e.clone(), &mut fields),
                        _ => {
                            let labels =
                                sorted(&LIGHT_LABELS).iter().map(|l| format!("{l}:")).collect::<Vec<_>>().join(", ");
                            return Err(error(format!("Light takes a kind, then {labels}"), Some(loc)));
                        }
                    }
                }
                if !fields.iter().any(|f| f.0 == "light") {
                    set_field("light", string("directional"), &mut fields);
                }
            }
            "Terrain" => {
                set_field("kind", string("terrain"), &mut fields);
                set_field("terrain", self.terrain(args, scope, loc)?, &mut fields);
            }
            "Voxels" => {
                set_field("kind", string("voxels"), &mut fields);
                set_field("model", Ast::Literal(self.voxels(args, scope, loc)?), &mut fields);
            }
            "Model" => {
                set_field("kind", string("model"), &mut fields);
                let mut has_asset = false;
                for (i, a) in args.iter().enumerate() {
                    let loc = a.loc.unwrap_or(loc);
                    let ArgValue::Expr(e) = &a.value else { return Err(error("Model takes values", Some(loc))) };
                    match a.label.as_deref() {
                        label if label == Some("asset") || (i == 0 && label.is_none()) => {
                            set_field("asset", e.clone(), &mut fields);
                            has_asset = true;
                        }
                        Some("asset") => {
                            set_field("asset", e.clone(), &mut fields);
                            has_asset = true;
                        }
                        Some(label @ ("color" | "material")) => {
                            let value = if label == "material" { self.material(e, loc)? } else { e.clone() };
                            set_field(label, value, &mut fields);
                        }
                        _ => {
                            return Err(error(
                                "Model takes an asset name, then optional color: and material:",
                                Some(loc),
                            ));
                        }
                    }
                }
                if !has_asset {
                    return Err(error("Model(\"asset.usdz\") needs an asset name", Some(loc)));
                }
            }
            "GlyphGrass" | "Particles3D" => {
                let key = if name == "GlyphGrass" { "grass" } else { "particles" };
                set_field("kind", string(key), &mut fields);
                set_field(key, particles::arguments(name, args, loc)?, &mut fields);
            }
            "Sprites3D" => {
                set_field("kind", string("sprites"), &mut fields);
                set_field("sprites", self.sprites(args, loc)?, &mut fields);
            }
            "Emitter3D" => {
                set_field("kind", string("emitter"), &mut fields);
                set_field("emitter", particles::emitter(args, loc)?, &mut fields);
            }
            "Group" => {
                set_field("kind", string("group"), &mut fields);
                if !args.is_empty() {
                    return Err(error("Group takes no arguments inside Scene3D", Some(loc)));
                }
            }
            _ => {
                if !self.in_3d {
                    return Ok(None);
                }
                return Err(error(
                    format!(
                        "only Mesh, Light, Voxels, Terrain, Model, GlyphGrass, NavGrid, Particles3D, Emitter3D, Sprites3D, Group, Panel3D, for, if and components go inside Scene3D(camera:); {name} is not a 3D node"
                    ),
                    Some(loc),
                ));
            }
        }
        if panel.is_none() && name != "Group" && name != "Model" && children.is_some() {
            return Err(error(format!("{name} takes no children"), Some(loc)));
        }
        for m in modifiers {
            refuse(Kind::Modifier, &m.name, Some(m.loc))?;
        }
        let (rest, all) = self.node_3d_modifiers(modifiers, fields, panel.is_some(), name == "Terrain")?;
        if name != "Model" && all.iter().any(|(key, _)| key == "materialColors") {
            return Err(error(
                format!(".materialColors colours the glTF materials of a Model, not a {name}"),
                Some(loc),
            ));
        }
        let mut props = vec![Prop::new(PropKey::Node3d, self.prop_value(&Ast::Record(all), scope)?)];
        if let Some(panel) = panel {
            props.push(Prop::new(PropKey::Panel3d, self.prop_value(&panel, scope)?));
        }
        let mut child_indices = Vec::new();
        if let Some(c) = children {
            let was = self.in_3d;
            self.in_3d = name != "Panel3D";
            let result = self.views(c, scope);
            self.in_3d = was;
            child_indices = result?;
        }
        for m in &rest {
            self.modifier(m, &mut props, scope)?;
        }
        if let Some(t) = trailing {
            let action = self.action(t, scope, false)?;
            props.push(Prop::new(PropKey::OnTap, PropValue::Action(action)));
        }
        let kind = if matches!(name, "Group" | "Model" | "Panel3D") { NodeKind::Zstack } else { NodeKind::Rect };
        Ok(Some(vec![self.add(Node::new(kind, dedupe(props), child_indices))]))
    }

    fn node_3d_modifiers(
        &mut self,
        modifiers: &[Modifier],
        input: Vec<(String, Ast)>,
        panel: bool,
        terrain: bool,
    ) -> Result<(Vec<Modifier>, Fields)> {
        let mut fields = input;
        let mut rest = Vec::new();
        let mut joints = Vec::new();
        let mut mixes = Vec::new();
        let mut springs = Vec::new();
        for m in modifiers {
            if panel
                && !matches!(
                    m.name.as_str(),
                    "position"
                        | "rotation"
                        | "scale"
                        | "move"
                        | "spin"
                        | "tag"
                        | "visible"
                        | "castShadow"
                        | "receiveShadow"
                        | "material"
                        | "attach"
                        | "ascii"
                        | "hoverable"
                )
            {
                rest.push(m.clone());
                continue;
            }
            match m.name.as_str() {
                "springBones" => {
                    springs.push(rig_modifier(m)?);
                    if springs.len() > 8 {
                        let total = modifiers.iter().filter(|m| m.name == "springBones").count();
                        return Err(error(format!("at most 8 .springBones chains per model, got {total}"), Some(m.loc)));
                    }
                    if springs.len() == 1 { set_field("springs", Ast::List(Vec::new()), &mut fields); }
                    continue;
                }
                "footIK" | "lookAt" | "locomotion" | "attach" => {
                    set_field(&m.name, rig_modifier(m)?, &mut fields);
                    continue;
                }
                "body3d" => {
                    let body = physics_modifier(m, false, terrain, &mut self.warnings)?;
                    set_field("body", body, &mut fields);
                    continue;
                }
                "joint3d" => {
                    joints.push(physics_modifier(m, true, false, &mut self.warnings)?);
                    if joints.len() > 16 {
                        return Err(error("at most 16 joints per node", Some(m.loc)));
                    }
                    if joints.len() == 1 {
                        set_field("joints", Ast::List(Vec::new()), &mut fields);
                    }
                    continue;
                }
                "meshes" => {
                    let mut record = Fields::new();
                    for a in &m.args {
                        if let (Some(label @ ("hide" | "show")), ArgValue::Expr(e)) = (a.label.as_deref(), &a.value)
                            && !record.iter().any(|(k, _)| k == label)
                        {
                            record.push((label.to_owned(), e.clone()));
                        } else {
                            return Err(error(
                                ".meshes takes hide: and show: lists of glTF mesh node names or \"prefix.*\"",
                                Some(m.loc),
                            ));
                        }
                    }
                    set_field("meshes", Ast::Record(record), &mut fields);
                    continue;
                }
                "ascii" => {
                    ascii::node_ascii(m, &mut fields)?;
                    continue;
                }
                "sway" => {
                    set_field("sway", sway(m)?, &mut fields);
                    continue;
                }
                "materialColors" => {
                    set_field("materialColors", material_colors(m)?, &mut fields);
                    continue;
                }
                "play" | "mix" => {
                    let layer = animation_layer(m)?;
                    if m.name == "mix" {
                        if mixes.len() == 4 {
                            return Err(error("at most 4 .mix layers per model", Some(m.loc)));
                        }
                        if mixes.is_empty() {
                            set_field("mix", Ast::List(Vec::new()), &mut fields);
                        }
                        mixes.push(layer);
                    } else {
                        set_field("play", layer, &mut fields);
                    }
                    continue;
                }
                "stop" => {
                    match m.args.as_slice() {
                        [] => set_field("stop", Ast::Literal(Value::Bool(true)), &mut fields),
                        [Arg { label: None, value: ArgValue::Expr(e), .. }] => {
                            set_field("stop", e.clone(), &mut fields)
                        }
                        _ => return Err(error(".stop takes no arguments or one boolean", Some(m.loc))),
                    }
                    continue;
                }
                _ => {}
            }
            let Some(key) = node_modifier_key(&m.name) else {
                if m.views.is_some() {
                    return Err(error(format!(".{} {{ }} doesn't apply to 3D nodes", m.name), Some(m.loc)));
                }
                rest.push(m.clone());
                continue;
            };
            let mut values = Vec::new();
            for a in &m.args {
                let ArgValue::Expr(e) = &a.value else {
                    return Err(error(format!(".{} takes values", m.name), Some(m.loc)));
                };
                if key == "move" && a.label.as_deref() == Some("wrap") {
                    set_field("wrap", e.clone(), &mut fields);
                    continue;
                }
                if a.label.is_some() {
                    let wrap = if key == "move" { " and wrap:" } else { "" };
                    return Err(error(format!(".{} takes unlabelled values{wrap}", m.name), Some(m.loc)));
                }
                values.push(e.clone());
            }
            match values.len() {
                0 => set_field(key, Ast::Literal(Value::Bool(true)), &mut fields),
                1 => {
                    let value = if key == "material" { self.material(&values[0], m.loc)? } else { values.remove(0) };
                    set_field(key, value, &mut fields);
                }
                _ => set_field(key, Ast::List(values), &mut fields),
            }
        }
        if !springs.is_empty() {
            set_field("springs", Ast::List(springs), &mut fields);
        }
        if !mixes.is_empty() {
            set_field("mix", Ast::List(mixes), &mut fields);
        }
        if !joints.is_empty() {
            set_field("joints", Ast::List(joints), &mut fields);
        }
        Ok((rest, fields))
    }
}

const BODY_LABELS: &[&str] = &[
    "angularDamping",
    "brake",
    "breakImpulse",
    "bullet",
    "category",
    "collide",
    "collidesWith",
    "compressibility",
    "damping",
    "density",
    "drag",
    "drive",
    "engine",
    "events",
    "fixedRotation",
    "friction",
    "gravityScale",
    "grip",
    "hertz",
    "inertia",
    "jump",
    "layer",
    "linearDamping",
    "mask",
    "mass",
    "material",
    "minVolume",
    "particles",
    "pinned",
    "pressure",
    "restitution",
    "sensor",
    "shape",
    "slope",
    "spin",
    "steer",
    "step",
    "stiffness",
    "tear",
    "travel",
    "type",
    "vehicle",
    "velocity",
];

const BODY_TYPES: &[&str] = &[
    "breakable",
    "chain",
    "character",
    "cloth",
    "custom",
    "dynamic",
    "kinematic",
    "rope",
    "sensor",
    "soft",
    "static",
    "vehicle",
    "wheel",
];

const BODY_SHAPES: &[&str] = &["box", "capsule", "hull", "sphere"];

const MATERIALS: &[&str] = &["ice", "jelly", "metal", "rubber", "wood"];

const JOINT_LABELS: &[&str] = &[
    "anchor",
    "at",
    "axis",
    "breakImpulse",
    "collide",
    "damping",
    "force",
    "hertz",
    "kind",
    "length",
    "lower",
    "max",
    "min",
    "motor",
    "pulleyAnchor",
    "ratio",
    "to",
    "upper",
];

const JOINT_KINDS: &[&str] = &[
    "ball",
    "distance",
    "fixed",
    "gear",
    "hinge",
    "motor",
    "mouse",
    "prismatic",
    "pulley",
    "revolute",
    "rope",
    "slider",
    "spring",
    "weld",
    "wheel",
];

const PHYSICS: &[&str] = &[
    "bounds",
    "camera",
    "continuous",
    "eventPairs",
    "fields",
    "gravity",
    "hz",
    "inertia",
    "layers",
    "maxBodies",
    "pauseAnimations",
    "paused",
    "scale",
    "seed",
    "substeps",
    "tickHz",
    "timeScale",
    "world",
];

const CAMERA_PARAMS: &[&str] =
    &["at", "bounds", "deadZone", "lookAhead", "lookAheadSmoothing", "shake", "shakeDecay", "smoothing", "zoom"];

const CAMERAS: &[&str] = &["fixed", "follow"];

const FIELD_KINDS: &[&str] = &["buoyancy", "drag", "gravity", "magnet", "vortex", "wind"];

const FIELD_PARAMS: &[&str] = &["center", "mask", "radius", "size", "strength", "vector"];

fn modifier_fields(m: &Modifier, allowed: &[&str], positional: &[&str], reject_duplicates: bool) -> Result<Fields> {
    let mut fields = Vec::new();
    for (i, a) in m.args.iter().enumerate() {
        let loc = a.loc.or(Some(m.loc));
        let ArgValue::Expr(e) = &a.value else {
            return Err(error(format!(".{} takes values, not actions", m.name), loc));
        };
        let label = a.label.as_deref().unwrap_or_else(|| positional.get(i).copied().unwrap_or(""));
        if !allowed.contains(&label) || reject_duplicates && fields.iter().any(|(key, _)| key == label) {
            let shown = if label.is_empty() { format!("#{}", i + 1) } else { label.to_owned() };
            return Err(error(format!("unknown .{} argument {shown} ({})", m.name, sorted(allowed).join(", ")), loc));
        }
        fields.push((label.to_owned(), e.clone()));
    }
    Ok(fields)
}

fn rig_modifier(m: &Modifier) -> Result<Ast> {
    let (allowed, first, missing): (&[&str], &str, &str) = match m.name.as_str() {
        "footIK" => (&["align", "dust", "events", "feet", "maxStep", "tilt", "weight"], "feet",
            r#".footIK(["foot_L", "foot_R"]) needs the foot joints"#),
        "lookAt" => (&["eyes", "joints", "limits", "smoothing", "target", "weight"], "target",
            r#".lookAt(target: [x, y, z] or "id") needs a target"#),
        "springBones" => (&["damping", "gravity", "joints", "stiffness", "wind"], "joints",
            r#".springBones(["joint_1", "joint_2", …]) needs a joint chain"#),
        "locomotion" => (&["blend", "face", "idle", "lean", "run", "speeds", "turn", "walk"], "walk",
            r#".locomotion(walk: "clip") needs a walk clip"#),
        _ => (&["joint", "to"], "joint",
            r#".attach("joint"), .attach(to: "id") or .attach(to: "id", joint: "name") needs a joint or a node"#),
    };
    let attach = m.name == "attach";
    if !attach && m.views.is_some() {
        return Err(error(format!(".{} {{ }} takes no views", m.name), Some(m.loc)));
    }
    let fields = modifier_fields(m, allowed, &[first], !attach)?;
    if !fields.iter().any(|(label, _)| label == first || attach && label == "to") {
        return Err(error(missing, Some(m.loc)));
    }
    Ok(Ast::Record(fields))
}

fn animation_layer(m: &Modifier) -> Result<Ast> {
    let mix = m.name == "mix";
    let allowed: &[&str] = if mix { &["additive", "clip", "joint", "loop", "sync", "weight"] } else { &PLAY_LABELS };
    let positional: &[&str] = if mix { &["clip", "weight"] } else { &["clip"] };
    let fields = modifier_fields(m, allowed, positional, mix)?;
    if !fields.iter().any(|(k, _)| k == "clip") {
        let message = if mix {
            ".mix(\"clip\", weight:) needs a clip name"
        } else {
            ".play(\"clip\", loop:, blend:) needs a clip name"
        };
        return Err(error(message, Some(m.loc)));
    }
    Ok(Ast::Record(fields))
}

fn sway(m: &Modifier) -> Result<Ast> {
    const LABELS: &[&str] = &["amount", "damping", "kick", "push", "radius", "stiffness", "wind"];
    let mut fields = Vec::new();
    for a in &m.args {
        let (Some(label), ArgValue::Expr(e)) = (a.label.as_deref().filter(|l| LABELS.contains(l)), &a.value) else {
            return Err(error(format!(".sway takes {}:", LABELS.join(":, ")), Some(m.loc)));
        };
        if let Ast::Literal(v) = e
            && let Some(d) = v.as_double()
        {
            let range = match label {
                "radius" if !(0.05..=20.0).contains(&d) => Some("0.05…20"),
                "stiffness" if !(0.5..=40.0).contains(&d) => Some("0.5…40"),
                "damping" if !(0.0..=2.0).contains(&d) => Some("0…2"),
                "amount" if !(0.0..=4.0).contains(&d) => Some("0…4"),
                _ => None,
            };
            if let Some(range) = range {
                return Err(error(format!(".sway({label}:) is {range}"), Some(m.loc)));
            }
        }
        fields.push((label.to_owned(), e.clone()));
    }
    Ok(Ast::Record(fields))
}

fn material_colors(m: &Modifier) -> Result<Ast> {
    let shape = || {
        error(
            ".materialColors takes one record of glTF material names (or \"prefix.*\" and \"*\") to a colour or [\"color\": c, \"texture\": false, \"tint\": true]",
            Some(m.loc),
        )
    };
    let ([Arg { label: None, value: ArgValue::Expr(value), .. }], None) = (m.args.as_slice(), &m.views) else {
        return Err(shape());
    };
    match value {
        Ast::Record(entries) => {
            if entries.len() > 32 {
                return Err(error(
                    format!(".materialColors takes at most 32 materials, got {}", entries.len()),
                    Some(m.loc),
                ));
            }
            for (name, entry) in entries {
                if name.is_empty() || crate::text::count(name) > 200 {
                    return Err(error(".materialColors material names are 1…200 characters", Some(m.loc)));
                }
                let check = |color: &Ast| {
                    let valid = match color {
                        Ast::Literal(Value::Int(i)) => (0..=0xffffff).contains(i),
                        Ast::Literal(Value::String(s)) => {
                            let digits = s.strip_prefix('#').unwrap_or(s);
                            matches!(digits.len(), 3 | 6 | 8) && digits.bytes().all(|b| b.is_ascii_hexdigit())
                        }
                        Ast::Literal(_) => false,
                        _ => true,
                    };
                    if valid {
                        Ok(())
                    } else {
                        Err(error(format!(".materialColors for \"{name}\" is a colour \"#rrggbb\""), Some(m.loc)))
                    }
                };
                if let Ast::Record(fields) = entry {
                    let mut found = false;
                    for (key, v) in fields {
                        match key.as_str() {
                            "color" => {
                                check(v)?;
                                found = true;
                            }
                            "texture" | "tint" => {}
                            _ => {
                                return Err(error(
                                    format!(".materialColors for \"{name}\" takes color, texture, tint"),
                                    Some(m.loc),
                                ));
                            }
                        }
                    }
                    if !found {
                        return Err(error(format!(".materialColors for \"{name}\" needs color:"), Some(m.loc)));
                    }
                } else {
                    check(entry)?;
                }
            }
        }
        Ast::Literal(Value::Null) => {}
        Ast::Literal(_) => return Err(shape()),
        _ => {}
    }
    Ok(value.clone())
}

fn physics_modifier(m: &Modifier, joint: bool, terrain: bool, warnings: &mut Vec<crate::CompileError>) -> Result<Ast> {
    let mut moving_terrain = false;
    let (allowed, first, default_field, default_value) =
        if joint { (JOINT_LABELS, "to", "kind", "ball") } else { (BODY_LABELS, "type", "type", if terrain { "static" } else { "dynamic" }) };
    let mut fields = Fields::new();
    for (i, a) in m.args.iter().enumerate() {
        let loc = a.loc.or(Some(m.loc));
        let ArgValue::Expr(e) = &a.value else {
            return Err(error(format!("{} takes values, not actions", m.name), loc));
        };
        let label = a.label.as_deref().unwrap_or(if i == 0 { first } else { "" });
        if !allowed.contains(&label) {
            let shown = if label.is_empty() { format!("#{}", i + 1) } else { label.to_owned() };
            return Err(error(format!("unknown {} argument {shown} ({})", m.name, allowed.join(", ")), loc));
        }
        let choices = match label {
            "kind" => Some(JOINT_KINDS),
            "type" => Some(BODY_TYPES),
            "shape" => Some(BODY_SHAPES),
            "material" => Some(MATERIALS),
            _ => None,
        };
        let value = if let Some(choices) = choices {
            let name = validated_enum_case(e, choices, &format!("{} {label}", m.name), m.loc)?;
            if terrain && label == "type" {
                moving_terrain |= name != "static";
                Ast::Literal(Value::string("static"))
            } else {
                Ast::Literal(Value::string(&name))
            }
        } else {
            e.clone()
        };
        fields.push((label.to_owned(), value));
    }
    if moving_terrain {
        warnings.push(error("Terrain uses a static heightfield body", Some(m.loc)).linted("terrain-static"));
    }
    if !fields.iter().any(|(key, _)| key == default_field) {
        fields.push((default_field.to_owned(), Ast::Literal(Value::string(default_value))));
    }
    Ok(Ast::Record(fields))
}

fn check_physics_fields(e: &Ast, loc: Location) -> Result<()> {
    let Ast::List(items) = e else { return Ok(()) };
    for item in items {
        let Ast::Record(fields) = item else { continue };
        let Some(kind) = case_of(fields) else { continue };
        if !FIELD_KINDS.contains(&kind) {
            return Err(error(format!("unknown physics field .{kind} ({})", FIELD_KINDS.join(", ")), Some(loc)));
        }
        for (key, _) in fields {
            if key != "case" && !FIELD_PARAMS.contains(&key.as_str()) {
                return Err(error(
                    format!("unknown physics field argument {key} ({})", FIELD_PARAMS.join(", ")),
                    Some(loc),
                ));
            }
        }
    }
    Ok(())
}

fn check_camera(e: &Ast, loc: Location) -> Result<()> {
    let (name, fields) = match e {
        Ast::EnumCase(name) => (name.as_str(), &[][..]),
        Ast::Record(fields) => {
            let Some(name) = case_of(fields) else { return Ok(()) };
            (name, fields.as_slice())
        }
        _ => return Ok(()),
    };
    if !CAMERAS.contains(&name) {
        return Err(error(
            "camera is .follow(\"id\", smoothing:, deadZone:, lookAhead:, bounds:, zoom:) or .fixed(at: [x, y], zoom:)",
            Some(loc),
        ));
    }
    for (key, _) in fields {
        if key != "case" && key != "_0" && !CAMERA_PARAMS.contains(&key.as_str()) {
            return Err(error(format!("unknown camera argument {key} ({})", CAMERA_PARAMS.join(", ")), Some(loc)));
        }
    }
    Ok(())
}

impl Codegen<'_> {
    pub(super) fn physics_props(
        &mut self,
        args: &[Arg],
        scope: &Scope,
        loc: Location,
        props: &mut Vec<Prop>,
    ) -> Result<()> {
        let mut fields = Fields::new();
        let mut aligned = false;
        for a in args {
            let loc = a.loc.unwrap_or(loc);
            let (Some(label), ArgValue::Expr(e)) = (&a.label, &a.value) else {
                return Err(error(format!("Physics takes labelled values ({})", PHYSICS.join(", ")), Some(loc)));
            };
            if label == "alignment" {
                aligned = true;
                props.push(Prop::new(PropKey::Align, self.prop_value(e, scope)?));
                continue;
            }
            if !PHYSICS.contains(&label.as_str()) {
                return Err(error(format!("unknown Physics argument {label} ({})", PHYSICS.join(", ")), Some(loc)));
            }
            match label.as_str() {
                "fields" => check_physics_fields(e, loc)?,
                "camera" => check_camera(e, loc)?,
                _ => {}
            }
            fields.push((label.clone(), e.clone()));
        }
        props.push(Prop::new(PropKey::Physics, self.prop_value(&Ast::Record(fields), scope)?));
        if !aligned {
            props.push(Prop::new(PropKey::Align, PropValue::Constant(Value::string("topLeading"))));
        }
        Ok(())
    }
}

fn panel_fields(args: &[Arg], loc: Location) -> Result<Ast> {
    let string = |s: &str| Ast::Literal(Value::string(s));
    let mut fields = vec![("mode".to_owned(), string("layers"))];
    for (i, a) in args.iter().enumerate() {
        let loc = a.loc.or(Some(loc));
        let ArgValue::Expr(e) = &a.value else { return Err(error("Panel3D takes values", loc)) };
        match a.label.as_deref() {
            None if i == 0 => {
                let Ast::EnumCase(mode) = e else { return Err(error("Panel3D mode is .layers or .texture", loc)) };
                if !matches!(mode.as_str(), "layers" | "texture") {
                    return Err(error("Panel3D mode is .layers or .texture", loc));
                }
                fields[0].1 = string(mode);
            }
            Some(label @ ("width" | "bevel" | "shade")) => fields.push((label.to_owned(), e.clone())),
            Some("depth") => {
                if let Ast::EnumCase(depth) = e
                    && matches!(depth.as_str(), "auto" | "front" | "back")
                {
                    fields.push(("depth".to_owned(), string(depth)));
                } else {
                    return Err(error("Panel3D depth: is .auto, .front or .back", loc));
                }
            }
            _ => {
                return Err(error(
                    "Panel3D takes a mode (.layers or .texture), then width:, depth:, bevel: and shade:",
                    loc,
                ));
            }
        }
    }
    Ok(Ast::Record(fields))
}
