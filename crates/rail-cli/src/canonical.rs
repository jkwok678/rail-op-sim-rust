//! The canonical JSON form of a value, and its digest. `tools/recorder/README.md` defines both.

use std::borrow::Cow;
use std::fmt::Display;
use std::io::Write as _;
use std::ops::Range;

use serde::ser::{self, Impossible, Serialize};

/// why: past this a whole number is not always one JavaScript can hold, so it would print another.
const MAX_SAFE_INTEGER: u64 = (1 << 53) - 1;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct CanonicalError(String);

impl ser::Error for CanonicalError {
    fn custom<T: Display>(message: T) -> Self {
        Self(message.to_string())
    }
}

type Result<T = ()> = std::result::Result<T, CanonicalError>;

fn refuse<T>(message: impl Display) -> Result<T> {
    Err(ser::Error::custom(message))
}

/// 64-bit FNV-1a.
pub fn fnv1a64(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3)
    })
}

/// One `"key":value` of an object being written.
struct Entry {
    key: Cow<'static, str>,
    at: Range<usize>,
}

/// Writes values in the canonical form. Its buffers are kept from one value to the next.
#[derive(Default)]
pub struct Canonical {
    out: Vec<u8>,
    /// The entries of every object still open, innermost last.
    entries: Vec<Entry>,
    /// An object's entries on their way into order.
    sorted: Vec<u8>,
}

impl Canonical {
    /// The canonical form of `value`, good until the next call.
    pub fn write<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<&[u8]> {
        self.out.clear();
        self.entries.clear();
        value.serialize(&mut *self)?;
        Ok(&self.out)
    }

    /// The digest of `value`, as a trace writes it.
    pub fn digest<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<String> {
        Ok(format!("{:016x}", fnv1a64(self.write(value)?)))
    }

    fn raw(&mut self, text: &str) {
        self.out.extend_from_slice(text.as_bytes());
    }

    fn string(&mut self, text: &str) {
        self.out.push(b'"');
        let mut written = 0;
        let bytes = text.as_bytes();
        for (at, &byte) in bytes.iter().enumerate() {
            let short = match byte {
                b'"' => b'"',
                b'\\' => b'\\',
                0x08 => b'b',
                b'\t' => b't',
                b'\n' => b'n',
                0x0c => b'f',
                b'\r' => b'r',
                0..0x20 => 0,
                _ => continue,
            };
            self.out
                .extend_from_slice(bytes.get(written..at).unwrap_or_default());
            written = at + 1;
            if short == 0 {
                // why: writing to a `Vec` cannot fail.
                let _ = write!(self.out, "\\u{byte:04x}");
            } else {
                self.out.extend_from_slice(&[b'\\', short]);
            }
        }
        self.out
            .extend_from_slice(bytes.get(written..).unwrap_or_default());
        self.out.push(b'"');
    }

    fn whole(&mut self, negative: bool, size: u64) -> Result {
        if size > MAX_SAFE_INTEGER {
            return refuse(format_args!("{size} is too large for JavaScript"));
        }
        // why: writing to a `Vec` cannot fail.
        let _ = write!(self.out, "{}{size}", if negative { "-" } else { "" });
        Ok(())
    }

    fn list(&mut self) -> List<'_> {
        self.out.push(b'[');
        List {
            to: self,
            first: true,
            close: "]",
        }
    }

    fn object(&mut self, close: &'static str) -> Object<'_> {
        self.out.push(b'{');
        Object {
            start: self.out.len(),
            first_entry: self.entries.len(),
            key: None,
            close,
            to: self,
        }
    }
}

pub struct List<'a> {
    to: &'a mut Canonical,
    first: bool,
    close: &'static str,
}

impl List<'_> {
    fn item<T: Serialize + ?Sized>(&mut self, value: &T) -> Result {
        if !std::mem::take(&mut self.first) {
            self.to.out.push(b',');
        }
        value.serialize(&mut *self.to)
    }

    fn finish(self) -> Result {
        self.to.raw(self.close);
        Ok(())
    }
}

pub struct Object<'a> {
    to: &'a mut Canonical,
    /// Where the first entry begins in `out`.
    start: usize,
    first_entry: usize,
    /// A map's key, until its value comes.
    key: Option<String>,
    close: &'static str,
}

impl Object<'_> {
    fn entry<T: Serialize + ?Sized>(&mut self, key: Cow<'static, str>, value: &T) -> Result {
        let start = self.to.out.len();
        self.to.string(&key);
        self.to.out.push(b':');
        value.serialize(&mut *self.to)?;
        let at = start..self.to.out.len();
        self.to.entries.push(Entry { key, at });
        // why: a comma after every entry, so they can be moved about; the last one is taken off.
        self.to.out.push(b',');
        Ok(())
    }

    fn finish(self) -> Result {
        let Canonical {
            out,
            entries,
            sorted,
        } = self.to;
        let mine = entries.get_mut(self.first_entry..).unwrap_or_default();
        // why: JavaScript compares UTF-16 code units, which differs from UTF-8 above U+FFFF.
        let by_key = |a: &Entry, b: &Entry| a.key.encode_utf16().cmp(b.key.encode_utf16());
        if !mine.is_sorted_by(|a, b| by_key(a, b).is_le()) {
            mine.sort_by(by_key);
            sorted.clear();
            for Entry { at, .. } in &*mine {
                sorted.extend_from_slice(out.get(at.clone()).unwrap_or_default());
                sorted.push(b',');
            }
            out.truncate(self.start);
            out.extend_from_slice(sorted);
        }
        if !mine.is_empty() {
            out.pop();
        }
        entries.truncate(self.first_entry);
        self.to.raw(self.close);
        Ok(())
    }
}

impl<'a> ser::Serializer for &'a mut Canonical {
    type Ok = ();
    type Error = CanonicalError;
    type SerializeSeq = List<'a>;
    type SerializeTuple = List<'a>;
    type SerializeTupleStruct = List<'a>;
    type SerializeTupleVariant = List<'a>;
    type SerializeMap = Object<'a>;
    type SerializeStruct = Object<'a>;
    type SerializeStructVariant = Object<'a>;

    fn serialize_bool(self, v: bool) -> Result {
        self.raw(if v { "true" } else { "false" });
        Ok(())
    }

    fn serialize_i8(self, v: i8) -> Result {
        self.serialize_i64(v.into())
    }

    fn serialize_i16(self, v: i16) -> Result {
        self.serialize_i64(v.into())
    }

    fn serialize_i32(self, v: i32) -> Result {
        self.serialize_i64(v.into())
    }

    fn serialize_i64(self, v: i64) -> Result {
        self.whole(v < 0, v.unsigned_abs())
    }

    fn serialize_u8(self, v: u8) -> Result {
        self.serialize_u64(v.into())
    }

    fn serialize_u16(self, v: u16) -> Result {
        self.serialize_u64(v.into())
    }

    fn serialize_u32(self, v: u32) -> Result {
        self.serialize_u64(v.into())
    }

    fn serialize_u64(self, v: u64) -> Result {
        self.whole(false, v)
    }

    fn serialize_f32(self, v: f32) -> Result {
        self.serialize_f64(v.into())
    }

    fn serialize_f64(self, v: f64) -> Result {
        if !v.is_finite() {
            return refuse(format_args!("{v} cannot be written"));
        }
        if v == 0.0 && v.is_sign_negative() {
            self.raw("-0");
        } else {
            self.raw(ryu_js::Buffer::new().format_finite(v));
        }
        Ok(())
    }

    fn serialize_char(self, v: char) -> Result {
        self.string(v.encode_utf8(&mut [0; 4]));
        Ok(())
    }

    fn serialize_str(self, v: &str) -> Result {
        self.string(v);
        Ok(())
    }

    fn serialize_bytes(self, _: &[u8]) -> Result {
        refuse("bytes have no canonical form")
    }

    fn serialize_none(self) -> Result {
        self.serialize_unit()
    }

    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Result {
        value.serialize(self)
    }

    fn serialize_unit(self) -> Result {
        self.raw("null");
        Ok(())
    }

    fn serialize_unit_struct(self, _: &'static str) -> Result {
        self.serialize_unit()
    }

    fn serialize_unit_variant(self, _: &'static str, _: u32, variant: &'static str) -> Result {
        self.serialize_str(variant)
    }

    fn serialize_newtype_struct<T: Serialize + ?Sized>(self, _: &'static str, value: &T) -> Result {
        value.serialize(self)
    }

    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        _: &'static str,
        _: u32,
        variant: &'static str,
        value: &T,
    ) -> Result {
        let mut object = self.object("}");
        object.entry(variant.into(), value)?;
        object.finish()
    }

    fn serialize_seq(self, _: Option<usize>) -> Result<List<'a>> {
        Ok(self.list())
    }

    fn serialize_tuple(self, _: usize) -> Result<List<'a>> {
        Ok(self.list())
    }

    fn serialize_tuple_struct(self, _: &'static str, _: usize) -> Result<List<'a>> {
        Ok(self.list())
    }

    fn serialize_tuple_variant(
        self,
        _: &'static str,
        _: u32,
        variant: &'static str,
        _: usize,
    ) -> Result<List<'a>> {
        self.out.push(b'{');
        self.string(variant);
        self.out.push(b':');
        let mut list = self.list();
        list.close = "]}";
        Ok(list)
    }

    fn serialize_map(self, _: Option<usize>) -> Result<Object<'a>> {
        Ok(self.object("}"))
    }

    fn serialize_struct(self, _: &'static str, _: usize) -> Result<Object<'a>> {
        Ok(self.object("}"))
    }

    fn serialize_struct_variant(
        self,
        _: &'static str,
        _: u32,
        variant: &'static str,
        _: usize,
    ) -> Result<Object<'a>> {
        self.out.push(b'{');
        self.string(variant);
        self.out.push(b':');
        Ok(self.object("}}"))
    }
}

macro_rules! list_items {
    ($($trait:ident::$method:ident),*) => {$(
        impl ser::$trait for List<'_> {
            type Ok = ();
            type Error = CanonicalError;

            fn $method<T: Serialize + ?Sized>(&mut self, value: &T) -> Result {
                self.item(value)
            }

            fn end(self) -> Result {
                self.finish()
            }
        }
    )*};
}

list_items!(
    SerializeSeq::serialize_element,
    SerializeTuple::serialize_element,
    SerializeTupleStruct::serialize_field,
    SerializeTupleVariant::serialize_field
);

macro_rules! object_fields {
    ($($trait:ident),*) => {$(
        impl ser::$trait for Object<'_> {
            type Ok = ();
            type Error = CanonicalError;

            fn serialize_field<T: Serialize + ?Sized>(
                &mut self,
                key: &'static str,
                value: &T,
            ) -> Result {
                self.entry(key.into(), value)
            }

            fn end(self) -> Result {
                self.finish()
            }
        }
    )*};
}

object_fields!(SerializeStruct, SerializeStructVariant);

impl ser::SerializeMap for Object<'_> {
    type Ok = ();
    type Error = CanonicalError;

    fn serialize_key<T: Serialize + ?Sized>(&mut self, key: &T) -> Result {
        self.key = Some(key.serialize(Key)?);
        Ok(())
    }

    fn serialize_value<T: Serialize + ?Sized>(&mut self, value: &T) -> Result {
        match self.key.take() {
            Some(key) => self.entry(key.into(), value),
            None => refuse("a map gave a value without a key"),
        }
    }

    fn end(self) -> Result {
        self.finish()
    }
}

/// Turns a map's key into a string, as JavaScript does.
struct Key;

macro_rules! refused_keys {
    ($($method:ident($($argument:ty),*);)*) => {$(
        fn $method(self, $(_: $argument),*) -> Result<String> {
            refuse("a key must be a string or a whole number")
        }
    )*};
}

macro_rules! whole_keys {
    ($($method:ident($number:ty);)*) => {$(
        fn $method(self, v: $number) -> Result<String> {
            Ok(v.to_string())
        }
    )*};
}

impl ser::Serializer for Key {
    type Ok = String;
    type Error = CanonicalError;
    type SerializeSeq = Impossible<String, CanonicalError>;
    type SerializeTuple = Impossible<String, CanonicalError>;
    type SerializeTupleStruct = Impossible<String, CanonicalError>;
    type SerializeTupleVariant = Impossible<String, CanonicalError>;
    type SerializeMap = Impossible<String, CanonicalError>;
    type SerializeStruct = Impossible<String, CanonicalError>;
    type SerializeStructVariant = Impossible<String, CanonicalError>;

    whole_keys! {
        serialize_i8(i8);
        serialize_i16(i16);
        serialize_i32(i32);
        serialize_i64(i64);
        serialize_u8(u8);
        serialize_u16(u16);
        serialize_u32(u32);
        serialize_u64(u64);
        serialize_char(char);
    }

    refused_keys! {
        serialize_bool(bool);
        serialize_f32(f32);
        serialize_f64(f64);
        serialize_bytes(&[u8]);
        serialize_none();
        serialize_unit();
        serialize_unit_struct(&'static str);
    }

    fn serialize_str(self, v: &str) -> Result<String> {
        Ok(v.to_owned())
    }

    fn serialize_unit_variant(
        self,
        _: &'static str,
        _: u32,
        variant: &'static str,
    ) -> Result<String> {
        Ok(variant.to_owned())
    }

    fn serialize_newtype_struct<T: Serialize + ?Sized>(
        self,
        _: &'static str,
        value: &T,
    ) -> Result<String> {
        value.serialize(self)
    }

    fn serialize_some<T: Serialize + ?Sized>(self, _: &T) -> Result<String> {
        self.serialize_none()
    }

    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: &T,
    ) -> Result<String> {
        self.serialize_none()
    }

    fn serialize_seq(self, _: Option<usize>) -> Result<Self::SerializeSeq> {
        refuse("a list cannot be a key")
    }

    fn serialize_tuple(self, _: usize) -> Result<Self::SerializeTuple> {
        refuse("a list cannot be a key")
    }

    fn serialize_tuple_struct(
        self,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeTupleStruct> {
        refuse("a list cannot be a key")
    }

    fn serialize_tuple_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeTupleVariant> {
        refuse("a list cannot be a key")
    }

    fn serialize_map(self, _: Option<usize>) -> Result<Self::SerializeMap> {
        refuse("an object cannot be a key")
    }

    fn serialize_struct(self, _: &'static str, _: usize) -> Result<Self::SerializeStruct> {
        refuse("an object cannot be a key")
    }

    fn serialize_struct_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeStructVariant> {
        refuse("an object cannot be a key")
    }
}

#[cfg(test)]
mod tests;
