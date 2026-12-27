//! How a text becomes a `Float64` (part 20 §20.2).
//!
//! The shape is an optional sign, digits with an optional point, and an optional exponent, and the
//! point needs a digit on at least one side of it rather than on both: `.5` and `5.` are decimals
//! here. This is a conversion of arbitrary text and not the lexer's own rule for a source file,
//! which is stricter - a source file writes a digit before the point and reads `.5` as a point and
//! then a number. `inf`, `infinity`, `nan` and every spelling of them are not decimals, so they are
//! not values this function answers; neither is a decimal whose nearest `Float64` leaves the finite
//! range. A `Float64` holds finite values only (part 07 YEV-TYPE-20), and
//! a conversion that cannot answer is a question with no answer, not a computation that left the
//! range: the fault YEV-TYPE-20 names belongs to arithmetic, and `float_parse` answers an optional
//! because the text it is given is source text that may name nothing at all.
//!
//! The value is the nearest `Float64` to the decimal the text holds. The interpreter takes that from
//! the host's parse of a text this module has already read as a plain decimal; the compiled path
//! emits the runtime's own parse, `yev_float_parse`, which is written from the same rule and held to
//! this one by `compiler/tests/float_parse.rs` on the same table, entry for entry.

/// The nearest `Float64` to the decimal `text` holds, or `None` when `text` names no value this
/// language holds: it is not a decimal, or its nearest float is outside the finite range.
pub fn parse(text: &str) -> Option<f64> {
    if !is_decimal(text) {
        return None;
    }
    // The shape is a plain decimal now, so the host's parse cannot reach its other spellings, and
    // its rounding is the nearest float's. A magnitude past the type arrives as an infinity.
    let value: f64 = text.parse().ok()?;
    value.is_finite().then_some(value)
}

/// Whether the whole text is a decimal: an optional sign, digits with an optional point, and an
/// optional exponent with a sign of its own and at least one digit.
fn is_decimal(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut at = 0;
    if matches!(bytes.first(), Some(&b'+') | Some(&b'-')) {
        at = 1;
    }
    let mut digits = 0;
    while matches!(bytes.get(at), Some(byte) if byte.is_ascii_digit()) {
        at += 1;
        digits += 1;
    }
    if bytes.get(at) == Some(&b'.') {
        at += 1;
        while matches!(bytes.get(at), Some(byte) if byte.is_ascii_digit()) {
            at += 1;
            digits += 1;
        }
    }
    // A point with no digit on either side names nothing: `.` is not a number and neither is `-`.
    if digits == 0 {
        return false;
    }
    if matches!(bytes.get(at), Some(&b'e') | Some(&b'E')) {
        at += 1;
        if matches!(bytes.get(at), Some(&b'+') | Some(&b'-')) {
            at += 1;
        }
        let first = at;
        while matches!(bytes.get(at), Some(byte) if byte.is_ascii_digit()) {
            at += 1;
        }
        if at == first {
            return false;
        }
    }
    at == bytes.len()
}

#[cfg(test)]
mod tests {
    use super::{is_decimal, parse};

    #[test]
    fn the_shape_is_a_decimal_and_nothing_else() {
        for text in [
            "0",
            "-0",
            "+1",
            "1.5",
            ".5",
            "5.",
            "1e5",
            "1E5",
            "1e+5",
            "1e-5",
            "-1.5e-300",
            "0.0000001",
            "17976931348623157",
            "1.7976931348623157e308",
        ] {
            assert!(is_decimal(text), "{text:?} is a decimal");
        }
        for text in [
            "", "+", "-", ".", "-.", "e5", "1e", "1e+", "1e-", "inf", "Infinity", "nan", "NaN",
            " 1.5", "1.5 ", "1.5\n", "0x10", "1_000", "1,5", "--1", "1.5.5", "1e5e5", "١٫٥",
        ] {
            assert!(!is_decimal(text), "{text:?} is not a decimal");
        }
    }

    #[test]
    fn a_decimal_answers_its_nearest_float_and_the_range_is_the_types() {
        assert_eq!(parse("1.5"), Some(1.5));
        assert_eq!(parse("2.5"), Some(2.5));
        assert_eq!(parse("1e300"), Some(1e300));
        assert_eq!(parse("-0.0").map(f64::to_bits), Some((-0.0f64).to_bits()));
        assert_eq!(parse("5e-324"), Some(5e-324));
        assert_eq!(parse("1.7976931348623157e308"), Some(f64::MAX));
        // A decimal whose nearest float leaves the range names no value this language holds, and
        // one that is not a decimal names none either: the answer is the same `None` for both,
        // because the caller's question is the same question.
        for text in [
            "1.7976931348623159e308",
            "1e400",
            "-1e400",
            "1e309",
            "inf",
            "infinity",
            "nan",
        ] {
            assert_eq!(parse(text), None, "{text:?} names no value");
        }
    }
}
