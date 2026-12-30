use crate::border::guard;
use crate::{find, scroll::SwipeMotionObject};
use loom_runtime::controls::swipe::Run;

control_calls! {
    fn loom_swipe_step(id:u64,direction:f64,time:f64,now:f64,animated:bool) -> bool = false, {
        let Some(driver) = find::<SwipeMotionObject>(id) else { return false };
        let Ok(mut motion) = driver.motion.lock() else { return false };
        let mut run = Run::new(direction, time, std::mem::take(&mut *motion));
        run.close(now, animated);
        *motion = run.motion;
        true
    };
}

#[test]
fn closing_advances_the_motion_and_preserves_the_snapshot() {
    use loom_motion::{SwipeMotion, SwipeState};

    let mut motion = SwipeMotion::default();
    motion.settle(300., 0., true, false);
    let id = SwipeMotionObject::keep(motion.clone(), None).id;
    let mut expected = Run::new(-1., 10., motion);
    expected.close(10.1, true);
    assert!(loom_swipe_step(id, -1., 10., 10.1, true));
    let driver = find::<SwipeMotionObject>(id).unwrap();
    {
        let active = driver.motion.lock().unwrap();
        assert_eq!(active.body(), expected.motion.body());
        assert_eq!(active.state(), expected.motion.state());
    }
    assert!(loom_swipe_step(id, -1., 10.1, 10.2, false));
    assert_eq!(driver.motion.lock().unwrap().state(), SwipeState::Closed);
    assert!(crate::free(id));
    assert!(!loom_swipe_step(id, -1., 10., 10.1, true));
}
