use super::{guard, lend};

#[derive(Debug, Default, PartialEq)]
#[repr(C)]
struct Retention {
    evictions: usize,
    replace: bool,
    retain: bool,
}

fn retention(
    costs: &[i64],
    previous: isize,
    cost: i64,
    max_count: isize,
    max_cost: i64,
    evicting: bool,
) -> Retention {
    let limit = max_count.max(0) as usize;
    let mut bytes = i128::from(cost) + costs.iter().map(|&v| i128::from(v)).sum::<i128>();
    if !evicting && (costs.len() >= limit || bytes > i128::from(max_cost)) {
        return Retention::default();
    }
    let replaced = costs.get(previous as usize);
    let mut plan = Retention {
        replace: replaced.is_some(),
        retain: cost <= max_cost && limit > 0,
        ..Retention::default()
    };
    if !plan.retain {
        return plan;
    }
    let mut count = costs.len();
    if let Some(&old) = replaced {
        bytes -= i128::from(old);
        count -= 1;
    }
    for (index, &victim) in costs.iter().enumerate() {
        if count < limit && bytes <= i128::from(max_cost) {
            break;
        }
        if index != previous as usize {
            count -= 1;
            bytes -= i128::from(victim);
            plan.evictions += 1;
        }
    }
    plan
}

control_calls! {
    fn loom_prelude_retain(costs:*const i64, count:usize, previous:isize, cost:i64, max_count:isize, max_cost:i64, evicting:bool) -> Retention = Retention::default(),
        lend(costs, count, |values| match values {
            Some(values) => retention(values, previous, cost, max_count, max_cost, evicting),
            None if count == 0 => retention(&[], previous, cost, max_count, max_cost, evicting),
            None => Retention::default(),
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn room_is_checked_before_replacement_for_speculative_children() {
        let old = [2, 3];
        assert_eq!(retention(&old, 0, 2, 2, 7, false), Retention::default());
        assert_eq!(retention(&old, 1, 3, 3, 7, false), Retention::default());
        assert_eq!(
            retention(&old, 0, 2, 3, 7, false),
            Retention {
                evictions: 0,
                replace: true,
                retain: true
            }
        );
    }

    #[test]
    fn an_open_replaces_the_old_copy_even_when_nothing_can_be_retained() {
        let discard = Retention {
            replace: true,
            ..Retention::default()
        };
        assert_eq!(retention(&[4], 0, 7, 1, 5, true), discard);
        assert_eq!(retention(&[4], 0, 4, 0, 5, true), discard);
        assert_eq!(retention(&[4], -1, 7, 1, 5, true), Retention::default());
    }

    #[test]
    fn evict_the_shortest_prefix_of_other_documents_for_both_limits() {
        assert_eq!(retention(&[3, 3, 3], -1, 7, 8, 10, true).evictions, 2);
        assert_eq!(retention(&[3, 3, 3], -1, 0, 2, 10, true).evictions, 2);
        assert_eq!(retention(&[4, 1, 5], 0, 5, 3, 10, true).evictions, 1);
        assert_eq!(retention(&[2, 4, 3, 1], 1, 7, 4, 10, true).evictions, 2);
        assert_eq!(
            retention(&[i64::MAX], -1, 1, 2, i64::MAX, true).evictions,
            1
        );
        assert!(loom_prelude_retain(std::ptr::null(), 0, -1, 1, 1, 1, false).retain);
        assert!(!loom_prelude_retain(std::ptr::null(), 1, -1, 1, 1, 1, false).retain);
    }
}
