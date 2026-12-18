//! Ordering of indexed documents by portable frontmatter values.

use std::cmp::Ordering;

use crate::index::Document;
use crate::metadata::Value;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Direction {
    Ascending,
    Descending,
}

#[derive(Clone, Copy, Debug)]
pub struct MetadataSort<'a> {
    /// Exact, case-sensitive top-level key. Dots are literal.
    pub key: &'a str,
    pub direction: Direction,
}

impl MetadataSort<'_> {
    /// Sort present values in the selected direction. Missing or null values
    /// always sort last. Equal values are ordered by ascending bytewise path.
    ///
    /// Ascending type order is boolean, number, string, sequence, mapping;
    /// nested null sorts after other types. Sequences compare lexicographically.
    /// Mappings compare by their bytewise-sorted key/value pairs.
    pub fn sort(self, documents: &mut [&Document]) {
        documents.sort_by(|left, right| {
            let value_order = match (self.value(left), self.value(right)) {
                (Some(left), Some(right)) => {
                    let order = compare_values(left, right);
                    match self.direction {
                        Direction::Ascending => order,
                        Direction::Descending => order.reverse(),
                    }
                }
                (Some(_), None) => Ordering::Less,
                (None, Some(_)) => Ordering::Greater,
                (None, None) => Ordering::Equal,
            };
            value_order.then_with(|| left.path.cmp(&right.path))
        });
    }

    fn value(self, document: &Document) -> Option<&Value> {
        document
            .metadata
            .as_ref()?
            .get(self.key)
            .filter(|value| !matches!(value, Value::Null))
    }
}

fn compare_values(left: &Value, right: &Value) -> Ordering {
    match (left, right) {
        (Value::Bool(left), Value::Bool(right)) => left.cmp(right),
        (Value::Integer(left), Value::Integer(right)) => left.cmp(right),
        (Value::Float(left), Value::Float(right)) => left
            .partial_cmp(right)
            .unwrap_or_else(|| left.total_cmp(right)),
        (Value::Integer(left), Value::Float(right)) => compare_integer_float(*left, *right),
        (Value::Float(left), Value::Integer(right)) => {
            compare_integer_float(*right, *left).reverse()
        }
        (Value::String(left), Value::String(right)) => left.cmp(right),
        (Value::Sequence(left), Value::Sequence(right)) => left
            .iter()
            .zip(right)
            .map(|(left, right)| compare_values(left, right))
            .find(|&order| order != Ordering::Equal)
            .unwrap_or_else(|| left.len().cmp(&right.len())),
        (Value::Mapping(left), Value::Mapping(right)) => left
            .iter()
            .zip(right)
            .map(|((left_key, left_value), (right_key, right_value))| {
                left_key
                    .cmp(right_key)
                    .then_with(|| compare_values(left_value, right_value))
            })
            .find(|&order| order != Ordering::Equal)
            .unwrap_or_else(|| left.len().cmp(&right.len())),
        _ => type_rank(left).cmp(&type_rank(right)),
    }
}

fn type_rank(value: &Value) -> u8 {
    match value {
        Value::Bool(_) => 0,
        Value::Integer(_) | Value::Float(_) => 1,
        Value::String(_) => 2,
        Value::Sequence(_) => 3,
        Value::Mapping(_) => 4,
        Value::Null => 5,
    }
}

fn compare_integer_float(integer: i64, float: f64) -> Ordering {
    // Parsed metadata never contains NaN. Keep the comparator total even for
    // values constructed directly by library callers.
    if float.is_nan() {
        return 0.0_f64.total_cmp(&float);
    }
    // Truncate the float instead of rounding the integer to f64. Saturation
    // at the i128 limits still compares correctly against an i64.
    i128::from(integer).cmp(&(float as i128)).then_with(|| {
        0.0_f64
            .partial_cmp(&float.fract())
            .unwrap_or(Ordering::Equal)
    })
}
