//! Runtime values.
//!
//! The checker decides every expression's type before the program runs, so a
//! value here carries no type tag that the program can observe. The variants are
//! the shapes a value can have: a scalar, the absent value of an optional, and the
//! two halves of a `Result`.

use std::collections::HashMap;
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
    /// A `Map<K, V>`: keys of one type, each holding a value of another.
    Map(MapValue),
    /// A `Set<T>`: the distinct values of one type.
    Set(SetValue),
    /// A function named by the program, used as a value of a function type.
    Function(String),
    /// A task on the queue, by the number `spawn` gave it (part 13 §13.4).
    Task(u64),
    /// A channel, by the number `channel` gave it: a handle two tasks share, so copying the
    /// number is what sharing one means (part 13 §13.5.7).
    Channel(u64),
    /// A `Stream<T>`: the number of the channel it reads from, which the program cannot send to
    /// or close through it (part 13 §13.5.9).
    Stream(u64),
    /// A group of tasks, by the number `group` gave it (part 13 §13.4.7). The members
    /// are the interpreter's, and the value holds the number and nothing else.
    Group(u64),
    /// An anonymous function, with a copy of every name it could read when it was
    /// written (part 08 §8.5): a capture is a copy, because there is no borrow.
    Closure {
        /// The parameters, in order.
        params: Vec<String>,
        /// The body.
        body: std::rc::Rc<crate::ast::Lambda>,
        /// The values it captured, by name.
        captured: HashMap<String, Value>,
    },
    /// A handle borrowed for a call: the same file as the `File` it came from, without
    /// the ownership (part 11 §11.5).
    Ref(u64),
    /// A handle the program opened, by the runtime's own number for it (part 11
    /// §11.5). The value holds the number and nothing else: the file itself is the
    /// runtime's, and the scope that opened it releases it.
    File(u64),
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
            Value::Map(_) => "a map",
            Value::Set(_) => "a set",
            Value::Function(_) | Value::Closure { .. } => "a function",
            Value::Range { .. } => "a Range",
            Value::File(_) => "File",
            Value::Task(_) => "a task",
            Value::Channel(_) => "a channel",
            Value::Stream(_) => "a stream",
            Value::Group(_) => "a `TaskGroup`",
            Value::Ref(_) => "a borrowed `File`",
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
            Value::Map(map) => {
                let rendered: Vec<String> = map
                    .entries()
                    .iter()
                    .map(|(key, value)| {
                        format!("{}: {}", key.to_display_string(), value.to_display_string())
                    })
                    .collect();
                format!("[{}]", rendered.join(", "))
            }
            // A function is not printable, and the checker refuses it before this point;
            // a closure has no name, so it says what it is.
            Value::Function(name) => name.clone(),
            Value::Closure { .. } => "<function>".to_string(),
            Value::Set(set) => {
                let rendered: Vec<String> =
                    set.entries().iter().map(Value::to_display_string).collect();
                format!("{{{}}}", rendered.join(", "))
            }
            Value::Range { from, to } => format!("{from}..{to}"),
            // A resource is not printable (part 11 §11.5), so this shape is written
            // only when the interpreter is asked for one directly.
            Value::File(handle) => format!("File({handle})"),
            Value::Task(id) => format!("Task({id})"),
            Value::Channel(id) => format!("Channel({id})"),
            Value::Stream(id) => format!("Stream({id})"),
            Value::Group(id) => format!("TaskGroup({id})"),
            Value::Ref(handle) => format!("&File({handle})"),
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

/// A `Map<K, V>`: its entries in the order they were written, with an index from a
/// key's hash to the entries that hash there. Two keys that are equal hash equally
/// (part 07 YEV-TYPE-15), so the index always finds the entry, and equality of two
/// maps is by content, not by order.
#[derive(Clone, Debug, Default)]
pub struct MapValue {
    entries: Vec<(Value, Value)>,
    index: HashMap<u64, Vec<usize>>,
}

impl MapValue {
    /// Build a map from its entries, in order, with a later key replacing an earlier
    /// one that equals it.
    pub fn from_entries(entries: Vec<(Value, Value)>) -> Self {
        let mut map = MapValue::default();
        for (key, value) in entries {
            map.insert(key, value);
        }
        map
    }

    /// Put one entry in, replacing the value of an equal key.
    pub fn insert(&mut self, key: Value, value: Value) {
        let hash = hash_value(&key);
        let bucket = self.index.entry(hash).or_default().clone();
        for position in bucket {
            if values_equal(&self.entries[position].0, &key) {
                self.entries[position].1 = value;
                return;
            }
        }
        self.index.entry(hash).or_default().push(self.entries.len());
        self.entries.push((key, value));
    }

    /// The value a key holds, when the map has that key.
    pub fn get(&self, key: &Value) -> Option<&Value> {
        let hash = hash_value(key);
        let bucket = self.index.get(&hash)?;
        bucket
            .iter()
            .find(|position| values_equal(&self.entries[**position].0, key))
            .map(|position| &self.entries[*position].1)
    }

    /// Whether the map has this key.
    pub fn contains(&self, key: &Value) -> bool {
        self.get(key).is_some()
    }

    /// The entries, in the order they were written.
    pub fn entries(&self) -> &[(Value, Value)] {
        &self.entries
    }

    /// How many entries the map holds.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the map holds no entries.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// A `Set<T>`: its values in the order they were written, with the same hash index a
/// map uses.
#[derive(Clone, Debug, Default)]
pub struct SetValue {
    entries: Vec<Value>,
    index: HashMap<u64, Vec<usize>>,
}

impl SetValue {
    /// Build a set from its values, in order, keeping one of each distinct value.
    pub fn from_values(values: Vec<Value>) -> Self {
        let mut set = SetValue::default();
        for value in values {
            set.insert(value);
        }
        set
    }

    /// Add one value, keeping the set distinct.
    pub fn insert(&mut self, value: Value) {
        let hash = hash_value(&value);
        if let Some(bucket) = self.index.get(&hash) {
            if bucket
                .iter()
                .any(|position| values_equal(&self.entries[*position], &value))
            {
                return;
            }
        }
        self.index.entry(hash).or_default().push(self.entries.len());
        self.entries.push(value);
    }

    /// Whether the set holds this value.
    pub fn contains(&self, value: &Value) -> bool {
        let hash = hash_value(value);
        self.index.get(&hash).is_some_and(|bucket| {
            bucket
                .iter()
                .any(|position| values_equal(&self.entries[*position], value))
        })
    }

    /// The values, in the order they were written.
    pub fn entries(&self) -> &[Value] {
        &self.entries
    }

    /// How many distinct values the set holds.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the set holds no values.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// A value's hash: equal values hash equally, so a container can find one by equality
/// through the hash. The rule is part 07 YEV-TYPE-15, and a type that cannot keep it
/// is refused as a key before the program runs.
pub fn hash_value(value: &Value) -> u64 {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    let mut hash = OFFSET;
    fn mix(hash: &mut u64, bytes: &[u8]) {
        for byte in bytes {
            *hash ^= u64::from(*byte);
            *hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    let _ = PRIME;
    match value {
        Value::Unit => mix(&mut hash, b"unit"),
        Value::Bool(value) => mix(&mut hash, &[u8::from(*value)]),
        Value::Int(value) => mix(&mut hash, &value.to_le_bytes()),
        // A float is not a key (part 07 §7.9), so this arm exists only so that a
        // container can never be built with one: it is refused before it runs.
        Value::Float(value) => mix(&mut hash, &value.to_bits().to_le_bytes()),
        Value::Str(value) => mix(&mut hash, value.as_bytes()),
        Value::None => mix(&mut hash, b"none"),
        Value::Some(inner) => {
            mix(&mut hash, b"some");
            mix(&mut hash, &hash_value(inner).to_le_bytes());
        }
        Value::Ok(inner) => {
            mix(&mut hash, b"ok");
            mix(&mut hash, &hash_value(inner).to_le_bytes());
        }
        Value::Err(inner) => {
            mix(&mut hash, b"err");
            mix(&mut hash, &hash_value(inner).to_le_bytes());
        }
        Value::Enum { case, fields } => {
            mix(&mut hash, case.as_bytes());
            for field in fields {
                mix(&mut hash, &hash_value(field).to_le_bytes());
            }
        }
        Value::Struct { name, fields } => {
            mix(&mut hash, name.as_bytes());
            for (field, value) in fields {
                mix(&mut hash, field.as_bytes());
                mix(&mut hash, &hash_value(value).to_le_bytes());
            }
        }
        Value::Tuple(items) | Value::Array(items) | Value::List(items) => {
            mix(&mut hash, &items.len().to_le_bytes());
            for item in items {
                mix(&mut hash, &hash_value(item).to_le_bytes());
            }
        }
        Value::Range { from, to } => {
            mix(&mut hash, &from.to_le_bytes());
            mix(&mut hash, &to.to_le_bytes());
        }
        // A function has no equality, and is not a key (part 07 §7.9).
        Value::Function(name) => mix(&mut hash, name.as_bytes()),
        // A function is not a key (part 07 §7.9), so this arm exists only so a
        // container can never be built with one.
        Value::Closure { .. } => mix(&mut hash, b"closure"),
        // Neither is a key, for the same reason a float is not.
        Value::Map(_) | Value::Set(_) => mix(&mut hash, b"container"),
        // A resource has no equality (part 11 §11.5), so it is not a key either.
        Value::File(handle) => mix(&mut hash, &handle.to_le_bytes()),
        Value::Task(id) => mix(&mut hash, &id.to_le_bytes()),
        // A channel is not a key (part 13 §13.5.7), so this arm exists only so that a
        // container can never be built with one: it is refused before it runs.
        Value::Channel(id) => mix(&mut hash, &id.to_le_bytes()),
        Value::Stream(id) => mix(&mut hash, &id.to_le_bytes()),
        Value::Group(id) => mix(&mut hash, &id.to_le_bytes()),
        Value::Ref(handle) => mix(&mut hash, &handle.to_le_bytes()),
    }
    hash
}

/// Whether two values are equal, by the structural rule of part 07 YEV-TYPE-13.
pub fn values_equal(lhs: &Value, rhs: &Value) -> bool {
    match (lhs, rhs) {
        // A resource has no equality (part 11 §11.5): the checker refuses the
        // comparison, so this arm answers only when it is asked directly.
        (Value::File(left), Value::File(right)) => left == right,
        (Value::Ref(left), Value::Ref(right)) => left == right,
        // A task has no equality either (part 13 §13.4): this arm answers only when it is
        // asked directly.
        (Value::Task(left), Value::Task(right)) => left == right,
        // A group has no equality either (part 13 §13.4.7): this arm answers only when it
        // is asked directly.
        (Value::Group(left), Value::Group(right)) => left == right,
        (Value::Unit, Value::Unit) => true,
        (Value::None, Value::None) => true,
        (Value::Some(left), Value::Some(right)) => values_equal(left, right),
        (Value::Map(left), Value::Map(right)) => {
            left.len() == right.len()
                && left.entries().iter().all(|(key, value)| {
                    right
                        .get(key)
                        .is_some_and(|other| values_equal(value, other))
                })
        }
        (Value::Set(left), Value::Set(right)) => {
            left.len() == right.len() && left.entries().iter().all(|value| right.contains(value))
        }
        (Value::Array(left), Value::Array(right)) => {
            left.len() == right.len()
                && left
                    .iter()
                    .zip(right.iter())
                    .all(|(a, b)| values_equal(a, b))
        }
        (Value::Tuple(left), Value::Tuple(right)) => {
            left.len() == right.len()
                && left
                    .iter()
                    .zip(right.iter())
                    .all(|(a, b)| values_equal(a, b))
        }
        (Value::List(left), Value::List(right)) => {
            left.len() == right.len()
                && left
                    .iter()
                    .zip(right.iter())
                    .all(|(a, b)| values_equal(a, b))
        }
        (
            Value::Enum {
                case: left_case,
                fields: left_fields,
            },
            Value::Enum {
                case: right_case,
                fields: right_fields,
            },
        ) => {
            left_case == right_case
                && left_fields.len() == right_fields.len()
                && left_fields
                    .iter()
                    .zip(right_fields.iter())
                    .all(|(a, b)| values_equal(a, b))
        }
        (
            Value::Struct {
                name: left_name,
                fields: left_fields,
            },
            Value::Struct {
                name: right_name,
                fields: right_fields,
            },
        ) => {
            left_name == right_name
                && left_fields.len() == right_fields.len()
                && left_fields.iter().zip(right_fields.iter()).all(
                    |((left_field, a), (right_field, b))| {
                        left_field == right_field && values_equal(a, b)
                    },
                )
        }
        (Value::Ok(left), Value::Ok(right)) => values_equal(left, right),
        (Value::Err(left), Value::Err(right)) => values_equal(left, right),
        (Value::Bool(left), Value::Bool(right)) => left == right,
        (Value::Str(left), Value::Str(right)) => left == right,
        (Value::Int(left), Value::Int(right)) => left == right,
        (Value::Float(left), Value::Float(right)) => left == right,
        (left, right) if left.is_number() && right.is_number() => {
            left.as_float() == right.as_float()
        }
        _ => false,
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
