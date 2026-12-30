use super::{Node, SCENE, Sink, Style, places::Change};
use loom_render::scene_pictures::{
    Pipelines, ScenePictures, Wanted,
    metal::{self, Draw, Resource},
};
use std::{
    collections::HashMap,
    sync::{Arc, LazyLock},
};

const PIPELINES: u32 = 30;
const KEEP: u32 = 31;
const FORGET: u32 = 32;
const HAS_ROOM: u32 = 33;
const PROGRAM: u32 = 34;

static SHADERS: LazyLock<String> = LazyLock::new(|| format!("{}\n{}", metal::table(), metal::library()));

#[derive(Clone)]
pub(super) struct List(pub Arc<Draw>);

impl PartialEq for List {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

fn send(sink: Sink, context: usize, event: u32, id: u64, style: &Style, bytes: &[u8], words: &[u64]) -> bool {
    sink(context, event, id, 0, 0, style, bytes.as_ptr(), bytes.len(), words.as_ptr(), words.len())
}

pub(super) fn pipelines(sink: Sink, context: usize) -> Pipelines {
    Arc::new(move |wanted| {
        let (event, id, text) = match wanted {
            Wanted::Pipelines(rows) => (PIPELINES, rows, SHADERS.as_str()),
            Wanted::Program(program) => (PROGRAM, program.id(), program.text(with_header)),
        };
        send(sink, context, event, id, &Style::default(), text.as_bytes(), &[])
    })
}

fn with_header(source: &str) -> String {
    loom_compiler::shader::metal_source("scene", [(1, source)].into_iter()).unwrap_or_default()
}

pub(super) fn draw(sink: Sink, context: usize, id: u64, node: &Node, list: &Draw) -> bool {
    send(sink, context, 2, id, &node.style, list.bytes(), &metal::words(list.commands()))
}

pub(super) fn wait(sink: Sink, context: usize, id: u64, before: &Node, node: &mut Node) {
    if node.style.kind == before.style.kind && matches!(node.style.kind, SCENE | 32) {
        let old = &before.style.frame[2..];
        let size = &node.style.frame[2..];
        node.style.args[2] = if size == old {
            before.style.args[2]
        } else {
            f64::from(size.iter().zip(old).all(|(&new, &last)| {
                last > 0. && !(0.8..=1.25).contains(&(new / last))
            }))
        };
    }
    if node.list.is_none() || before.style.kind != SCENE {
        return;
    }
    let draws = node.list != before.list || matches!(before.style.change(&node.style), Change::Look);
    if draws && !send(sink, context, HAS_ROOM, id, &node.style, &[], &[]) {
        node.list.clone_from(&before.list);
        let mut style = before.style.clone();
        style.frame[..2].copy_from_slice(&node.style.frame[..2]);
        style.shift = node.style.shift;
        node.style = style;
    }
}

#[derive(Default)]
pub(super) struct Scenes {
    turn: u32,
    used: HashMap<u64, [u32; 2]>,
    open: Vec<u64>,
    shown: HashMap<u64, Arc<Draw>>,
    lost: HashMap<u64, u8>,
}

impl Scenes {
    const TURNS: u32 = 120;
    const SHORT: u32 = 16;
    const MOST_TRIES: u8 = 3;

    pub(super) fn prepare(&mut self, sink: Sink, context: usize, pictures: &ScenePictures) {
        let lists = pictures.lists();
        if lists.is_empty() && self.used.is_empty() {
            return;
        }
        self.turn += 1;
        let is_gone = self.open.iter().any(|&open| lists.iter().all(|scene| scene.identity != open));
        self.open.clear();
        self.open.extend(lists.iter().map(|scene| scene.identity));
        self.shown.retain(|identity, _| self.open.contains(identity));
        let resources = lists.iter().flat_map(|scene| scene.draw.resources());
        for resource in resources.filter(|resource| !matches!(resource, Resource::Program(_))) {
            let known = self.used.get(&resource.id()).map(|&[first, _]| first);
            self.used.insert(resource.id(), [known.unwrap_or(self.turn), self.turn]);
            if known.is_none()
                && let Ok(upload) = resource.upload()
            {
                let mut style = Style::default();
                for (part, value) in style.args.iter_mut().zip(upload.shape) {
                    *part = f64::from(value);
                }
                send(sink, context, KEEP, resource.id(), &style, &upload.bytes, &[]);
            }
        }
        let now = self.turn;
        let is_old = |[first, last]: [u32; 2]| {
            let turns = if is_gone { 0 } else if last - first < 3 { Self::SHORT } else { Self::TURNS };
            now - last > turns
        };
        let is_shown = |id| self.shown.values().any(|draw| draw.resources().iter().any(|resource| resource.id() == id));
        let old: Vec<u64> = self.used.extract_if(|&id, turns| is_old(*turns) && !is_shown(id)).map(|(id, _)| id).collect();
        if !old.is_empty() {
            send(sink, context, FORGET, 0, &Style::default(), &[], &old);
        }
    }

    pub(super) fn sent(&mut self, node: &mut Node, is_shown: bool, pictures: &mut ScenePictures) {
        debug_assert_eq!(node.style.kind, SCENE);
        if is_shown {
            self.lost.remove(&node.identity);
            let scene = pictures.lists().iter().find(|scene| scene.instance == node.instance);
            self.shown.extend(scene.zip(node.list.as_ref()).map(|(scene, list)| (scene.identity, list.0.clone())));
            return;
        }
        let Some(list) = node.list.take() else { return };
        let tries = self.lost.entry(node.identity).or_default();
        *tries += 1;
        if *tries == Self::MOST_TRIES {
            *tries = 0;
            pictures.refuse(&list.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page::motion_tests::test_page;
    use std::cell::RefCell;

    const BOX: &str = "Scene3D(shadows: false) { Mesh(.box) }.frame(width: 100, height: 60)";

    #[derive(Default)]
    struct Host {
        has: u64,
        is_full: bool,
        checks: usize,
        sizes: Vec<(f64, bool)>,
        refuses: bool,
        kept: usize,
        kinds: Vec<u32>,
        frames: usize,
        refuses_files: bool,
        asked: usize,
        kept_for: Vec<u64>,
        handle: u64,
    }

    thread_local! { static HOST: RefCell<Host> = RefCell::default(); }

    extern "C" fn answer(
        _: usize,
        event: u32,
        id: u64,
        _: u64,
        _: u32,
        style: &Style,
        _: *const u8,
        length: usize,
        _: *const u64,
        count: usize,
    ) -> bool {
        HOST.with_borrow_mut(|host| match event {
            PIPELINES => {
                assert_eq!(length, SHADERS.len());
                id & !host.has == 0
            }
            KEEP => {
                assert_eq!(style.args[..2], [0., 20.]);
                assert_eq!(length as f64, style.args[2] * 20. + style.args[3] * 4.);
                host.kept += 1;
                true
            }
            FORGET => {
                host.kept -= count;
                true
            }
            HAS_ROOM => {
                host.checks += 1;
                !host.is_full
            }
            35 => {
                host.kept_for.push(id);
                true
            }
            21 => {
                host.asked += 1;
                !host.refuses_files
            }
            2 if style.kind == SCENE => {
                assert!(style.args[0] >= 100. && style.args[1] >= 60. && length >= 1024 + 80 && count > 10);
                host.frames += usize::from(!host.refuses);
                !host.refuses
            }
            0 => {
                if style.kind == SCENE || style.kind == 32 {
                    host.kinds.push(style.kind);
                    host.sizes.push((style.frame[2], style.args[2] != 0.));
                }
                true
            }
            _ => true,
        })
    }

    fn shows(handle: u64, page: u64, scale: f64) -> (Vec<u32>, usize) {
        crate::mac_display::present(handle, page, scale, 0, answer).unwrap();
        HOST.with_borrow_mut(|host| (std::mem::take(&mut host.kinds), std::mem::take(&mut host.frames)))
    }

    fn with_scene(host: Host, body: impl Fn(u64, u64)) {
        HOST.set(host);
        let (handle, page) = (crate::mac_display::open().id, test_page(BOX));
        body(handle, page);
        assert!(crate::free(handle) && crate::free(page));
    }

    #[test]
    fn a_scene_becomes_a_list_when_its_pipelines_are_ready() {
        with_scene(Host::default(), |handle, page| {
            assert_eq!(shows(handle, page, 1.), (vec![32], 0));
            HOST.with_borrow_mut(|host| host.has = u64::MAX);
            assert_eq!(shows(handle, page, 2.), (vec![SCENE], 1));
            assert_eq!(HOST.with_borrow(|host| host.kept), 1);
            assert_eq!(shows(handle, page, 2.), (vec![], 0));
            assert_eq!(shows(handle, page, 1.), (vec![SCENE], 1));
            assert_eq!(HOST.with_borrow(|host| host.kept), 1);
        });
    }

    #[test]
    fn a_list_that_is_refused_three_times_becomes_a_picture_and_leaves_no_mesh_behind() {
        with_scene(Host { has: u64::MAX, refuses: true, ..Host::default() }, |handle, page| {
            for i in 0..3 {
                let scale = 1. + f64::from(i % 2);
                assert_eq!(shows(handle, page, scale), (vec![SCENE], 0), "{i}");
            }
            assert_eq!(shows(handle, page, 1.5), (vec![32], 0));
            assert!(HOST.with_borrow(|host| host.kept == 0));
        });
    }

    #[test]
    fn a_new_frame_waits_while_the_display_draws_the_earlier_ones() {
        let node = |list: &Arc<Draw>| Node {
            style: Style { kind: SCENE, args: [100., 60., 0., 0., 0., 0.], ..Style::default() },
            list: Some(List(list.clone())),
            ..Node::default()
        };
        let [old, new] = [1, 2].map(|_| {
            HOST.set(Host { has: u64::MAX, ..Host::default() });
            let page = test_page(BOX);
            let mut pictures = ScenePictures::default();
            pictures.pipelines = Some(Arc::new(|_| true));
            crate::with_page_snapshot(page, |s| pictures.prepare(&s, 1.).unwrap()).unwrap();
            assert!(crate::free(page));
            pictures.lists()[0].draw.clone()
        });
        for is_full in [true, false] {
            HOST.with_borrow_mut(|host| host.is_full = is_full);
            let mut next = node(&new);
            wait(answer, 0, 7, &node(&old), &mut next);
            assert!(next.list == Some(List(if is_full { old.clone() } else { new.clone() })));
        }
    }

    #[test]
    fn a_busy_display_skips_the_frame_and_draws_the_change_once_when_it_has_room() {
        use crate::page::motion_tests::change;
        HOST.set(Host { has: u64::MAX, ..Host::default() });
        let handle = crate::mac_display::open().id;
        let page = test_page(r##"state lit = false
            Scene3D(shadows: false) {
                Mesh(.box).color(lit ? "#00ff00" : "#ff0000")
            }.frame(width: 100, height: 60)"##);
        assert_eq!(shows(handle, page, 1.), (vec![SCENE], 1));
        change(page, 1., true);
        HOST.with_borrow_mut(|host| host.is_full = true);
        assert_eq!(shows(handle, page, 1.), (vec![], 0));
        assert_eq!(HOST.with_borrow(|host| host.checks), 1);
        HOST.with_borrow_mut(|host| host.is_full = false);
        crate::page::motion_tests::resources_changed(page);
        assert_eq!(shows(handle, page, 1.), (vec![SCENE], 1));
        assert_eq!(shows(handle, page, 1.), (vec![], 0));
        assert_eq!(HOST.with_borrow(|host| host.checks), 2);
        assert!(crate::free(handle) && crate::free(page));
    }

    #[test]
    fn a_full_pool_keeps_the_old_picture_and_its_size_while_the_scene_grows() {
        use crate::page::motion_tests::change_slot;
        use loom_runtime::session::Input;
        HOST.set(Host { has: u64::MAX, ..Host::default() });
        let handle = crate::mac_display::open().id;
        let page = test_page(
            "state side = 120\nZStack { Scene3D(shadows: false) { Mesh(.box) }.frame(width: side, height: side) }.frame(width: 400, height: 300)",
        );
        assert_eq!(shows(handle, page, 1.), (vec![SCENE], 1));
        HOST.with_borrow_mut(|host| host.is_full = true);
        for (side, checks) in [(121, 1), (180, 2)] {
            change_slot(page, 1., Input::Int(side));
            assert_eq!(shows(handle, page, 1.), (vec![], 0));
            assert_eq!(HOST.with_borrow(|host| host.checks), checks);
        }
        HOST.with_borrow_mut(|host| host.is_full = false);
        crate::page::motion_tests::resources_changed(page);
        assert_eq!(shows(handle, page, 1.), (vec![SCENE], 1));
        assert_eq!(HOST.with_borrow(|host| host.sizes.clone()), [(120., false), (180., true)]);
        assert!(crate::free(handle) && crate::free(page));
    }

    #[test]
    fn only_a_jump_in_both_dimensions_centers_the_old_picture_without_scaling_it() {
        use crate::page::motion_tests::change_slot;
        use loom_runtime::session::Input;
        for has in [0, u64::MAX] {
            HOST.set(Host { has, ..Host::default() });
            let handle = crate::mac_display::open().id;
            let page = test_page(
                "state side = 96\nZStack { Scene3D(shadows: false) { Mesh(.box) }.frame(width: side, height: side == 320 ? 68 : side) }.frame(width: 400, height: 300)",
            );
            shows(handle, page, 2.);
            for side in [240, 260, 68, 320] {
                change_slot(page, 1., Input::Int(side));
                shows(handle, page, 2.);
            }
            HOST.with_borrow(|host| assert_eq!(host.sizes, [
                (96., false), (240., true), (260., false), (68., true), (320., false),
            ]));
            assert!(crate::free(handle) && crate::free(page));
        }
    }

    #[test]
    fn a_mesh_of_a_few_frames_goes_soon_and_a_lasting_one_stays() {
        let shown = || {
            let page = test_page(BOX);
            let mut pictures = ScenePictures::default();
            pictures.pipelines = Some(Arc::new(|_| true));
            crate::with_page_snapshot(page, |s| pictures.prepare(&s, 1.).unwrap()).unwrap();
            assert!(crate::free(page));
            pictures
        };
        for (frames, left) in [(2, 1), (4, 2)] {
            HOST.set(Host::default());
            let mut scenes = Scenes::default();
            let [old, new] = [shown(), shown()];
            for pictures in std::iter::repeat_n(&old, frames).chain(std::iter::repeat_n(&new, 40)) {
                scenes.prepare(answer, 0, pictures);
            }
            assert_eq!(HOST.with_borrow(|host| host.kept), left, "{frames}");
        }
    }

    #[test]
    fn a_model_that_was_refused_is_asked_for_again_on_the_same_page() {
        HOST.set(Host { refuses_files: true, ..Host::default() });
        let handle = crate::mac_display::open().id;
        let page = test_page("Scene3D(shadows: false) { Model(\"hero\") Mesh(.box) }.frame(width: 100, height: 60)");
        for (refuses, asked) in [(true, 1), (true, 2), (false, 3), (false, 3)] {
            HOST.with_borrow_mut(|host| host.refuses_files = refuses);
            shows(handle, page, 1.);
            assert_eq!(HOST.with_borrow(|host| host.asked), asked, "{refuses}");
        }
        assert!(crate::free(handle) && crate::free(page));
    }

    fn turned(source: &str, body: impl Fn(&dyn Fn(bool) -> (Vec<u32>, usize))) {
        HOST.set(Host { has: u64::MAX, ..Host::default() });
        let (handle, page) = (crate::mac_display::open().id, test_page(source));
        HOST.with_borrow_mut(|host| host.handle = handle);
        body(&|shown| {
            crate::page::motion_tests::turn(page, shown);
            shows(handle, page, 1.)
        });
        assert!(crate::free(handle) && crate::free(page));
    }

    #[test]
    fn a_scene_hidden_for_a_moment_comes_back_with_its_first_frame() {
        let source = format!("state shown = true\nVStack {{ if shown {{ {BOX} }} }}");
        turned(&source, |turn| {
            assert_eq!(turn(true), (vec![SCENE], 1));
            for _ in 0..3 {
                assert_eq!(turn(false).1, 0);
                assert_eq!(HOST.with_borrow(|host| host.kept), 0);
                assert_eq!(turn(true), (vec![SCENE], 1));
                assert_eq!(HOST.with_borrow(|host| host.kept), 1);
            }
        });
    }

    fn held() -> Vec<u64> {
        let state = crate::find::<std::sync::Mutex<crate::mac_display::Presenter>>(HOST.with_borrow(|host| host.handle)).unwrap();
        let mut held: Vec<u64> = state.lock().unwrap().scenes.used.keys().copied().collect();
        held.sort_unstable();
        assert_eq!(HOST.with_borrow(|host| host.kept), held.len());
        held
    }

    fn beside(scene: &str) -> [(String, usize); 2] {
        let other = format!("if shown {{ {} }}", BOX.replace(".box", ".sphere"));
        [[scene, &other], [&other, scene]].map(|both| {
            let at = usize::from(both[1] == scene);
            (format!("state shown = true\nVStack {{ {} }}", both.join("\n")), at)
        })
    }

    #[test]
    fn a_scene_that_leaves_takes_only_its_own_meshes_while_another_rests() {
        for (source, at) in beside(BOX) {
            turned(&source, |turn| {
                turn(true);
                let own = held()[at];
                for _ in 0..2 {
                    assert_eq!(held().len(), 2);
                    assert_eq!(turn(false), (vec![], 0));
                    assert_eq!(held(), [own]);
                    turn(true);
                }
            });
        }
    }

    #[test]
    fn the_picture_a_full_display_still_shows_keeps_its_mesh_when_another_scene_leaves() {
        for (source, at) in beside(&BOX.replace("Mesh(.box)", "if shown { Mesh(.box) } else { Mesh(.cylinder) }")) {
            turned(&source, |turn| {
                assert_eq!(turn(true).1, 2);
                let before = held();
                HOST.with_borrow_mut(|host| host.is_full = true);
                assert_eq!(turn(false).1, 0);
                let after = held();
                assert_eq!((after.len(), after[0]), (2, before[at]));
                assert!(!before.contains(&after[1]));
            });
        }
    }

    #[test]
    fn the_display_is_told_when_the_models_of_the_last_scene_leave() {
        let source = "state shown = true\nVStack { if shown { Scene3D(shadows: false) { Model(\"hero\") Mesh(.box) }.frame(width: 100, height: 60) } }";
        turned(source, |turn| {
            let told = |shown| {
                turn(shown);
                HOST.with_borrow_mut(|host| std::mem::take(&mut host.kept_for))
            };
            assert_eq!(told(true), []);
            assert_eq!(told(false), [10_000]);
            assert_eq!(told(false), []);
            assert_eq!(told(true), []);
            assert_eq!(told(false), [10_000]);
        });
    }
}
