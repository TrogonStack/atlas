//! Natural order for identifiers that carry numbers, such as decision
//! record ids. `9` sorts before `10` and `ADR-9` before `ADR-10`.
//!
//! The rule splits each value into runs of ASCII digits and runs of other
//! bytes. Two digit runs compare by numeric value: leading zeros are
//! stripped, then the shorter run is smaller and equal lengths compare by
//! bytes, so a 64-digit run never overflows. Any other pair of runs
//! compares by bytes. A value that runs out of runs first is smaller.
//! Values that are still equal, such as `7` and `0007`, fall back to the
//! shorter value first and then to plain bytes, so the order is total and
//! deterministic.
//!
//! Splitting on ASCII digit bytes is safe for UTF-8 input: no byte of a
//! multi-byte sequence is an ASCII digit.

use std::cmp::Ordering;

/// Compares two values in natural order. See the module docs for the rule.
#[must_use]
pub fn compare(a: &str, b: &str) -> Ordering {
    let (mut left, mut right) = (a.as_bytes(), b.as_bytes());
    loop {
        match (left.is_empty(), right.is_empty()) {
            (true, true) => break,
            (true, false) => return Ordering::Less,
            (false, true) => return Ordering::Greater,
            (false, false) => {}
        }
        let (run_a, rest_a) = next_run(left);
        let (run_b, rest_b) = next_run(right);
        let order = if is_digit_run(run_a) && is_digit_run(run_b) {
            compare_numbers(run_a, run_b)
        } else {
            run_a.cmp(run_b)
        };
        if order != Ordering::Equal {
            return order;
        }
        left = rest_a;
        right = rest_b;
    }
    a.len()
        .cmp(&b.len())
        .then_with(|| a.as_bytes().cmp(b.as_bytes()))
}

fn is_digit_run(run: &[u8]) -> bool {
    run.first().is_some_and(u8::is_ascii_digit)
}

fn next_run(bytes: &[u8]) -> (&[u8], &[u8]) {
    let digit = bytes.first().is_some_and(u8::is_ascii_digit);
    let end = bytes
        .iter()
        .position(|byte| byte.is_ascii_digit() != digit)
        .unwrap_or(bytes.len());
    bytes.split_at(end)
}

fn compare_numbers(a: &[u8], b: &[u8]) -> Ordering {
    let a = strip_leading_zeros(a);
    let b = strip_leading_zeros(b);
    a.len().cmp(&b.len()).then_with(|| a.cmp(b))
}

fn strip_leading_zeros(run: &[u8]) -> &[u8] {
    let start = run
        .iter()
        .position(|byte| *byte != b'0')
        .unwrap_or(run.len());
    &run[start..]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sorted(values: &[&str]) -> Vec<String> {
        let mut values: Vec<String> = values.iter().map(ToString::to_string).collect();
        values.sort_by(|a, b| compare(a, b));
        values
    }

    #[test]
    fn numbers_order_by_value() {
        assert_eq!(compare("9", "10"), Ordering::Less);
        assert_eq!(compare("10", "9"), Ordering::Greater);
        assert_eq!(sorted(&["10", "2", "1", "100"]), ["1", "2", "10", "100"]);
    }

    #[test]
    fn equal_values_put_the_shorter_spelling_first() {
        assert_eq!(compare("7", "0007"), Ordering::Less);
        assert_eq!(compare("0007", "7"), Ordering::Greater);
        assert_eq!(compare("07", "0007"), Ordering::Less);
        assert_eq!(compare("0007", "0007"), Ordering::Equal);
        assert_eq!(compare("0", "000"), Ordering::Less);
    }

    #[test]
    fn prefixed_numbers_order_by_value() {
        assert_eq!(compare("ADR-9", "ADR-10"), Ordering::Less);
        assert_eq!(
            sorted(&["ADR-10", "ADR-9", "ADR-0010", "ADR-1"]),
            ["ADR-1", "ADR-9", "ADR-10", "ADR-0010"]
        );
    }

    #[test]
    fn mixed_widths_interleave_by_value() {
        assert_eq!(
            sorted(&["0010", "9", "10", "0007", "7", "0001"]),
            ["0001", "7", "0007", "9", "10", "0010"]
        );
    }

    #[test]
    fn sixty_four_digit_numbers_compare_without_overflow() {
        let largest = "9".repeat(64);
        let power = format!("1{}", "0".repeat(63));
        let padded = format!("{}123", "0".repeat(61));
        assert_eq!(compare(&power, &largest), Ordering::Less);
        assert_eq!(compare(&padded, &power), Ordering::Less);
        assert_eq!(compare("123", &padded), Ordering::Less);
        assert_eq!(
            sorted(&[&largest, &power, &padded, "9"]),
            ["9".to_string(), padded, power, largest]
        );
    }

    #[test]
    fn digit_and_text_runs_compare_by_bytes() {
        assert_eq!(compare("1a", "a1"), Ordering::Less);
        assert_eq!(compare("a", "a1"), Ordering::Less);
        assert_eq!(compare("a10b", "a9c"), Ordering::Greater);
    }

    #[test]
    fn order_is_total_and_consistent() {
        let values = [
            "", "0", "00", "7", "0007", "9", "10", "0010", "a", "a1", "a01", "a9", "a10", "1a",
            "ADR-9", "ADR-10", "ADR-010", "é1", "é10", "x-0", "x-00",
        ];
        for a in values {
            assert_eq!(compare(a, a), Ordering::Equal, "{a:?}");
            for b in values {
                assert_eq!(compare(a, b), compare(b, a).reverse(), "{a:?} {b:?}");
                if compare(a, b) == Ordering::Equal {
                    assert_eq!(a, b);
                }
                for c in values {
                    if compare(a, b) != Ordering::Greater && compare(b, c) != Ordering::Greater {
                        assert_ne!(compare(a, c), Ordering::Greater, "{a:?} {b:?} {c:?}");
                    }
                }
            }
        }
    }
}
