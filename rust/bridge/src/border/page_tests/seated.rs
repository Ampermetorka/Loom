use super::{key_entry::{FRAMES, Page}, *};
use loom_runtime::session::Input;
use std::cell::RefCell;

thread_local! { static TOLD: RefCell<Vec<(u64, Vec<u8>)>> = RefCell::default(); }

extern "C" fn hear(host: u64, kind: u32, request: u64, length: usize) {
    if kind == 32 {
        let mut bytes = vec![0; length];
        assert!(loom_bridge_read(request, bytes.as_mut_ptr(), length));
        TOLD.with_borrow_mut(|told| told.push((host, bytes)));
    }
}

const COUNTS: &str = "state count = 0\non add { count = count + 1; emit(\"counted\", count) }\nRect().fillWidth().fillHeight()";

fn add(page: &Page) {
    let event = [Input::Int(crate::commands::HANDLE), Input::Text("add"), Input::List(&[])];
    assert!(crate::command_page(page.0, &[Input::Text("send"), Input::Double(0.1), Input::List(&event), Input::Bool(false)]).is_some());
}

#[test]
fn a_host_hears_only_what_the_window_did_to_its_page() {
    let page = Page::measured(COUNTS, FRAMES, hear, &[]);
    TOLD.take();
    add(&page);
    crate::tell_page_host(page.0);
    assert!(TOLD.take().is_empty(), "a page without a window of its own answers only its caller");
    assert_eq!(crate::seat_page(page.0), Some(vec!["count".to_owned()]));
    assert_eq!(crate::seat_page(page.0), None, "a page stands in one window");
    page.set(0, int(2));
    crate::tell_page_host(page.0);
    assert!(TOLD.take().is_empty(), "the host has the answer to its own command");
    add(&page);
    assert!(TOLD.with_borrow(Vec::is_empty), "nothing is told while the page is at work");
    crate::tell_page_host(page.0);
    let told = TOLD.take();
    assert_eq!(told.len(), 1);
    let (host, outcome) = &told[0];
    assert_eq!(*host, 1);
    assert_eq!(outcome[12..20], [1, 0, 0, 0, 0, 0, 0, 0], "one changed slot, the first");
    assert!(outcome.windows(7).any(|part| part == b"counted"));
    crate::tell_page_host(page.0);
    assert!(TOLD.take().is_empty(), "an outcome is told once");
    crate::unseat_page(page.0);
    add(&page);
    crate::tell_page_host(page.0);
    assert!(TOLD.take().is_empty());
    assert!(crate::seat_page(page.0).is_some());
}
