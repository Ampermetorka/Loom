#[repr(C)]
#[derive(Default)]
pub struct Presentation {
    pub visual_effect: bool,
    pub content_below: bool,
    pub redirects_mouse: bool,
    pub releases_pointer_lock: bool,
    pub strip_border: bool,
    pub blocks_scroll: bool,
    pub accepts_chrome: bool,
    pub accepts_content: bool,
    pub repositions: bool,
    pub monitors_keys: bool,
    pub monitors_presses: bool,
    pub binds_escape: bool,
}

pub fn presentation(effect: bool, below: bool, redirects: bool, passive: bool, full: bool, sheet: bool) -> Presentation {
    let redirects_mouse = redirects && !passive;
    Presentation {
        visual_effect: effect && !passive,
        content_below: below && !passive,
        redirects_mouse,
        releases_pointer_lock: !passive,
        strip_border: full || below && !passive,
        blocks_scroll: !redirects_mouse,
        accepts_chrome: !redirects_mouse,
        accepts_content: true,
        repositions: !full && !(below && !passive) && sheet,
        monitors_keys: !passive,
        monitors_presses: redirects_mouse,
        binds_escape: !passive && !redirects,
    }
}

#[repr(C)]
#[derive(Default)]
pub struct Source {
    pub select_region: bool,
    pub restore_container: bool,
    pub hold_view: bool,
    pub hold_region: bool,
}

pub fn source(started: bool, view: bool, region: bool) -> Source {
    Source {
        select_region: !view && region,
        restore_container: !started,
        hold_view: started && view,
        hold_region: started && !view && region,
    }
}
