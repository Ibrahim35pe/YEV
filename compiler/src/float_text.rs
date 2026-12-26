//! How `print` writes a `Float64` (part 07 §7.1).
//!
//! The rule is the one a reader expects and the one the interpreter has always answered: the
//! shortest decimal that reads back as this value, written out in full with no exponent and no
//! trailing `.0`, and `-0.0` written as `0`.
//!
//! The digits are found from the value's exact decimal expansion rather than from a table of
//! powers of five. Every double is `m * 2^e`, so its expansion terminates: `m * 5^-e / 10^-e` when
//! `e` is negative and `m * 2^e` when it is not. The same holds for the two midpoints that bound
//! the values which read back as this one, so the shortest form is the shortest decimal inside
//! that interval, and both ends of it are compared exactly as digit strings. Nothing here is
//! approximate, and nothing here is transcribed from another implementation.

/// A non-negative integer as limbs, least significant first, base 2^32.
#[derive(Clone)]
struct Big(Vec<u32>);

impl Big {
    fn from_u64(value: u64) -> Big {
        let mut limbs = vec![value as u32, (value >> 32) as u32];
        while limbs.len() > 1 && *limbs.last().unwrap() == 0 {
            limbs.pop();
        }
        Big(limbs)
    }

    fn is_zero(&self) -> bool {
        self.0.iter().all(|limb| *limb == 0)
    }

    fn mul_small(&mut self, factor: u32) {
        let mut carry: u64 = 0;
        for limb in &mut self.0 {
            let product = *limb as u64 * factor as u64 + carry;
            *limb = product as u32;
            carry = product >> 32;
        }
        while carry != 0 {
            self.0.push(carry as u32);
            carry >>= 32;
        }
    }

    fn shl(&mut self, bits: u32) {
        let limbs = (bits / 32) as usize;
        let rest = bits % 32;
        if rest != 0 {
            let mut carry = 0u32;
            for limb in &mut self.0 {
                let next = *limb >> (32 - rest);
                *limb = (*limb << rest) | carry;
                carry = next;
            }
            if carry != 0 {
                self.0.push(carry);
            }
        }
        if limbs > 0 {
            let mut shifted = vec![0u32; limbs];
            shifted.extend_from_slice(&self.0);
            self.0 = shifted;
        }
    }

    /// The decimal digits, most significant first, with no leading zero.
    fn digits(&self) -> Vec<u8> {
        let mut digits = Vec::new();
        let mut value = self.clone();
        while !value.is_zero() {
            let mut remainder: u64 = 0;
            for limb in value.0.iter_mut().rev() {
                let current = (remainder << 32) | *limb as u64;
                *limb = (current / 10) as u32;
                remainder = current % 10;
            }
            while value.0.len() > 1 && *value.0.last().unwrap() == 0 {
                value.0.pop();
            }
            digits.push(remainder as u8);
        }
        digits.reverse();
        digits
    }
}

/// A decimal value written as `0.<digits> * 10^point`, which is exact.
#[derive(Clone)]
struct Decimal {
    digits: Vec<u8>,
    point: i32,
}

impl Decimal {
    /// `m * 2^e` exactly, as a decimal.
    fn from_binary(m: u64, e: i32) -> Decimal {
        let mut value = Big::from_u64(m);
        if e >= 0 {
            value.shl(e as u32);
            let digits = value.digits();
            Decimal {
                point: digits.len() as i32,
                digits,
            }
        } else {
            for _ in 0..(-e) {
                value.mul_small(5);
            }
            let digits = value.digits();
            Decimal {
                point: digits.len() as i32 + e,
                digits,
            }
        }
    }

    fn digit(&self, position: usize) -> u8 {
        self.digits.get(position).copied().unwrap_or(0)
    }

    /// Whether this value is below `other`, both exact, or equal to it when `inclusive`.
    fn below(&self, other: &Decimal, inclusive: bool) -> bool {
        match compare(self, other) {
            std::cmp::Ordering::Less => true,
            std::cmp::Ordering::Equal => inclusive,
            std::cmp::Ordering::Greater => false,
        }
    }

    /// Whether this value is above `other`, both exact, or equal to it when `inclusive`.
    fn above(&self, other: &Decimal, inclusive: bool) -> bool {
        match compare(self, other) {
            std::cmp::Ordering::Greater => true,
            std::cmp::Ordering::Equal => inclusive,
            std::cmp::Ordering::Less => false,
        }
    }
}

/// Compare two exact decimals, padding the shorter with zeros.
fn compare(left: &Decimal, right: &Decimal) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let length = left.digits.len().max(right.digits.len());
    if left.point != right.point {
        return left.point.cmp(&right.point);
    }
    for position in 0..length {
        match left.digit(position).cmp(&right.digit(position)) {
            Ordering::Equal => {}
            other => return other,
        }
    }
    Ordering::Equal
}

/// The shortest decimal inside `[low, high]`: the fewest significant digits that read back as the
/// value, and among those the one closest to it. Both candidates at a length are tried, because a
/// value close to one end of the interval can read back through a decimal on the other side of it.
fn shortest(value: &Decimal, low: &Decimal, high: &Decimal, inclusive: bool) -> (Vec<u8>, i32) {
    for count in 1..=17usize {
        let (floor, point) = truncate(value, count);
        let below = Decimal {
            digits: floor.clone(),
            point,
        };
        let (ceiling, ceiling_point) = increment(floor.clone(), point);
        let above = Decimal {
            digits: ceiling.clone(),
            point: ceiling_point,
        };
        let below_inside = below.above(low, inclusive) && below.below(high, inclusive);
        let above_inside = above.above(low, inclusive) && above.below(high, inclusive);
        match (below_inside, above_inside) {
            // Both read back, so the one nearer the value is the answer, and the digit that was
            // cut says which side the value leans to.
            (true, true) => {
                if value.digit(count) >= 5 {
                    return (ceiling, ceiling_point);
                }
                return (floor, point);
            }
            (true, false) => return (floor, point),
            (false, true) => return (ceiling, ceiling_point),
            (false, false) => {}
        }
    }
    truncate(value, 17)
}

/// The first `count` digits of `value`, with nothing rounded.
fn truncate(value: &Decimal, count: usize) -> (Vec<u8>, i32) {
    let digits: Vec<u8> = (0..count).map(|position| value.digit(position)).collect();
    (digits, value.point)
}

/// One more than a digit string, carrying as far as it goes.
fn increment(mut digits: Vec<u8>, mut point: i32) -> (Vec<u8>, i32) {
    let mut position = digits.len();
    loop {
        if position == 0 {
            digits.insert(0, 1);
            digits.pop();
            point += 1;
            break;
        }
        position -= 1;
        if digits[position] == 9 {
            digits[position] = 0;
        } else {
            digits[position] += 1;
            break;
        }
    }
    (digits, point)
}

/// The text `print` writes for a `Float64`.
pub fn format(value: f64) -> String {
    if !value.is_finite() {
        // A `Float64` is a finite double (part 07 §7.1), so a run never reaches this: the
        // interpreter stops the computation that would have produced one.
        return String::new();
    }
    if value == 0.0 {
        return "0".to_string();
    }
    let negative = value < 0.0;
    let bits = value.abs().to_bits();
    let exponent = ((bits >> 52) & 0x7ff) as i32;
    let mantissa = bits & ((1u64 << 52) - 1);
    let (m, e) = if exponent == 0 {
        (mantissa, -1074)
    } else {
        (mantissa | (1u64 << 52), exponent - 1075)
    };
    let exact = Decimal::from_binary(m, e);
    // The values that read back as this one lie between the midpoints to its neighbours. A value
    // exactly on a midpoint reads back as the one whose mantissa is even, so the interval is
    // closed for an even mantissa and open for an odd one, and at the bottom of a binade the
    // neighbour below is half a step closer.
    let inclusive = m % 2 == 0;
    let (low, high) = if mantissa == 0 && exponent > 1 {
        (
            Decimal::from_binary(4 * m - 1, e - 2),
            Decimal::from_binary(2 * m + 1, e - 1),
        )
    } else {
        (
            Decimal::from_binary(2 * m - 1, e - 1),
            Decimal::from_binary(2 * m + 1, e - 1),
        )
    };
    let (digits, point) = shortest(&exact, &low, &high, inclusive);
    let mut text = String::new();
    if negative {
        text.push('-');
    }
    let digits: String = digits.iter().map(|digit| (b'0' + digit) as char).collect();
    if point <= 0 {
        text.push_str("0.");
        for _ in 0..(-point) {
            text.push('0');
        }
        text.push_str(&digits);
    } else if point as usize >= digits.len() {
        text.push_str(&digits);
        for _ in 0..(point as usize - digits.len()) {
            text.push('0');
        }
    } else {
        text.push_str(&digits[..point as usize]);
        text.push('.');
        text.push_str(&digits[point as usize..]);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::format;

    #[test]
    fn the_measured_answers_are_the_ones_this_writes() {
        assert_eq!(format(0.1 + 0.2), "0.30000000000000004");
        assert_eq!(format(1.0 / 3.0), "0.3333333333333333");
        assert_eq!(format(1e20), "100000000000000000000");
        assert_eq!(format(1e-7), "0.0000001");
        assert_eq!(format(123456789012345678.0), "123456789012345680");
        assert_eq!(format(100.0), "100");
        assert_eq!(format(1e16), "10000000000000000");
        assert_eq!(format(-0.0), "0");
        assert_eq!(format(0.0), "0");
        assert_eq!(format(-2.5), "-2.5");
    }
}
