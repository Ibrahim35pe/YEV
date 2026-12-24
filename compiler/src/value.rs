//! Runtime values.
//!
//! Phase 0 is dynamically typed: every value carries its own type and the
//! interpreter checks types as it runs. A static type system is a later phase
//! and its design is still open (see `SPEC.md`).

use std::fmt;

/// A value the interpreter can hold.
#[derive(Clone, Debug)]
pub enum Value {
    /// The value of a bare `return;`, and of a function that falls off its end.
    Null,
    /// `true` or `false`.
    Bool(bool),
    /// A 64-bit signed integer.
    Int(i64),
    /// A 64-bit float.
    Float(f64),
    /// A UTF-8 string.
    Str(String),
}

impl Value {
    /// The type's name, as it appears in error messages.
    pub fn type_name(&self) -> &'static str {
        match self {
            Value::Null => "null",
            Value::Bool(_) => "bool",
            Value::Int(_) => "int",
            Value::Float(_) => "float",
            Value::Str(_) => "string",
        }
    }

    /// How `print` writes this value.
    ///
    /// Floats print without a trailing `.0`, so `2.0` prints as `2`.
    pub fn to_display_string(&self) -> String {
        match self {
            Value::Null => "null".to_string(),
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
        }
    }

    /// Whether this value is a number (`int` or `float`).
    pub fn is_number(&self) -> bool {
        matches!(self, Value::Int(_) | Value::Float(_))
    }

    /// This value as a float, for mixed `int`/`float` arithmetic.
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
        assert_eq!(Value::Null.type_name(), "null");
        assert_eq!(Value::Bool(true).type_name(), "bool");
        assert_eq!(Value::Int(1).type_name(), "int");
        assert_eq!(Value::Float(1.0).type_name(), "float");
        assert_eq!(Value::Str(String::new()).type_name(), "string");
    }

    #[test]
    fn display_strings() {
        assert_eq!(Value::Null.to_display_string(), "null");
        assert_eq!(Value::Bool(false).to_display_string(), "false");
        assert_eq!(Value::Int(-7).to_display_string(), "-7");
        assert_eq!(Value::Str("hi".to_string()).to_display_string(), "hi");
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
}
