//! The static types of YEV (specification part 07 §7.1 and §7.3).
//!
//! A [`Type`] is what the checker proves about an expression before the program
//! runs. The interpreter is not typed: it holds values, and the checker is what
//! makes a program that mixes types a compile error rather than a run-time
//! surprise.

use std::fmt;

/// The width of an integer or float type, in bits.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Width {
    /// 8 bits.
    W8,
    /// 16 bits.
    W16,
    /// 32 bits.
    W32,
    /// 64 bits.
    W64,
    /// 128 bits.
    W128,
}

impl Width {
    /// The width in bits, as part 07 §7.1 writes it.
    pub fn bits(self) -> u32 {
        match self {
            Width::W8 => 8,
            Width::W16 => 16,
            Width::W32 => 32,
            Width::W64 => 64,
            Width::W128 => 128,
        }
    }
}

/// A type.
#[derive(Clone, PartialEq, Eq, Debug, Hash)]
pub enum Type {
    /// `Bool`.
    Bool,
    /// A signed integer of a fixed width.
    Int(Width),
    /// An unsigned integer of a fixed width.
    UInt(Width),
    /// A floating point number of a fixed width.
    Float(Width),
    /// `String`, a UTF-8 text.
    String,
    /// `Unit`: no useful value. It is what a function that returns nothing
    /// returns, and what a bare `return;` produces.
    Unit,
    /// `?T`, written `Option<T>` in an interface.
    Option(Box<Type>),
    /// `Result<T, E>`.
    Result(Box<Type>, Box<Type>),
    /// An `enum` the program declares, by name (part 07 §7.5).
    Enum(String),
    /// A `struct` or a `record` the program declares, by name (part 09 §9.1).
    Struct(String),
    /// `List<T>`: a sequence whose length can change (part 07 §7.2).
    List(Box<Type>),
    /// `Range`: the numbers between two bounds, produced one at a time.
    Range,
    /// A type parameter of a generic function, by the name the declaration gives it
    /// (part 07 §7.4 YEV-TYPE-16). A body is checked with this standing for any type
    /// at all, so nothing may be done with it that does not hold for every type.
    Param(String),
    /// `(A, B)`: a fixed number of values of fixed types (part 07 §7.2).
    Tuple(Vec<Type>),
    /// `Array<T, N>`: `N` values of one type, fixed when the program is compiled.
    Array(Box<Type>, usize),
    /// `Map<K, V>`: keys of one type, each holding a value of another.
    Map(Box<Type>, Box<Type>),
    /// `Set<T>`: the distinct values of one type.
    Set(Box<Type>),
    /// `(A, B) -> R`: a function from its inputs to its output (part 07 §7.2). The `bool`
    /// says the function may suspend: a call to it pushes a frame, so it is a different
    /// type from one that does not, and only a body that can keep a frame may call it
    /// (part 13 §13.5.1).
    Function(Vec<Type>, Box<Type>, bool),
    /// `File`: a handle the program opened, which the scope that opened it releases
    /// (part 11 §11.5). The first type that is not `Copyable`.
    File,
    /// `Task<T>`: a task `spawn` put on the queue, which `join` waits for and which
    /// answers the `T` its body returned (part 13 §13.4).
    Task(Box<Type>),
    /// `Channel<T>`: a queue of values with a capacity and a close, which tasks send to and
    /// receive from (part 13 §13.5.7).
    Channel(Box<Type>),
    /// `Stream<T>`: the receive-only view of a `Channel<T>`, which a task reads a value at a
    /// time from and cannot send to or close (part 13 §13.5.9).
    Stream(Box<Type>),
    /// `TaskGroup`: a set of tasks one part of the program owns together, which
    /// `cancel_group` stops and `group_live` counts (part 13 §13.4.7). A handle to the
    /// set, so it stays in the scope that owns it and has no equality.
    TaskGroup,
    /// `&File` or `&mut File`: a handle lent for one call, with the `bool` saying
    /// whether the borrow is exclusive (part 11 §11.5).
    Ref(Box<Type>, bool),
    /// The type of an expression whose check failed. It is not a type a program can
    /// write, and it never reaches the interpreter: a program with one is refused. What
    /// it buys is that the failure is reported once, where it happened, and an
    /// expression that uses the failed value answers `Error` in turn rather than
    /// reporting the same mistake again at every use.
    Error,
}

/// The range an integer type holds.
pub struct Bounds {
    /// The lowest value it holds.
    pub min: i128,
    /// The highest value it holds.
    pub max: u128,
}

impl Type {
    /// The type an integer literal takes when the program does not say: `Int64`,
    /// the platform's own integer width (part 07 YEV-TYPE-02).
    pub fn default_integer() -> Type {
        Type::Int(Width::W64)
    }

    /// The type a number with a fractional part takes when the program does not
    /// say: `Float64`, which part 07 §7.1 names as the default.
    pub fn default_float() -> Type {
        Type::Float(Width::W64)
    }

    /// Whether this is a number: an integer or a float.
    pub fn is_numeric(&self) -> bool {
        matches!(self, Type::Int(_) | Type::UInt(_) | Type::Float(_))
    }

    /// Whether this is an integer type.
    pub fn is_integer(&self) -> bool {
        matches!(self, Type::Int(_) | Type::UInt(_))
    }

    /// Whether this is a float type.
    pub fn is_float(&self) -> bool {
        matches!(self, Type::Float(_))
    }

    /// Whether this is an optional type.
    pub fn is_optional(&self) -> bool {
        matches!(self, Type::Option(_))
    }

    /// The type an optional holds, for `?T`; `None` for every other type.
    pub fn inner(&self) -> Option<&Type> {
        match self {
            Type::Option(inner) => Some(inner),
            _ => None,
        }
    }

    /// The range an integer type holds.
    pub fn integer_bounds(&self) -> Option<Bounds> {
        let bounds = match self {
            Type::Int(width) => match width {
                Width::W8 => Bounds {
                    min: i8::MIN as i128,
                    max: i8::MAX as u128,
                },
                Width::W16 => Bounds {
                    min: i16::MIN as i128,
                    max: i16::MAX as u128,
                },
                Width::W32 => Bounds {
                    min: i32::MIN as i128,
                    max: i32::MAX as u128,
                },
                Width::W64 => Bounds {
                    min: i64::MIN as i128,
                    max: i64::MAX as u128,
                },
                Width::W128 => Bounds {
                    min: i128::MIN,
                    max: i128::MAX as u128,
                },
            },
            Type::UInt(width) => Bounds {
                min: 0,
                max: match width {
                    Width::W8 => u8::MAX as u128,
                    Width::W16 => u16::MAX as u128,
                    Width::W32 => u32::MAX as u128,
                    Width::W64 => u64::MAX as u128,
                    Width::W128 => u128::MAX,
                },
            },
            _ => return None,
        };
        Some(bounds)
    }

    /// Whether a literal of this magnitude, with this sign, fits the type.
    ///
    /// The magnitude is held in 128 unsigned bits so that the lowest value of
    /// every signed type can be written, and so that an unsigned type's highest
    /// value is a number this function can be asked about.
    pub fn integer_fits(&self, magnitude: u128, negated: bool) -> bool {
        let Some(bounds) = self.integer_bounds() else {
            return false;
        };
        if self.is_unsigned() {
            // `-0` is `0`, and every other negation is below an unsigned type's
            // lowest value.
            return (!negated || magnitude == 0) && magnitude <= bounds.max;
        }
        let value = match signed_value(magnitude, negated) {
            Some(value) => value,
            None => return false,
        };
        value >= bounds.min && value <= bounds.max as i128
    }

    /// Whether this is an unsigned integer type.
    fn is_unsigned(&self) -> bool {
        matches!(self, Type::UInt(_))
    }

    /// The largest magnitude a float type holds, for a literal check.
    pub fn float_bound(&self) -> Option<f64> {
        match self {
            Type::Float(Width::W16) => Some(65_504.0),
            Type::Float(Width::W32) => Some(3.402_823_466_385_288_6e38),
            Type::Float(Width::W64) => Some(f64::MAX),
            _ => None,
        }
    }
}

/// The signed value of a literal magnitude, or `None` when it does not fit a
/// signed 128-bit integer.
pub fn signed_value(magnitude: u128, negated: bool) -> Option<i128> {
    if !negated {
        return i128::try_from(magnitude).ok();
    }
    // The lowest signed 128-bit value is one more than the largest magnitude a
    // signed integer holds, so it is the one negation that needs saying out loud.
    if magnitude == (i128::MAX as u128) + 1 {
        return Some(i128::MIN);
    }
    i128::try_from(magnitude).ok().map(|value| -value)
}

/// The type a name in part 07 §7.1 stands for, for the names the checker accepts
/// and for the numeric types a literal suffix or a conversion may name.
pub fn numeric_from_name(name: &str) -> Option<Type> {
    let width = |bits: u32| match bits {
        8 => Some(Width::W8),
        16 => Some(Width::W16),
        32 => Some(Width::W32),
        64 => Some(Width::W64),
        128 => Some(Width::W128),
        _ => None,
    };
    let type_ = match name {
        "Int8" | "Int16" | "Int32" | "Int64" | "Int128" => {
            let digits: u32 = name[3..].parse().ok()?;
            Type::Int(width(digits)?)
        }
        "UInt8" | "UInt16" | "UInt32" | "UInt64" | "UInt128" => {
            let digits: u32 = name[4..].parse().ok()?;
            Type::UInt(width(digits)?)
        }
        "Float16" | "Float32" | "Float64" => {
            let digits: u32 = name[5..].parse().ok()?;
            Type::Float(width(digits)?)
        }
        // Part 07 YEV-TYPE-02: `Int` and `UInt` are the platform's own width,
        // which this compiler fixes at 64 bits.
        "Int" => Type::Int(Width::W64),
        "UInt" => Type::UInt(Width::W64),
        _ => return None,
    };
    Some(type_)
}

impl Type {
    /// The name the compiler resolves a type by.
    ///
    /// A declaration of another module carries that module in front of its name in the merged
    /// program, and the maps that identify a type key on this name (`implemented`,
    /// `trait_methods`, `methods`, `method_owner`, `canonical_types`, and the dictionaries a
    /// call passes). A message says what the reader wrote instead, which is `Display`.
    pub fn internal(&self) -> String {
        self.render(true)
    }

    fn render(&self, qualified: bool) -> String {
        match self {
            Type::Bool => "Bool".to_string(),
            Type::Int(width) => format!("Int{}", width.bits()),
            Type::UInt(width) => format!("UInt{}", width.bits()),
            Type::Float(width) => format!("Float{}", width.bits()),
            Type::String => "String".to_string(),
            Type::Unit => "Unit".to_string(),
            Type::Error => "<error>".to_string(),
            Type::Option(inner) => format!("?{}", inner.render(qualified)),
            Type::Result(ok, err) => {
                format!(
                    "Result<{}, {}>",
                    ok.render(qualified),
                    err.render(qualified)
                )
            }
            // A type of another module is `module::Name` in the merged program, and a program
            // qualifies a name with a dot (part 05 §5.4): no program writes `::`, so a message
            // never does either.
            Type::Enum(name) | Type::Struct(name) => {
                if qualified {
                    name.clone()
                } else {
                    name.replace("::", ".")
                }
            }
            Type::List(item) => format!("List<{}>", item.render(qualified)),
            Type::Array(item, length) => format!("Array<{}, {}>", item.render(qualified), length),
            Type::Map(key, value) => {
                format!(
                    "Map<{}, {}>",
                    key.render(qualified),
                    value.render(qualified)
                )
            }
            Type::Set(item) => format!("Set<{}>", item.render(qualified)),
            Type::Function(inputs, output, suspends) => {
                let rendered: Vec<String> =
                    inputs.iter().map(|input| input.render(qualified)).collect();
                let written = format!("({}) -> {}", rendered.join(", "), output.render(qualified));
                // A function that may suspend is a different type from one that does not,
                // and the two have to read differently in a message that names them
                // (part 13 §13.5.1).
                if *suspends {
                    format!("{written} (may suspend)")
                } else {
                    written
                }
            }
            Type::Range => "Range".to_string(),
            Type::File => "File".to_string(),
            Type::Task(result) => format!("Task<{}>", result.render(qualified)),
            Type::Channel(item) => format!("Channel<{}>", item.render(qualified)),
            Type::Stream(item) => format!("Stream<{}>", item.render(qualified)),
            Type::TaskGroup => "TaskGroup".to_string(),
            Type::Ref(inner, mutable) => {
                format!(
                    "&{}{}",
                    if *mutable { "mut " } else { "" },
                    inner.render(qualified)
                )
            }
            Type::Param(name) => name.clone(),
            Type::Tuple(elements) => {
                let rendered: Vec<String> = elements
                    .iter()
                    .map(|element| element.render(qualified))
                    .collect();
                format!("({})", rendered.join(", "))
            }
        }
    }
}

impl fmt::Display for Type {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.render(false))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn types_print_the_way_the_specification_writes_them() {
        assert_eq!(Type::Int(Width::W32).to_string(), "Int32");
        assert_eq!(Type::UInt(Width::W128).to_string(), "UInt128");
        assert_eq!(Type::Float(Width::W16).to_string(), "Float16");
        assert_eq!(Type::Option(Box::new(Type::String)).to_string(), "?String");
        assert_eq!(
            Type::Result(Box::new(Type::Unit), Box::new(Type::String)).to_string(),
            "Result<Unit, String>"
        );
    }

    #[test]
    fn integer_bounds_are_the_types_own() {
        assert_eq!(Type::Int(Width::W8).integer_bounds().unwrap().min, -128);
        assert_eq!(Type::UInt(Width::W8).integer_bounds().unwrap().max, 255);
        assert_eq!(
            Type::UInt(Width::W128).integer_bounds().unwrap().max,
            u128::MAX
        );
    }

    #[test]
    fn a_literal_fits_its_type_at_both_ends() {
        let int8 = Type::Int(Width::W8);
        assert!(int8.integer_fits(128, true));
        assert!(!int8.integer_fits(129, true));
        assert!(int8.integer_fits(127, false));
        assert!(!int8.integer_fits(128, false));
        let uint8 = Type::UInt(Width::W8);
        assert!(uint8.integer_fits(0, true));
        assert!(!uint8.integer_fits(1, true));
        assert!(uint8.integer_fits(255, false));
        assert!(!uint8.integer_fits(256, false));
    }

    #[test]
    fn the_lowest_128_bit_integer_can_be_written() {
        let int128 = Type::Int(Width::W128);
        assert!(int128.integer_fits((i128::MAX as u128) + 1, true));
        assert_eq!(signed_value((i128::MAX as u128) + 1, true), Some(i128::MIN));
        assert_eq!(signed_value(1, true), Some(-1));
        assert_eq!(signed_value(u128::MAX, false), None);
    }
}
