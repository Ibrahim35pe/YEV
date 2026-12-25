//! Runtime values.
//!
//! The checker decides every expression's type before the program runs, so a
//! value here carries no type tag that the program can observe. The variants are
//! the shapes a value can have: a scalar, the absent value of an optional, and the
//! two halves of a `Result`.

use std::fmt;

/// A value the interpreter can hold.
#[derive(Clone, Debug)]
pub enum Value {
    /// `Unit`: the value of a bare `return;`, and of a function that falls off
    /// its end.
    Unit,
    /// `true` or `false`.
    Bool(bool),
    /// A whole number. Held in 128 bits, which is the widest integer this
    /// compiler has; a narrower type's range is enforced by the checker and, at
    /// run time, by the interpreter.
    Int(i128),
    /// A number with a fractional part.
    Float(f64),
    /// A UTF-8 string.
    Str(String),
    /// `none`: the absent value of an optional type.
    None,
    /// `some(value)`: a present optional.
    Some(Box<Value>),
    /// `ok(value)`: a `Result` that succeeded.
    Ok(Box<Value>),
    /// `err(value)`: a `Result` that failed.
    Err(Box<Value>),
    /// A case of an enum, with the values it carries.
    Enum {
        /// The case's name.
        case: String,
        /// The values its fields hold, in order.
        fields: Vec<Value>,
    },
    /// A struct or a record, with the values its fields hold.
    Struct {
        /// The type's name.
        name: String,
        /// The fields, in declaration order.
        fields: Vec<(String, Value)>,
    },
    /// A list of values of one type.
    List(Vec<Value>),
    /// A tuple: values of fixed types, in a fixed order (part 07 §7.2).
    Tuple(Vec<Value>),
    /// An `Array<T, N>`: a fixed number of values of one type (part 07 §7.2).
    Array(Vec<Value>),
    /// The numbers from `from` up to `to`, produced one at a time.
    Range {
        /// The first number.
        from: i128,
        /// The bound it stops before.
        to: i128,
    },
}

impl Value {
    /// The type's name, as it appears in the interpreter's own error messages.
    pub fn type_name(&self) -> &'static str {
        match self {
            Value::Unit => "Unit",
            Value::Bool(_) => "Bool",
            Value::Int(_) => "a whole number",
            Value::Float(_) => "a number with a fractional part",
            Value::Str(_) => "String",
            Value::None | Value::Some(_) => "an optional",
            Value::Ok(_) | Value::Err(_) => "a Result",
            Value::Enum { .. } => "an enum case",
            Value::Struct { .. } => "a struct",
            Value::List(_) => "a List",
            Value::Tuple(_) => "a tuple",
            Value::Array(_) => "an array",
            Value::Range { .. } => "a Range",
        }
    }

    /// How `print` writes this value.
    ///
    /// Floats print without a trailing `.0`, so `2.0` prints as `2`. The checker
    /// refuses `print` of an optional or a `Result`, so the shapes below are
    /// written only when the interpreter is asked for one directly.
    pub fn to_display_string(&self) -> String {
        match self {
            Value::Unit => "unit".to_string(),
            Value::Bool(value) => value.to_string(),
            Value::Int(value) => value.to_string(),
            Value::Float(value) => {
                if value.is_finite() && value.fract() == 0.0 && value.abs() < 1e16 {
                    format!("{}", *value as i64)
                } else {
                    value.to_string()
                }
            }
            Value::Str(value) => value.clone(),
            Value::None => "none".to_string(),
            Value::Some(value) => format!("some({})", value.to_display_string()),
            Value::Ok(value) => format!("ok({})", value.to_display_string()),
            Value::Err(value) => format!("err({})", value.to_display_string()),
            Value::Enum { case, fields } => {
                let rendered: Vec<String> = fields.iter().map(Value::to_display_string).collect();
                format!("{case}({})", rendered.join(", "))
            }
            Value::Struct { name, fields } => {
                let rendered: Vec<String> = fields
                    .iter()
                    .map(|(field, value)| format!("{field}: {}", value.to_display_string()))
                    .collect();
                format!("{name} {{ {} }}", rendered.join(", "))
            }
            Value::List(items) => {
                let rendered: Vec<String> = items.iter().map(Value::to_display_string).collect();
                format!("[{}]", rendered.join(", "))
            }
            Value::Tuple(items) => {
                let rendered: Vec<String> = items.iter().map(Value::to_display_string).collect();
                format!("({})", rendered.join(", "))
            }
            Value::Array(items) => {
                let rendered: Vec<String> = items.iter().map(Value::to_display_string).collect();
                format!("[{}]", rendered.join(", "))
            }
            Value::Range { from, to } => format!("{from}..{to}"),
        }
    }

    /// Whether this value is a number.
    pub fn is_number(&self) -> bool {
        matches!(self, Value::Int(_) | Value::Float(_))
    }

    /// This value as a float, for a comparison that mixes the two numeric shapes.
    pub fn as_float(&self) -> Option<f64> {
        match self {
            Value::Int(value) => Some(*value as f64),
            Value::Float(value) => Some(*value),
            _ => None,
        }
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_display_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn type_names() {
        assert_eq!(Value::Unit.type_name(), "Unit");
        assert_eq!(Value::Bool(true).type_name(), "Bool");
        assert_eq!(Value::Int(1).type_name(), "a whole number");
        assert_eq!(
            Value::Float(1.0).type_name(),
            "a number with a fractional part"
        );
        assert_eq!(Value::Str(String::new()).type_name(), "String");
        assert_eq!(Value::None.type_name(), "an optional");
    }

    #[test]
    fn display_strings() {
        assert_eq!(Value::Bool(false).to_display_string(), "false");
        assert_eq!(Value::Int(-7).to_display_string(), "-7");
        assert_eq!(Value::Str("hi".to_string()).to_display_string(), "hi");
        assert_eq!(
            Value::Some(Box::new(Value::Int(1))).to_display_string(),
            "some(1)"
        );
    }

    #[test]
    fn whole_floats_print_without_a_decimal_part() {
        assert_eq!(Value::Float(3.0).to_display_string(), "3");
        assert_eq!(Value::Float(-2.0).to_display_string(), "-2");
    }

    #[test]
    fn fractional_floats_keep_their_fraction() {
        assert_eq!(Value::Float(3.5).to_display_string(), "3.5");
        assert_eq!(Value::Float(0.25).to_display_string(), "0.25");
    }

    #[test]
    fn numbers_report_themselves_as_numbers() {
        assert!(Value::Int(1).is_number());
        assert!(Value::Float(1.5).is_number());
        assert!(!Value::Str("1".to_string()).is_number());
        assert_eq!(Value::Int(2).as_float(), Some(2.0));
        assert_eq!(Value::Bool(true).as_float(), None);
    }

    #[test]
    fn a_128_bit_integer_prints_in_full() {
        assert_eq!(
            Value::Int(i128::MAX).to_display_string(),
            "170141183460469231731687303715884105727"
        );
    }
}
