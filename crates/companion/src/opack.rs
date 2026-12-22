//! OPACK, the binary serialization format of every Companion Link message.

use std::collections::HashSet;

use crate::error::{Error, Result};

/// The deepest nesting accepted while decoding.
const MAX_DEPTH: usize = 32;
/// The most string and data bytes accepted while decoding, with repeats counted in full.
const MAX_DECODED_BYTES: usize = 4 * 1024 * 1024;

/// Encoding of `true`.
const TAG_TRUE: u8 = 0x01;
/// Encoding of `false`.
const TAG_FALSE: u8 = 0x02;
/// Marks the end of a collection that does not state its length.
const TAG_END: u8 = 0x03;
/// Encoding of null.
const TAG_NULL: u8 = 0x04;
/// Precedes a 16-byte UUID.
const TAG_UUID: u8 = 0x05;
/// Precedes an 8-byte timestamp.
const TAG_TIME: u8 = 0x06;
/// Encoding of -1.
const TAG_MINUS_ONE: u8 = 0x07;
/// Encoding of 0. The integers up to [`MAX_INLINE_INTEGER`] follow it.
const TAG_ZERO: u8 = 0x08;
/// The largest integer encoded in the tag itself.
const MAX_INLINE_INTEGER: u64 = 0x27;
/// Precedes a 1-byte integer. The tags for 2, 4, and 8 bytes follow it.
const TAG_INTEGER: u8 = 0x30;
/// Precedes a 4-byte float.
const TAG_FLOAT32: u8 = 0x35;
/// Precedes an 8-byte float.
const TAG_FLOAT64: u8 = 0x36;
/// Encoding of the empty string. The tags for short strings follow it.
const TAG_STRING: u8 = 0x40;
/// Encoding of empty data. The tags for short data follow it.
const TAG_DATA: u8 = 0x70;
/// The longest string or data whose length is encoded in the tag itself.
const MAX_INLINE_LENGTH: usize = 0x20;
/// Refers to the first repeatable value. The tags for the next ones follow it.
const TAG_REFERENCE: u8 = 0xA0;
/// Encoding of an empty array. The tags for short arrays follow it.
const TAG_ARRAY: u8 = 0xD0;
/// Encoding of an empty dictionary. The tags for short dictionaries follow it.
const TAG_DICTIONARY: u8 = 0xE0;
/// The item count, in the low bits of a tag, that means "until [`TAG_END`]".
const COUNT_UNBOUNDED: u8 = 0x0F;

/// Any value OPACK can represent.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// The absence of a value.
    Null,
    /// A truth value.
    Bool(bool),
    /// A non-negative integer.
    Integer(u64),
    /// The only negative integer in the format.
    MinusOne,
    /// A floating-point number.
    Float(f64),
    /// A point in time, in a unit the format does not define.
    Time(u64),
    /// A UUID, in big-endian order.
    Uuid([u8; 16]),
    /// Text.
    String(String),
    /// Raw bytes.
    Data(Vec<u8>),
    /// An ordered list.
    Array(Vec<Value>),
    /// A list of key and value pairs.
    Dictionary(Dictionary),
}

impl Value {
    /// Returns the integer, if this is one.
    pub fn as_integer(&self) -> Option<u64> {
        match self {
            Self::Integer(integer) => Some(*integer),
            _ => None,
        }
    }

    /// Returns the text, if this is a string.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(string) => Some(string),
            _ => None,
        }
    }

    /// Returns the bytes, if this is data.
    pub fn as_data(&self) -> Option<&[u8]> {
        match self {
            Self::Data(data) => Some(data),
            _ => None,
        }
    }

    /// Returns the dictionary, if this is one.
    pub fn as_dictionary(&self) -> Option<&Dictionary> {
        match self {
            Self::Dictionary(dictionary) => Some(dictionary),
            _ => None,
        }
    }

    /// Returns the encoded value.
    pub fn encode(&self) -> Vec<u8> {
        let mut output = Vec::new();
        self.encode_into(&mut output);
        output
    }

    /// Appends the encoded value to `output`.
    fn encode_into(&self, output: &mut Vec<u8>) {
        match self {
            Self::Null => output.push(TAG_NULL),
            Self::Bool(true) => output.push(TAG_TRUE),
            Self::Bool(false) => output.push(TAG_FALSE),
            Self::MinusOne => output.push(TAG_MINUS_ONE),
            Self::Integer(integer) => encode_integer(*integer, output),
            Self::Float(float) => {
                output.push(TAG_FLOAT64);
                output.extend(float.to_le_bytes());
            }
            Self::Time(time) => {
                output.push(TAG_TIME);
                output.extend(time.to_le_bytes());
            }
            Self::Uuid(uuid) => {
                output.push(TAG_UUID);
                output.extend(uuid);
            }
            Self::String(string) => {
                encode_length(TAG_STRING, string.len(), &[1, 2, 3, 4], output);
                output.extend(string.as_bytes());
            }
            Self::Data(data) => {
                encode_length(TAG_DATA, data.len(), &[1, 2, 4, 8], output);
                output.extend(data);
            }
            Self::Array(items) => {
                let is_bounded = encode_count(TAG_ARRAY, items.len(), output);
                for item in items {
                    item.encode_into(output);
                }
                if !is_bounded {
                    output.push(TAG_END);
                }
            }
            Self::Dictionary(Dictionary(entries)) => {
                let is_bounded = encode_count(TAG_DICTIONARY, entries.len(), output);
                for (key, value) in entries {
                    key.encode_into(output);
                    value.encode_into(output);
                }
                if !is_bounded {
                    output.push(TAG_END);
                }
            }
        }
    }

    /// Decodes a single value, ignoring any bytes after it.
    pub fn decode(input: &[u8]) -> Result<Self> {
        Decoder {
            input,
            repeatable: Vec::new(),
            encodings: HashSet::new(),
            budget: MAX_DECODED_BYTES,
        }
        .value(0)
    }
}

/// Appends an integer in its shortest encoding.
fn encode_integer(integer: u64, output: &mut Vec<u8>) {
    if integer <= MAX_INLINE_INTEGER {
        output.push(TAG_ZERO + integer as u8);
        return;
    }
    let bytes = integer.to_le_bytes();
    let size_exponent = match integer {
        0..=0xFF => 0,
        0x100..=0xFFFF => 1,
        0x1_0000..=0xFFFF_FFFF => 2,
        _ => 3,
    };
    output.push(TAG_INTEGER + size_exponent);
    output.extend(&bytes[..1 << size_exponent]);
}

/// Appends the tag of a string or data, whose longer forms state their length in one of `widths`
/// bytes.
fn encode_length(tag: u8, length: usize, widths: &[usize], output: &mut Vec<u8>) {
    if length <= MAX_INLINE_LENGTH {
        output.push(tag + length as u8);
        return;
    }
    let bytes = (length as u64).to_le_bytes();
    let significant = bytes.len() - bytes.iter().rev().take_while(|byte| **byte == 0).count();
    let index = widths
        .iter()
        .position(|width| *width >= significant)
        .unwrap_or(widths.len() - 1);
    output.push(tag + MAX_INLINE_LENGTH as u8 + 1 + index as u8);
    output.extend(&bytes[..widths[index]]);
}

/// Appends the tag of a collection, and returns whether it states the number of items.
fn encode_count(tag: u8, count: usize, output: &mut Vec<u8>) -> bool {
    let is_bounded = count < usize::from(COUNT_UNBOUNDED);
    output.push(
        tag + if is_bounded {
            count as u8
        } else {
            COUNT_UNBOUNDED
        },
    );
    is_bounded
}

impl From<bool> for Value {
    fn from(value: bool) -> Self {
        Self::Bool(value)
    }
}

impl From<u64> for Value {
    fn from(value: u64) -> Self {
        Self::Integer(value)
    }
}

impl From<f64> for Value {
    fn from(value: f64) -> Self {
        Self::Float(value)
    }
}

impl From<&str> for Value {
    fn from(value: &str) -> Self {
        Self::String(value.to_owned())
    }
}

impl From<Vec<u8>> for Value {
    fn from(value: Vec<u8>) -> Self {
        Self::Data(value)
    }
}

impl From<Dictionary> for Value {
    fn from(value: Dictionary) -> Self {
        Self::Dictionary(value)
    }
}

/// Key and value pairs, in the order they were added.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Dictionary(Vec<(Value, Value)>);

impl Dictionary {
    /// Returns the value stored under a text key.
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.iter()
            .find(|(candidate, _)| candidate.as_str() == Some(key))
            .map(|(_, value)| value)
    }

    /// Adds a value under a text key.
    pub fn insert(&mut self, key: &str, value: impl Into<Value>) {
        self.0.push((key.into(), value.into()));
    }

    /// Returns the pairs in order.
    pub fn iter(&self) -> impl Iterator<Item = &(Value, Value)> {
        self.0.iter()
    }
}

impl<const N: usize> From<[(&str, Value); N]> for Dictionary {
    fn from(entries: [(&str, Value); N]) -> Self {
        Self(entries.map(|(key, value)| (key.into(), value)).into())
    }
}

/// Decodes one message. Values longer than a byte are encoded once and referred to by index
/// afterwards, so the decoder remembers them.
struct Decoder<'a> {
    /// The bytes not decoded yet.
    input: &'a [u8],
    /// The values that can be referred to, in order of appearance.
    repeatable: Vec<Value>,
    /// The encodings of the values that can be referred to.
    encodings: HashSet<&'a [u8]>,
    /// The string and data bytes that may still be produced.
    budget: usize,
}

impl<'a> Decoder<'a> {
    /// Decodes the next value.
    fn value(&mut self, depth: usize) -> Result<Value> {
        if depth > MAX_DEPTH {
            return Err(Error::Protocol("a message is nested too deeply"));
        }
        let start = self.input;
        let tag = self.byte()?;
        match tag {
            TAG_TRUE => return Ok(Value::Bool(true)),
            TAG_FALSE => return Ok(Value::Bool(false)),
            TAG_NULL => return Ok(Value::Null),
            TAG_MINUS_ONE => return Ok(Value::MinusOne),
            TAG_ZERO..=0x2F => return Ok(Value::Integer(u64::from(tag - TAG_ZERO))),
            TAG_REFERENCE..=0xC4 => return self.reference(tag),
            TAG_ARRAY..=0xDF => return self.array(tag - TAG_ARRAY, depth),
            TAG_DICTIONARY..=0xEF => return self.dictionary(tag - TAG_DICTIONARY, depth),
            _ => {}
        }
        let value = match tag {
            TAG_UUID => Value::Uuid(self.fixed()?),
            TAG_TIME => Value::Time(u64::from_le_bytes(self.fixed()?)),
            TAG_INTEGER..=0x33 => Value::Integer(self.integer(1 << (tag - TAG_INTEGER))?),
            TAG_FLOAT32 => Value::Float(f32::from_le_bytes(self.fixed()?).into()),
            TAG_FLOAT64 => Value::Float(f64::from_le_bytes(self.fixed()?)),
            TAG_STRING..=0x60 => self.string(usize::from(tag - TAG_STRING))?,
            0x61..=0x64 => {
                let length = self.length(usize::from(tag - 0x60))?;
                self.string(length)?
            }
            TAG_DATA..=0x90 => self.data(usize::from(tag - TAG_DATA))?,
            0x91..=0x94 => {
                let length = self.length(1 << (tag - 0x91))?;
                self.data(length)?
            }
            _ => return Err(Error::Protocol("a message contains an unknown type")),
        };
        let encoding = &start[..start.len() - self.input.len()];
        if encoding.len() > 1 && self.encodings.insert(encoding) {
            self.repeatable.push(value.clone());
        }
        Ok(value)
    }

    /// Decodes a string of `length` bytes.
    fn string(&mut self, length: usize) -> Result<Value> {
        self.spend(length)?;
        let bytes = self.take(length)?.to_vec();
        String::from_utf8(bytes)
            .map(Value::String)
            .map_err(|_| Error::Protocol("a string is not valid UTF-8"))
    }

    /// Decodes `length` raw bytes.
    fn data(&mut self, length: usize) -> Result<Value> {
        self.spend(length)?;
        Ok(Value::Data(self.take(length)?.to_vec()))
    }

    /// Looks up an earlier value.
    fn reference(&mut self, tag: u8) -> Result<Value> {
        let index = match tag {
            TAG_REFERENCE..=0xC0 => usize::from(tag - TAG_REFERENCE),
            _ => self.length(usize::from(tag - 0xC0))?,
        };
        let value = self
            .repeatable
            .get(index)
            .cloned()
            .ok_or(Error::Protocol("a message refers to a missing value"))?;
        self.spend(match &value {
            Value::String(string) => string.len(),
            Value::Data(data) => data.len(),
            _ => 0,
        })?;
        Ok(value)
    }

    /// Decodes the items of an array.
    fn array(&mut self, count: u8, depth: usize) -> Result<Value> {
        let mut items = Vec::new();
        while self.has_more(count, items.len())? {
            items.push(self.value(depth + 1)?);
        }
        Ok(Value::Array(items))
    }

    /// Decodes the entries of a dictionary.
    fn dictionary(&mut self, count: u8, depth: usize) -> Result<Value> {
        let mut entries = Vec::new();
        while self.has_more(count, entries.len())? {
            let key = self.value(depth + 1)?;
            entries.push((key, self.value(depth + 1)?));
        }
        Ok(Value::Dictionary(Dictionary(entries)))
    }

    /// Returns whether a collection continues after `decoded` items, consuming its end marker.
    fn has_more(&mut self, count: u8, decoded: usize) -> Result<bool> {
        if count != COUNT_UNBOUNDED {
            return Ok(decoded < usize::from(count));
        }
        let is_end = self.input.first() == Some(&TAG_END);
        if is_end {
            self.byte()?;
        }
        Ok(!is_end)
    }

    /// Takes bytes from the budget.
    fn spend(&mut self, length: usize) -> Result<()> {
        self.budget = self
            .budget
            .checked_sub(length)
            .ok_or(Error::Protocol("a message is too large"))?;
        Ok(())
    }

    /// Reads a length of `width` bytes.
    fn length(&mut self, width: usize) -> Result<usize> {
        usize::try_from(self.integer(width)?).map_err(|_| Error::Protocol("a length is too large"))
    }

    /// Reads a little-endian integer of `width` bytes, at most 8.
    fn integer(&mut self, width: usize) -> Result<u64> {
        let mut bytes = [0; 8];
        bytes[..width].copy_from_slice(self.take(width)?);
        Ok(u64::from_le_bytes(bytes))
    }

    /// Reads one byte.
    fn byte(&mut self) -> Result<u8> {
        self.fixed::<1>().map(|[byte]| byte)
    }

    /// Reads a number of bytes known in advance.
    fn fixed<const N: usize>(&mut self) -> Result<[u8; N]> {
        let mut bytes = [0; N];
        bytes.copy_from_slice(self.take(N)?);
        Ok(bytes)
    }

    /// Reads `length` bytes.
    fn take(&mut self, length: usize) -> Result<&'a [u8]> {
        let (taken, rest) = self
            .input
            .split_at_checked(length)
            .ok_or(Error::Protocol("a message ends early"))?;
        self.input = rest;
        Ok(taken)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Asserts that a value and its encoding convert into each other.
    fn assert_encoding(value: impl Into<Value>, encoding: &[u8]) {
        let value = value.into();
        assert_eq!(value.encode(), encoding);
        assert_eq!(Value::decode(encoding).unwrap(), value);
    }

    #[test]
    fn scalars() {
        assert_encoding(true, b"\x01");
        assert_encoding(false, b"\x02");
        assert_encoding(Value::Null, b"\x04");
        assert_encoding(Value::MinusOne, b"\x07");
        assert_encoding(0, b"\x08");
        assert_encoding(0x27, b"\x2f");
        assert_encoding(0x28, b"\x30\x28");
        assert_encoding(0x1FF, b"\x31\xff\x01");
        assert_encoding(0x1FF_FFFF, b"\x32\xff\xff\xff\x01");
        assert_encoding(
            0x1FF_FFFF_FFFF_FFFF,
            b"\x33\xff\xff\xff\xff\xff\xff\xff\x01",
        );
        assert_encoding(1.0, b"\x36\x00\x00\x00\x00\x00\x00\xf0\x3f");
        assert_encoding(
            Value::Uuid([0x12; 16]),
            &[&[0x05][..], &[0x12; 16]].concat(),
        );
    }

    #[test]
    fn strings_and_data() {
        assert_encoding("abc", b"\x43abc");
        assert_encoding(
            "a".repeat(33).as_str(),
            &[b"\x61\x21", "a".repeat(33).as_bytes()].concat(),
        );
        assert_encoding(
            "a".repeat(256).as_str(),
            &[b"\x62\x00\x01", "a".repeat(256).as_bytes()].concat(),
        );
        assert_encoding(vec![0xAC], b"\x71\xac");
        assert_encoding(vec![0x61; 33], &[&b"\x91\x21"[..], &[0x61; 33]].concat());
        assert_encoding(
            vec![0x61; 65536],
            &[&b"\x93\x00\x00\x01\x00"[..], &[0x61; 65536]].concat(),
        );
    }

    #[test]
    fn collections() {
        assert_encoding(Value::Array(vec![]), b"\xd0");
        assert_encoding(
            Value::Array(vec![1.into(), "test".into(), false.into()]),
            b"\xd3\x09\x44test\x02",
        );
        assert_encoding(
            Dictionary::from([("a", Dictionary::from([("b", 2.into())]).into())]),
            b"\xe1\x41a\xe1\x41b\x0a",
        );
    }

    #[test]
    fn long_collections_end_with_a_marker() {
        let numbers: Vec<Value> = (0..15).map(Value::Integer).collect();
        let encoded = Value::Array(numbers.clone()).encode();
        assert_eq!(encoded.first(), Some(&0xDF));
        assert_eq!(encoded.last(), Some(&TAG_END));
        assert_eq!(Value::decode(&encoded).unwrap(), Value::Array(numbers));
    }

    #[test]
    fn references_repeat_earlier_values() {
        let decoded = Value::decode(b"\xe3\x41a\x02\x41b\x44test\x41c\xa2").unwrap();
        let expected = Dictionary::from([
            ("a", false.into()),
            ("b", "test".into()),
            ("c", "test".into()),
        ]);
        assert_eq!(decoded, Value::Dictionary(expected));
    }

    #[test]
    fn values_that_repeat_in_full_are_remembered_once() {
        let decoded = Value::decode(b"\xd4\x41a\x41a\x41b\xa1").unwrap();
        let expected = ["a", "a", "b", "b"].map(Value::from).to_vec();
        assert_eq!(decoded, Value::Array(expected));
    }

    #[test]
    fn malformed_input_is_rejected() {
        let nested = [TAG_ARRAY + 1; MAX_DEPTH + 2];
        let inputs: [&[u8]; 8] = [
            b"",
            b"\x00",
            b"\x43ab",
            b"\x41\xff",
            b"\xa0",
            b"\xdf\x01",
            b"\x94\xff\xff\xff\xff\xff\xff\xff\xff",
            &nested,
        ];
        for input in inputs {
            assert!(Value::decode(input).is_err(), "{input:x?}");
        }
    }

    #[test]
    fn references_cannot_exhaust_memory() {
        let mut input = vec![TAG_ARRAY + COUNT_UNBOUNDED];
        input.extend(Value::String("a".repeat(100_000)).encode());
        input.extend([TAG_REFERENCE; 50]);
        input.push(TAG_END);
        assert!(matches!(Value::decode(&input), Err(Error::Protocol(_))));
    }
}
