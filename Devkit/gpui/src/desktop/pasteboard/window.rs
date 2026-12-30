use super::{Changes, Clipboard, Contents, PATIENCE, wayland::OWN};
use futures::executor::block_on;
use gpui::{App, ClipboardFormats};
use std::{
    cell::RefCell,
    rc::Rc,
    sync::{Arc, OnceLock},
};

static CHANGES: OnceLock<Changes> = OnceLock::new();

thread_local! {
    static CLIPBOARD: RefCell<Option<Rc<dyn ClipboardFormats>>> = const { RefCell::new(None) };
}

struct Window;

fn clipboard() -> Option<Rc<dyn ClipboardFormats>> {
    CLIPBOARD.with_borrow(Clone::clone)
}

fn foreign(clipboard: &dyn ClipboardFormats) -> Option<Vec<String>> {
    Some(clipboard.offered()).filter(|formats| !formats.contains(&OWN))
}

impl Clipboard for Window {
    fn formats(&self) -> Vec<String> {
        clipboard().and_then(|clipboard| foreign(&*clipboard)).unwrap_or_default()
    }

    fn read(&self, format: &str, limit: usize) -> Option<Vec<u8>> {
        block_on(clipboard()?.read(format, limit, PATIENCE))
    }

    fn offer(&self, contents: Contents) -> bool {
        let marked = [(OWN.clone(), Arc::default())].into_iter().chain(contents).collect();
        clipboard().is_some_and(|clipboard| clipboard.write(marked))
    }
}

pub fn connect(changes: Changes) -> Option<Box<dyn Clipboard>> {
    wayland_client::Connection::connect_to_env().ok()?;
    CHANGES.set(changes).ok()?;
    Some(Box::new(Window))
}

pub fn follow(cx: &App) {
    if let (Some(changes), Some(clipboard)) = (CHANGES.get(), cx.clipboard_formats()) {
        join(*changes, clipboard);
    }
}

fn join(changes: Changes, clipboard: Rc<dyn ClipboardFormats>) {
    CLIPBOARD.set(Some(Rc::clone(&clipboard)));
    let source = Rc::clone(&clipboard);
    let publish = move || foreign(&*source).iter().for_each(|formats| changes.publish(formats));
    publish();
    clipboard.on_change(Box::new(publish));
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::Task;
    use safer_ffi::prelude::char_p;
    use std::{cell::Cell, time::Duration};

    type Formats = Vec<(String, Arc<[u8]>)>;

    #[derive(Default)]
    struct Desktop {
        copied: RefCell<Formats>,
        refuses: Cell<bool>,
        changed: RefCell<Option<Box<dyn FnMut()>>>,
    }

    impl Desktop {
        fn copies(&self, format: &str, data: &[u8]) {
            self.copied.replace(vec![(format.into(), data.into())]);
            self.changed.borrow_mut().as_mut().unwrap()();
        }
    }

    impl ClipboardFormats for Desktop {
        fn offered(&self) -> Vec<String> {
            self.copied.borrow().iter().map(|(format, _)| format.clone()).collect()
        }

        fn read(&self, format: &str, limit: usize, patience: Duration) -> Task<Option<Vec<u8>>> {
            assert_eq!(patience, PATIENCE);
            let copied = self.copied.borrow();
            let found = copied.iter().find(|(offered, data)| offered == format && data.len() <= limit);
            Task::ready(found.map(|(_, data)| data.to_vec()))
        }

        fn write(&self, formats: Formats) -> bool {
            if !self.refuses.get() {
                self.copied.replace(formats);
                self.changed.borrow_mut().as_mut().unwrap()();
            }
            !self.refuses.get()
        }

        fn on_change(&self, changed: Box<dyn FnMut()>) {
            self.changed.replace(Some(changed));
        }
    }

    #[test]
    fn without_data_control_the_window_shares_every_format() {
        thread_local! {
            static HEARD: RefCell<Vec<Vec<String>>> = const { RefCell::new(Vec::new()) };
        }
        extern "C" fn changed(_: char_p::Raw) {
            HEARD.with_borrow_mut(|heard| heard.push(Window.formats()));
        }
        assert!(!Window.offer(vec![("text/html".into(), b"early"[..].into())]));
        let desktop = Rc::new(Desktop::default());
        desktop.copied.replace(vec![("text/plain".into(), b"there before"[..].into())]);
        join(Changes(changed), desktop.clone());
        assert_eq!(HEARD.take(), [["text/plain"]]);
        assert_eq!(Window.formats(), ["text/plain"]);
        assert_eq!(Window.read("text/plain", 12).as_deref(), Some(&b"there before"[..]));
        assert_eq!(Window.read("text/plain", 11), None);

        assert!(Window.offer(vec![("text/html".into(), b"<b>own</b>"[..].into())]));
        assert_eq!(desktop.copied.borrow()[0].0, *OWN);
        assert_eq!(desktop.copied.borrow()[1], ("text/html".into(), b"<b>own</b>"[..].into()));
        assert!(Window.formats().is_empty());
        assert!(Window.offer(Vec::new()));
        assert!(HEARD.take().is_empty());

        desktop.copies("image/png", b"other");
        assert_eq!(HEARD.take(), [["image/png"]]);
        desktop.refuses.set(true);
        assert!(!Window.offer(vec![("text/html".into(), b"late"[..].into())]));
        assert_eq!(Window.formats(), ["image/png"]);
    }
}
