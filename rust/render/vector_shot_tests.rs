use super::*;
use std::rc::Rc;

#[test]
fn a_short_drawing_is_kept_by_its_name_unless_it_is_dashed() {
    let _guard = media::tests::exclusive();
    let kept = |attributes: &str| {
        let bytes = scroll_document(&format!(r#"Svg("""<svg viewBox="0 0 100 100"><path d='M20 10 L80 10 L80 50 Z' {attributes}/></svg>""").frame(width: 100, height: 100)"#));
        let surface = PageSurface { viewport: Size { width: 200., height: 160. }, ..Default::default() };
        let mut measure = DesktopMeasurer::new(1.);
        let mut page = Page::open_bytes(&bytes, Trust::App, &[], &[], surface, &mut measure).unwrap();
        let snapshot = page.step(&[], &[], surface, &mut measure).unwrap();
        let mut native = NativePage::default();
        let scene = native.proof_scene(&snapshot).unwrap();
        let mut presenter = Presenter::default();
        let screen = Surface { width: 200., height: 160., scale: 1., effects: false };
        let [(first, before), (second, after)] = [1, 2].map(|display| {
            presenter.update(screen, Revision { display, ..scene.revision() }, scene.frame()).unwrap();
            let mut paths = presenter.scene.as_ref().unwrap().items().iter().filter_map(|item| match &item.shape {
                Shape::Path(path, _) => Some(path),
                _ => None,
            });
            let path = paths.next().unwrap();
            assert!(paths.next().is_none());
            let stage = &presenter.stage;
            let key = stage.paths.iter().flatten().flatten().chain(stage.earlier_long_paths.values())
                .find(|cached| cached.outline.key == path.key)
                .map_or(0, |cached| {
                    assert!(Rc::ptr_eq(&cached.outline.contours, &path.contours));
                    cached.outline.key
                });
            (key, Rc::clone(&path.contours))
        });
        assert_eq!(first, second);
        (first, Rc::ptr_eq(&before, &after))
    };
    let (solid, reused) = kept("fill='#ff0000'");
    assert_ne!(solid, 0);
    assert!(reused);
    assert_eq!(kept("fill='none' stroke='#ff0000' stroke-width='4' stroke-dasharray='6 4'"), (0, false));
}
