pub use loom_strings::fill;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::values::STRING_BYTES;
    #[test]
    fn replacements_preserve_multibyte_literals_and_the_output_limit() {
        let args = ["é".to_string(), "🦀".to_string()];
        assert_eq!(
            fill("雨%2$@文%%🙂{0}%я%@界", &args).as_deref(),
            Some("雨🦀文%🙂é%яé界")
        );
        let exact = ["x".repeat(STRING_BYTES - "雨界".len())];
        assert_eq!(fill("雨%@界", &exact).unwrap().len(), STRING_BYTES);
        assert_eq!(fill("雨%@界!", &exact), None);
        assert_eq!(fill("雨界!%@", &exact), None);
    }

    #[test]
    fn fills_long_integers_and_keeps_plain_percent_signs() {
        for (template, args, expected) in [
            ("%ld of %lld", vec!["1", "2"], "1 of 2"),
            ("%2$lld after %1$ld", vec!["1", "2"], "2 after 1"),
            ("%llld %l@ %l", vec!["1"], "%llld %l@ %l"),
            ("100% of %@, {0}%", vec!["a"], "100% of a, a%"),
            ("%2$@/{0}", vec!["", "🌐\0x"], "🌐\0x/"),
        ] {
            assert_eq!(
                fill(
                    template,
                    &args.into_iter().map(str::to_owned).collect::<Vec<_>>()
                )
                .as_deref(),
                Some(expected)
            );
        }
    }
}
