pub fn step(index: isize) -> usize {
    index.max(0) as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_below_zero_reads_as_the_first_step() {
        assert_eq!((step(-2), step(-3)), (0, 0));
    }
}
