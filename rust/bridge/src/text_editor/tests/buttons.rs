use super::*;

fn row(text: &str, width: f64, runs: &[usize], buttons: &[(usize, bool, f64)]) -> Vec<u8> {
    let mut packet = Packet(Output(typed(state_runs(0..0, text, width, runs))));
    packet.0.0[0] = 6;
    packet.0.0.push(1);
    packet.0.flag(false);
    packet = packet.numbers(&[32., 6.]).counts(&[8]).numbers(&[7., 6.]);
    packet
        .0
        .list(buttons.iter(), |output, &(count, link, badge)| {
            output.count(count);
            output.flag(link);
            output.number(badge);
        });
    packet.0.0
}

#[test]
fn the_button_row_returns_the_frames_and_the_text_at_its_drawn_positions() {
    let id = opened("Body", 368.);
    let packet = row(
        "OpenOpen\nthe settings",
        368.,
        &[4, 5, 12],
        &[(4, false, 28.), (17, false, 0.)],
    );
    let answer = read(lay(id, &packet));
    let joined = row(
        "OpenOpen\nthe settings",
        368.,
        &[21],
        &[(4, false, 28.), (17, false, 0.)],
    );
    assert_eq!(read(lay(id, &joined)), answer);
    let mut output = Input(&answer);
    assert_eq!(output.number(), Some(32.));
    assert_eq!(output.count(), Some(2));
    for (x, width, label_x, title) in [
        (0., 96., 28., "Open"),
        (102., 184., 109., "Open the settings"),
    ] {
        assert_eq!(
            output.frame().unwrap(),
            Frame {
                x,
                y: 0.,
                width,
                height: 32.
            }
        );
        assert_eq!(
            output.frame(),
            Some(Frame {
                x: label_x,
                y: 6.,
                width: title.len() as f64 * 10.,
                height: 20.
            })
        );
        assert_eq!(output.number(), Some(7.));
        assert_eq!(output.flag(), Some(false));
        assert_eq!(output.count(), Some(title.len()));
        assert_eq!(output.text().as_deref(), Some(title));
    }
    output.end(()).unwrap();
    assert_eq!(text(id), "Body");
    assert!(free(id));
}

#[test]
fn fitting_a_row_does_not_replace_the_document_or_its_undo_and_redo() {
    let id = open(0, &[]).id;
    assert!(released(id, &with_numbers(0..0, "Body", true, 1)).is_empty());
    assert!(released(id, &with_numbers(4..4, "!", false, 2)).is_empty());
    let narrow = row("Open", 53., &[4], &[(4, false, 0.)]);
    let saved = read(lay(id, &narrow));
    assert_eq!(text(id), "Body!");
    released(id, &with_numbers(0..0, "", false, 3));
    assert_eq!(text(id), "Body");
    let mut output = Input(&saved);
    assert_eq!(output.number(), Some(32.));
    assert_eq!(output.count(), Some(1));
    assert_eq!(output.frame().unwrap().width, 52.);
    assert_eq!(output.frame().unwrap().x, 6.);
    assert_eq!(output.number(), Some(6.));
    assert_eq!(output.flag(), Some(false));
    assert_eq!(output.count(), Some(4));
    assert_eq!(output.text().as_deref(), Some("Open"));
    output.end(()).unwrap();
    let rtl = row("אבגדהוז", 40., &[7], &[(7, false, 0.)]);
    let clipped = read(lay(id, &rtl));
    let mut output = Input(&clipped);
    assert_eq!(output.number(), Some(32.));
    assert_eq!(output.count(), Some(1));
    let button = output.frame().unwrap();
    let label = output.frame().unwrap();
    assert!(label.x >= button.x && label.x + label.width <= button.x + button.width);
    assert_eq!(output.number(), Some(6.));
    assert_eq!(output.flag(), Some(true));
    let kept = output.count().unwrap();
    assert!((1..7).contains(&kept));
    let prefix: String = "אבגדהוז".chars().take(kept).collect();
    assert_eq!(output.text().unwrap(), format!("{prefix}…"));
    output.end(()).unwrap();
    released(id, &with_numbers(0..0, "", false, 4));
    assert_eq!(text(id), "Body!");
    assert_eq!(edit(id, |editor| editor.layout.text().number(4)), Some(0));
    assert!(free(id));
}

#[test]
fn a_blank_label_keeps_its_place_and_a_row_without_width_has_no_buttons() {
    let id = opened("Body", 100.);
    let buttons = [(0, false, 0.), (4, false, 0.)];
    let hidden = read(lay(id, &row("Open", 0., &[4], &buttons)));
    let mut output = Input(&hidden);
    assert_eq!(output.number(), Some(0.));
    assert_eq!(output.count(), Some(0));
    output.end(()).unwrap();
    let packed = read(lay(id, &row("Open", 368., &[4], &buttons)));
    let mut output = Input(&packed);
    assert_eq!(output.number(), Some(32.));
    assert_eq!(output.count(), Some(2));
    for (x, title) in [(0., ""), (20., "Open")] {
        let button = output.frame().unwrap();
        let label = output.frame().unwrap();
        assert_eq!(button.x, x);
        assert_eq!(label.x, x + 7.);
        assert_eq!(label.width, title.len() as f64 * 10.);
        assert_eq!(button.width, label.width + 14.);
        assert_eq!(output.number(), Some(7.));
        assert_eq!(output.flag(), Some(false));
        assert_eq!(output.count(), Some(title.len()));
        assert_eq!(output.text().as_deref(), Some(title));
    }
    output.end(()).unwrap();
    assert!(free(id));
}

#[test]
fn incomplete_rows_and_a_boundary_inside_a_surrogate_pair_are_rejected() {
    let id = opened("Body", 100.);
    let valid = row("a🦆b", 368., &[4], &[(3, false, 0.), (1, true, 0.)]);
    for end in 0..valid.len() {
        assert_eq!(lay(id, &valid[..end]).state, REFUSED);
    }
    for bad in [
        [valid.as_slice(), &[0]].concat(),
        row("a🦆b", 368., &[4], &[(2, false, 0.), (2, true, 0.)]),
        row("ab", 368., &[1], &[(2, false, 0.)]),
        row("ab", 368., &[3], &[(2, false, 0.)]),
        row("ab", 368., &[2], &[(1, false, 0.)]),
        row("ab", 368., &[2], &[(3, false, 0.)]),
        row("ab", 368., &[2], &[(2, false, f64::NAN)]),
    ] {
        assert_eq!(lay(id, &bad).state, REFUSED);
    }
    assert_eq!(text(id), "Body");
    let bytes = read(lay(id, &valid));
    let mut output = Input(&bytes);
    assert_eq!(output.number(), Some(32.));
    assert_eq!(output.count(), Some(2));
    for (title, length, padding) in [("a🦆", 3, 7.), ("b", 1, 0.)] {
        let button = output.frame().unwrap();
        let label = output.frame().unwrap();
        assert_eq!(button.width, label.width + padding * 2.);
        assert_eq!(output.number(), Some(padding));
        assert_eq!(output.flag(), Some(false));
        assert_eq!(output.count(), Some(length));
        assert_eq!(output.text().as_deref(), Some(title));
    }
    output.end(()).unwrap();
    assert!(free(id));
}
