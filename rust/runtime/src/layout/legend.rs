use crate::model::Frame;

pub const SIDE: f64 = 16.0;
pub const CHIP_HEIGHT: f64 = 30.0;
pub const GAP: f64 = 8.0;
pub const TITLE_PADDING: f64 = 40.0;
pub const PLOT_HEIGHT: f64 = 250.0;
pub const ERROR_HEIGHT: f64 = 338.0;
pub const CARD_HEIGHT: f64 = 308.0;
pub const LETTER: f64 = 8.2;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shown {
    Whole,
    Prefix(u32),
    Nothing,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Chip {
    pub frame: Frame,
    pub shown: Shown,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Legend {
    pub above: f64,
    pub letters: Vec<u32>,
}

impl Legend {
    pub fn height(&self, width: f64) -> f64 {
        let estimate = |index: usize, shown| match shown {
            Shown::Whole => self.letters[index] as f64 * LETTER,
            Shown::Prefix(count) => (count as f64 + 1.0) * LETTER,
            Shown::Nothing => 0.0,
        };
        self.above + arrange(&self.letters, width, estimate, |_| ())
    }
}

pub fn chips(
    letters: &[u32],
    width: f64,
    measure: impl FnMut(usize, Shown) -> f64,
) -> (Vec<Chip>, f64) {
    let mut found = Vec::with_capacity(letters.len());
    let height = arrange(letters, width, measure, |chip| found.push(chip));
    (found, height)
}

fn arrange(
    letters: &[u32],
    width: f64,
    mut measure: impl FnMut(usize, Shown) -> f64,
    mut add: impl FnMut(Chip),
) -> f64 {
    if letters.len() < 2 {
        return 0.0;
    }
    let (mut x, mut y) = (SIDE, 0.0);
    let end = width - SIDE;
    let row = (end - SIDE).max(0.0);
    for (index, &count) in letters.iter().enumerate() {
        let available = width - SIDE * 2.0 - TITLE_PADDING;
        let (shown, title) = fit(count, available, |shown| measure(index, shown));
        let chip = (title + TITLE_PADDING).ceil().min(row);
        if x > SIDE && x + chip > end {
            x = SIDE;
            y += CHIP_HEIGHT + GAP;
        }
        add(Chip {
            frame: Frame {
                x,
                y,
                width: chip,
                height: CHIP_HEIGHT,
            },
            shown,
        });
        x += chip + GAP;
    }
    y + CHIP_HEIGHT
}

fn fit(count: u32, available: f64, mut measure: impl FnMut(Shown) -> f64) -> (Shown, f64) {
    let whole = measure(Shown::Whole);
    if whole <= available {
        return (Shown::Whole, whole);
    }
    let mut best = (Shown::Prefix(0), measure(Shown::Prefix(0)));
    if best.1 > available {
        return (Shown::Nothing, 0.0);
    }
    let (mut low, mut high) = (0, count);
    while low < high {
        let middle = low + (high - low).div_ceil(2);
        let width = measure(Shown::Prefix(middle));
        if width <= available {
            best = (Shown::Prefix(middle), width);
            low = middle;
        } else {
            high = middle - 1;
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    fn letters(titles: &[&str]) -> Vec<u32> {
        titles.iter().map(|t| t.len() as u32).collect()
    }

    #[test]
    fn legend_uses_both_side_insets_exactly_once() {
        let layout = |width| chips(&[1, 1], width, |_, _| 40.0);
        let exact = layout(200.0);
        assert_eq!(exact.0[1].frame.x + exact.0[1].frame.width, 184.0);
        assert_eq!(exact.1, 30.0);
        assert_eq!(layout(208.0).1, 30.0);
        assert_eq!(layout(199.0).1, 68.0);
    }

    #[test]
    fn long_chip_stays_inside_its_wrapping_row() {
        let (found, height) = chips(&letters(&["Very long series", "Short"]), 120.0, |index, shown| {
            if index == 0 && shown == Shown::Whole { 280.0 } else { 26.0 }
        });
        assert_eq!(found.len(), 2);
        assert!(found.iter().all(|c| c.frame.x + c.frame.width <= 120.0 - SIDE));
        assert_eq!(height, 68.0);
    }

    #[test]
    fn legend_reuses_the_width_of_the_fitted_title() {
        let mut measured = Vec::new();
        let (found, height) = chips(&letters(&["abcdef", "AB"]), 112.0, |index, shown| {
            measured.push((index, shown));
            match shown {
                Shown::Whole => [60.0, 20.0][index],
                Shown::Prefix(count) => (count as f64 + 1.0) * 10.0,
                Shown::Nothing => 0.0,
            }
        });
        assert_eq!(measured.iter().filter(|m| **m == (0, Shown::Prefix(3))).count(), 1);
        assert_eq!(measured.iter().filter(|m| m.0 == 1).count(), 1);
        assert_eq!(found.iter().map(|c| c.frame.width).collect::<Vec<_>>(), [80.0, 60.0]);
        assert_eq!(found[0].shown, Shown::Prefix(3));
        assert_eq!(height, 68.0);
    }

    #[test]
    fn legend_layout_and_skeleton_height() {
        let height = |above, letters: Vec<u32>| Legend { above, letters }.height(360.0);
        assert_eq!(height(0.0, letters(&["Only"])), 0.0);
        let many = letters(&["Joined", "Left", "Muted", "Unmuted", "Notifications"]);
        assert_eq!(chips(&many, 360.0, |_, _| 40.0).0.len(), 5);
        assert!(height(0.0, many) >= 68.0);
        assert_eq!(height(CARD_HEIGHT, vec![6; 1]), 308.0);
        assert!(height(CARD_HEIGHT, vec![6; 4]) > 308.0);
    }
}
