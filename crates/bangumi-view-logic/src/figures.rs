//! Numeric width reservation: every digit measured as an 8 (Argus
//! `src-gpui/src/frontend/tables/widths.rs:310-315`).
//!
//! The interface's digits are tabular (`tnum`), so every digit measures the
//! same and one measurement of the `8` form serves every value with as many
//! digits: a counter that changes keeps its width and the layout around it
//! does not jump.

/// Figures with every digit drawn as an 8 (Argus `widths.rs:310-315`).
pub fn figures(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_ascii_digit() { '8' } else { c })
        .collect()
}

/// How many digits `text` carries (what the reservation is keyed by).
pub fn digits(text: &str) -> usize {
    text.chars().filter(|c| c.is_ascii_digit()).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    // The fixtures are placeholder shapes, not interface copy: the contract
    // is the digit mapping, never what a rendered line says.

    #[test]
    fn every_digit_becomes_an_eight() {
        assert_eq!(figures("ab23cd / ef24gh"), "ab88cd / ef88gh");
        assert_eq!(figures("1.04MB"), "8.88MB");
        assert_eq!(figures("no digits"), "no digits");
    }

    #[test]
    fn the_same_digits_measure_alike() {
        // One measurement serves 9, 99 and 999 alike.
        assert_eq!(figures("9"), figures("7"));
        assert_eq!(figures("2024-12-20"), "8888-88-88");
    }

    #[test]
    fn digits_are_counted() {
        assert_eq!(digits("x23y"), 2);
        assert_eq!(digits("none"), 0);
    }
}
