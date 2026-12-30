use crate::{DONE, FAILED_ANSWER, LoomBridgeAnswer, keep, with};
use loom_motion::surface::{Menu, MenuFrame, MenuSettings, Morph};
use loom_motion::{Rect, Size};
use std::sync::{Mutex, PoisonError};

#[repr(C)]
pub(crate) struct Status {
    object: LoomBridgeAnswer,
    frame: MenuFrame,
    lens_blur_radius: f64,
    time: f64,
    presented: bool,
    at_rest: bool,
}

impl Status {
    pub(crate) fn failed() -> Self {
        Self {
            object: FAILED_ANSWER,
            frame: MenuFrame::default(),
            lens_blur_radius: 0.,
            time: 0.,
            presented: false,
            at_rest: true,
        }
    }

    fn snapshot(menu: &mut Menu) -> Self {
        Self {
            object: LoomBridgeAnswer::empty(DONE),
            frame: menu.frame(),
            lens_blur_radius: menu.morph.settings.lens_blur_radius,
            time: menu.time,
            presented: menu.presented,
            at_rest: menu.at_rest(),
        }
    }

    fn store(mut menu: Menu) -> Self {
        let mut status = Self::snapshot(&mut menu);
        status.object = keep(|_| 0, || Some(Mutex::new(menu)));
        status
    }
}

pub(crate) fn create(
    source: Rect,
    destination: Rect,
    radius: f64,
    count: isize,
    reduced: bool,
    height: f64,
    inset: Size,
) -> Status {
    let morph = Morph::new(source, destination, radius, Default::default(), false);
    let mut settings = MenuSettings::default();
    if height.is_finite() {
        settings.row_height = height;
    }
    if inset.width.is_finite() && inset.height.is_finite() {
        settings.row_inset = inset;
    }
    Status::store(Menu::new(morph, count, reduced, settings))
}

pub(crate) fn step(id: u64, presented: bool, delta: f64, copy: bool) -> Status {
    with(id, |menu: &Mutex<Menu>| {
        let mut menu = menu.lock().unwrap_or_else(PoisonError::into_inner);
        if copy {
            let mut sample = *menu;
            drop(menu);
            sample.update(presented, delta);
            Status::store(sample)
        } else {
            menu.update(presented, delta);
            Status::snapshot(&mut menu)
        }
    })
    .unwrap_or_else(Status::failed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::free;

    const SOURCE: Rect = Rect::new(314., 278., 54., 54.);
    const TARGET: Rect = Rect::new(118., 278., 250., 230.);

    fn check(status: &Status, menu: &mut Menu) {
        assert_eq!(status.frame, menu.frame());
        assert_eq!(status.time, menu.time);
        assert_eq!(status.presented, menu.presented);
        assert_eq!(status.at_rest, menu.at_rest());
        assert_eq!(
            status.lens_blur_radius,
            menu.morph.settings.lens_blur_radius
        );
    }

    #[test]
    fn each_step_returns_the_frame_at_its_own_time() {
        for reduced in [false, true] {
            let inset = Size {
                width: 10.,
                height: 10.,
            };
            let first = create(SOURCE, TARGET, 32., 5, reduced, 42., inset);
            let id = first.object.id;
            let morph = Morph::new(SOURCE, TARGET, 32., Default::default(), false);
            let mut menu = Menu::new(
                morph,
                5,
                reduced,
                MenuSettings {
                    row_height: 42.,
                    row_inset: inset,
                    ..Default::default()
                },
            );
            check(&first, &mut menu);
            for (presented, delta) in [
                (true, 0.),
                (true, f64::NAN),
                (true, 0.11),
                (false, 0.),
                (false, 0.07),
                (true, 0.),
                (true, 3.),
                (false, 3.),
            ] {
                menu.update(presented, delta);
                let next = step(id, presented, delta, false);
                assert_eq!(next.object, LoomBridgeAnswer::empty(DONE));
                check(&next, &mut menu);
            }
            assert!(free(id));
            assert_eq!(step(id, true, 1., true).object, FAILED_ANSWER);
        }
    }

    #[test]
    fn sampling_at_120_hz_never_changes_the_live_menu() {
        let inset = Size {
            width: f64::NAN,
            height: f64::NAN,
        };
        let live = create(SOURCE, TARGET, 32., 5, false, f64::NAN, inset)
            .object
            .id;
        let opened = step(live, true, 0., false);
        let mut sample = step(live, true, 1. / 120., true);
        let fork = sample.object.id;
        assert_ne!(fork, 0);
        assert_ne!(fork, live);
        let morph = Morph::new(SOURCE, TARGET, 32., Default::default(), false);
        let mut menu = Menu::new(morph, 5, false, MenuSettings::default());
        menu.update(true, 0.);
        check(&opened, &mut menu);
        let mut reference = menu;
        for _ in 1..512 {
            reference.update(true, 1. / 120.);
            check(&sample, &mut reference);
            if sample.at_rest {
                break;
            }
            sample = step(fork, true, 1. / 120., false);
        }
        assert!(sample.at_rest);
        assert!(free(fork));
        check(&step(live, true, 0., false), &mut menu);
        menu.update(true, 0.15);
        check(&step(live, true, 0.15, false), &mut menu);
        menu.update(false, 0.);
        check(&step(live, false, 0., false), &mut menu);
        assert!(free(live));
    }
}
