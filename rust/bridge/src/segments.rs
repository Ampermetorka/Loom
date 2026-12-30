use crate::scroll::ControlRect;
use loom_runtime::{controls::segments, model::Frame};

fn frames(slots: &[ControlRect]) -> Vec<Frame> {
    slots.iter().map(|&slot| slot.into()).collect()
}

pub fn selection(position: f64, slots: &[ControlRect]) -> ControlRect {
    segments::selection_in(&frames(slots), position)
        .map(Into::into)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f64, width: f64) -> ControlRect {
        ControlRect {
            x,
            y: 3.,
            width,
            height: 34.,
        }
    }

    fn fit(widths: &mut [f64], space: f64, allowance: f64) -> bool {
        segments::fit_widths(widths, space, allowance, &mut Vec::new())
    }

    fn position(x: f64, slots: &[ControlRect]) -> f64 {
        segments::position(x, &frames(slots))
    }

    #[test]
    fn widths_fit_the_space_or_are_refused() {
        let mut none: [f64; 0] = [];
        assert!(fit(&mut none, 100., 10.));
        let mut wide = [80., 80.];
        assert!(!fit(&mut wide, 100., 10.));
        let mut narrow = [40., 20.];
        assert!(fit(&mut narrow, 100., 10.));
        assert_eq!(narrow, [50., 50.]);
    }

    #[test]
    fn a_centre_between_two_slots_is_a_position_between_them() {
        let slots = [
            ControlRect {
                x: 0.,
                y: 0.,
                width: 40.,
                height: 30.,
            },
            ControlRect {
                x: 40.,
                y: 0.,
                width: 60.,
                height: 30.,
            },
        ];
        assert!((position(45., &slots) - 0.5).abs() <= 0.0001);
    }

    #[test]
    fn fitting_refuses_only_past_the_allowance() {
        let mut none: [f64; 0] = [];
        assert!(fit(&mut none, 0., 0.));
        let mut wide = [60., 60.];
        assert!(!fit(&mut wide, 100., 6.));
        assert_eq!(wide, [60., 60.]);
        let mut tight = [52., 52.];
        assert!(fit(&mut tight, 100., 6.));
        assert_eq!(tight, [50., 50.]);
        let mut allowed = [60., 60.];
        assert!(fit(&mut allowed, 100., 20.));
        assert_eq!(allowed, [50., 50.]);
    }

    #[test]
    fn no_slots_give_an_empty_selection() {
        let empty = selection(1., &[]);
        assert_eq!(
            (empty.x, empty.y, empty.width, empty.height),
            (0., 0., 0., 0.)
        );
        assert_eq!(position(10., &[]), 0.);
    }

    #[test]
    fn a_selection_between_two_slots_blends_them() {
        let slots = [rect(3., 100.), rect(103., 50.)];
        let half = selection(0.5, &slots);
        assert_eq!(
            (half.x, half.y, half.width, half.height),
            (53., 3., 75., 34.)
        );
        let past = selection(9., &slots);
        assert_eq!((past.x, past.width), (103., 50.));
        assert_eq!(position(90.5, &slots), 0.5);
    }
}
