//! YEV's own float text, held to the answers the interpreter has always given.
//!
//! The interpreter wrote a `Float64` with the host's own shortest-round-trip formatting, and that
//! is what every corpus case was recorded against. This holds YEV's formatter to the same answers,
//! byte for byte, over the values that matter at the ends of the type and over a seeded sweep of
//! bit patterns: a formatter that is one digit long, one digit short, that prints an exponent, or
//! that keeps a trailing `.0` disagrees with one of them.

use yev::float_text::format;

/// What `print` answered before: the host's shortest round-trip text, with `-0.0` written as `0`.
fn recorded(value: f64) -> String {
    if value == 0.0 {
        "0".to_string()
    } else {
        value.to_string()
    }
}

fn check(value: f64) {
    let ours = format(value);
    let theirs = recorded(value);
    assert_eq!(ours, theirs, "for {value:?} ({:#018x})", value.to_bits());
    // A shortest round-trip text reads back as the value it came from. `-0.0` is the one value
    // whose text is another value's: YEV writes it as `0` (part 07 §7.1).
    if value != 0.0 {
        assert_eq!(
            ours.parse::<f64>().unwrap().to_bits(),
            value.to_bits(),
            "for {ours}"
        );
    }
}

#[test]
fn the_measured_values_are_written_as_measured() {
    for value in [
        0.1 + 0.2,
        1.0 / 3.0,
        1e20,
        1e-7,
        123456789012345678.0,
        1e308,
        100.0,
        1e16,
        0.0,
        -0.0,
        1.0,
        -1.0,
        0.5,
        2.5,
        -2.5,
        1e-323,
        f64::MIN_POSITIVE,
        f64::MAX,
        f64::MIN,
        9007199254740992.0,
        9007199254740993.0,
        4503599627370495.5,
    ] {
        check(value);
    }
    for power in -320..=308 {
        check(format!("1e{power}").parse::<f64>().unwrap());
    }
}

#[test]
fn the_ends_of_the_type_are_written_exactly() {
    for bits in [
        1u64,
        2,
        3,
        (1 << 52) - 1,
        1 << 52,
        (1 << 52) + 1,
        0x7fef_ffff_ffff_ffff,
    ] {
        check(f64::from_bits(bits));
        check(-f64::from_bits(bits));
    }
}

#[test]
fn a_seeded_sweep_of_bit_patterns_agrees() {
    // The gate's share of the seeded sweep: two thousand patterns, which costs a fraction of a
    // second. The long sweep is `two_hundred_thousand_patterns_agree`, marked `#[ignore]` and run
    // once per increment with `--ignored`, because the property does not change between increments
    // and a gate nobody can run in one command is a gate that gets skipped.
    let mut state: u64 = 0x2545_f491_4f6c_dd1d;
    for _ in 0..2_000 {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        let value = f64::from_bits(state);
        if !value.is_finite() {
            continue;
        }
        check(value);
    }
}

#[test]
#[ignore = "the long sweep: two hundred thousand patterns, run once per increment with --ignored"]
fn two_hundred_thousand_patterns_agree() {
    // Two hundred thousand patterns, or the count named in `YEV_SWEEP_PATTERNS`: the continuous
    // integration job runs a bounded share of the sweep, and the default stays the sweep, which is
    // what the local per-increment run uses (part 16 §16.5).
    let count: usize = std::env::var("YEV_SWEEP_PATTERNS")
        .ok()
        .and_then(|count| count.parse().ok())
        .unwrap_or(200_000);
    let mut state: u64 = 0x2545_f491_4f6c_dd1d;
    for _ in 0..count {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        let value = f64::from_bits(state);
        if !value.is_finite() {
            continue;
        }
        check(value);
    }
}

#[test]
fn every_small_integer_is_written_as_a_whole_number() {
    for number in -200_000i64..=200_000 {
        check(number as f64);
    }
}
