#[repr(C)]
#[derive(Default)]
pub struct Flight {
    pub select_region: bool,
    pub restore_container: bool,
    pub hold_view: bool,
    pub hold_region: bool,
    pub resumes: bool,
    pub dim: f64,
    pub fade: f64,
}

pub fn flight(started: bool, view: bool, region: bool, live: bool) -> Flight {
    Flight {
        select_region: !view && region,
        restore_container: !started,
        hold_view: started && view,
        hold_region: started && !view && region,
        resumes: live,
        dim: if live { 0. } else { 0.4 },
        fade: if live { 0. } else { 0.15 },
    }
}
