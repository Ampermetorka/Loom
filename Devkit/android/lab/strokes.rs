pub const COUNT: usize = 10;

pub fn reverse(index: usize) -> bool {
    index >= COUNT / 2
}

pub fn longest(gaps: &[f64]) -> Vec<usize> {
    let mut order: Vec<_> = (1..gaps.len()).collect();
    order.sort_by(|&a, &b| gaps[b].total_cmp(&gaps[a]));
    order.truncate(10);
    order
}

pub fn message(id: &str) -> Option<u32> {
    id.strip_prefix('m')?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_toward_older_messages_before_reversing() {
        let direction: Vec<_> = (0..COUNT).map(reverse).collect();
        assert_eq!(direction, [false, false, false, false, false, true, true, true, true, true]);
    }

    #[test]
    fn excludes_time_before_first_presentation() {
        let mut gaps = vec![700., 2., 55., 71., 35., 54., 93., 16., 88., 100., 4., 18., 40.];
        assert_eq!(longest(&gaps), [9, 6, 8, 3, 2, 5, 12, 4, 11, 7]);
        gaps.truncate(1);
        assert!(longest(&gaps).is_empty());
    }

    #[test]
    fn accepts_only_numeric_visible_message_ids() {
        assert_eq!(message("m1200"), Some(1200));
        for id in ["m", "m-1", "menu", "m123.text", "profile"] {
            assert_eq!(message(id), None);
        }
    }
}
