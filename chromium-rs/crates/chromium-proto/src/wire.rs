// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The protocol buffer wire format, used by the generated messages.

use std::collections::BTreeMap;
use std::marker::PhantomData;

/// The deepest nesting that is accepted, as in C++.
const MAX_DEPTH: u32 = 100;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// The data is cut off or not valid.
    Malformed,
    /// A string is not UTF-8.
    InvalidUtf8,
    /// The data is valid, but a required field is missing.
    MissingRequired,
}

/// A generated message.
pub trait Message: Default + Clone + PartialEq + 'static {
    /// Reads one field. Returns false if the message does not have it.
    fn merge_field(&mut self, number: u32, wire: u8, r: &mut Reader<'_>) -> Result<bool, Error>;
    fn unknown_mut(&mut self) -> &mut Vec<u8>;
    /// Appends the fields in the order of their numbers, then the unknown ones.
    fn encode_to(&self, w: &mut Vec<u8>);
    /// Whether every required field is set, here and in nested messages.
    fn is_initialized(&self) -> bool {
        true
    }
    /// The message that getters return for a field that is not set.
    fn default_instance() -> &'static Self;

    /// `SerializeAsString()`.
    fn encode(&self) -> Vec<u8> {
        let mut w = Vec::new();
        self.encode_to(&mut w);
        w
    }
    /// `ParseFromString()`.
    fn decode(data: &[u8]) -> Result<Self, Error> {
        let message = Self::decode_partial(data)?;
        if message.is_initialized() {
            Ok(message)
        } else {
            Err(Error::MissingRequired)
        }
    }
    /// `ParsePartialFromString()`: accepts missing required fields.
    fn decode_partial(data: &[u8]) -> Result<Self, Error> {
        let mut message = Self::default();
        message.merge_partial(data)?;
        Ok(message)
    }
    /// `MergePartialFromCodedStream()`: adds to the fields that are set.
    fn merge_partial(&mut self, data: &[u8]) -> Result<(), Error> {
        merge_message(self, &mut Reader { data, depth: 0 }, None)
    }
}

/// Reads from a slice, which it shortens from the front.
pub struct Reader<'a> {
    data: &'a [u8],
    depth: u32,
}

impl<'a> Reader<'a> {
    fn bytes(&mut self, len: usize) -> Result<&'a [u8], Error> {
        let (head, tail) = self.data.split_at_checked(len).ok_or(Error::Malformed)?;
        self.data = tail;
        Ok(head)
    }
    fn array<const N: usize>(&mut self) -> Result<[u8; N], Error> {
        self.bytes(N)?.try_into().map_err(|_| Error::Malformed)
    }
    fn varint(&mut self) -> Result<u64, Error> {
        let mut value = 0;
        for shift in (0..70).step_by(7) {
            let [byte] = self.array()?;
            // The tenth byte has room for one bit; the others are dropped.
            value |= u64::from(byte & 0x7f) << shift;
            if byte < 0x80 {
                return Ok(value);
            }
        }
        Err(Error::Malformed)
    }
    fn tag(&mut self) -> Result<(u32, u8), Error> {
        let before = self.data.len();
        let tag = u32::try_from(self.varint()?).map_err(|_| Error::Malformed)?;
        if tag >> 3 == 0 || before - self.data.len() > 5 {
            return Err(Error::Malformed);
        }
        Ok((tag >> 3, (tag & 7) as u8))
    }
    fn delimited(&mut self) -> Result<&'a [u8], Error> {
        let len = self.varint()?;
        // C++ reads lengths as int32.
        let len = i32::try_from(len).map_err(|_| Error::Malformed)?;
        self.bytes(usize::try_from(len).map_err(|_| Error::Malformed)?)
    }
    fn nested(&self, data: &'a [u8]) -> Result<Reader<'a>, Error> {
        if self.depth >= MAX_DEPTH {
            return Err(Error::Malformed);
        }
        Ok(Reader {
            data,
            depth: self.depth + 1,
        })
    }
    fn skip(&mut self, number: u32, wire: u8) -> Result<(), Error> {
        match wire {
            0 => self.varint().map(drop),
            1 => self.bytes(8).map(drop),
            2 => self.delimited().map(drop),
            3 => {
                let mut inner = self.nested(self.data)?;
                loop {
                    let (inner_number, inner_wire) = inner.tag()?;
                    if inner_wire == 4 {
                        self.data = inner.data;
                        return if inner_number == number {
                            Ok(())
                        } else {
                            Err(Error::Malformed)
                        };
                    }
                    inner.skip(inner_number, inner_wire)?;
                }
            }
            5 => self.bytes(4).map(drop),
            _ => Err(Error::Malformed),
        }
    }
}

fn merge_message<M: Message>(
    message: &mut M,
    r: &mut Reader<'_>,
    group: Option<u32>,
) -> Result<(), Error> {
    while !r.data.is_empty() {
        let start = r.data;
        let (number, wire) = r.tag()?;
        if wire == 4 {
            return if group == Some(number) {
                Ok(())
            } else {
                Err(Error::Malformed)
            };
        }
        if !message.merge_field(number, wire, r)? {
            r.skip(number, wire)?;
            let used = start.len() - r.data.len();
            message
                .unknown_mut()
                .extend_from_slice(start.get(..used).unwrap_or_default());
        }
    }
    if group.is_none() {
        Ok(())
    } else {
        Err(Error::Malformed)
    }
}

fn put_varint(w: &mut Vec<u8>, mut value: u64) {
    while value >= 0x80 {
        w.push(value as u8 | 0x80);
        value >>= 7;
    }
    w.push(value as u8);
}

fn put_tag(w: &mut Vec<u8>, number: u32, wire: u8) {
    put_varint(w, u64::from(number << 3 | u32::from(wire)));
}

/// A field type of the wire format.
pub trait Kind {
    type T: Default;
    const WIRE: u8;
    fn put(value: &Self::T, number: u32, w: &mut Vec<u8>);
    fn get(value: &mut Self::T, number: u32, r: &mut Reader<'_>) -> Result<(), Error>;
    /// False for a number that a closed enum does not list.
    fn known(_: &Self::T) -> bool {
        true
    }
    /// Whether a field without presence is left out.
    fn is_zero(value: &Self::T) -> bool;
}

macro_rules! scalar {
    ($($name:ident $t:ty, $wire:literal, $w:ident $v:ident $put:expr, $r:ident $get:expr;)*) => {$(
        pub struct $name;
        impl Kind for $name {
            type T = $t;
            const WIRE: u8 = $wire;
            fn put($v: &$t, _: u32, $w: &mut Vec<u8>) {
                $put
            }
            fn get(value: &mut $t, _: u32, $r: &mut Reader<'_>) -> Result<(), Error> {
                *value = $get;
                Ok(())
            }
            fn is_zero(value: &$t) -> bool {
                // Compares bits, so that -0.0 is kept, as in C++.
                value.to_le_bytes() == <$t>::default().to_le_bytes()
            }
        }
    )*};
}

scalar! {
    Int32 i32, 0, w v put_varint(w, i64::from(*v) as u64), r r.varint()? as i32;
    Int64 i64, 0, w v put_varint(w, *v as u64), r r.varint()? as i64;
    Uint32 u32, 0, w v put_varint(w, u64::from(*v)), r r.varint()? as u32;
    Uint64 u64, 0, w v put_varint(w, *v), r r.varint()?;
    Sint32 i32, 0, w v put_varint(w, u64::from((v << 1 ^ v >> 31) as u32)),
        r { let n = r.varint()? as u32; (n >> 1) as i32 ^ -((n & 1) as i32) };
    Sint64 i64, 0, w v put_varint(w, (v << 1 ^ v >> 63) as u64),
        r { let n = r.varint()?; (n >> 1) as i64 ^ -((n & 1) as i64) };
    Fixed32 u32, 5, w v w.extend(v.to_le_bytes()), r u32::from_le_bytes(r.array()?);
    Fixed64 u64, 1, w v w.extend(v.to_le_bytes()), r u64::from_le_bytes(r.array()?);
    Sfixed32 i32, 5, w v w.extend(v.to_le_bytes()), r i32::from_le_bytes(r.array()?);
    Sfixed64 i64, 1, w v w.extend(v.to_le_bytes()), r i64::from_le_bytes(r.array()?);
    Float f32, 5, w v w.extend(v.to_le_bytes()), r f32::from_le_bytes(r.array()?);
    Double f64, 1, w v w.extend(v.to_le_bytes()), r f64::from_le_bytes(r.array()?);
}

pub struct Bool;
impl Kind for Bool {
    type T = bool;
    const WIRE: u8 = 0;
    fn put(value: &bool, _: u32, w: &mut Vec<u8>) {
        w.push(u8::from(*value));
    }
    fn get(value: &mut bool, _: u32, r: &mut Reader<'_>) -> Result<(), Error> {
        *value = r.varint()? != 0;
        Ok(())
    }
    fn is_zero(value: &bool) -> bool {
        !value
    }
}

pub struct Str;
impl Kind for Str {
    type T = String;
    const WIRE: u8 = 2;
    fn put(value: &String, _: u32, w: &mut Vec<u8>) {
        put_varint(w, value.len() as u64);
        w.extend_from_slice(value.as_bytes());
    }
    fn get(value: &mut String, _: u32, r: &mut Reader<'_>) -> Result<(), Error> {
        *value = str::from_utf8(r.delimited()?)
            .map_err(|_| Error::InvalidUtf8)?
            .to_owned();
        Ok(())
    }
    fn is_zero(value: &String) -> bool {
        value.is_empty()
    }
}

pub struct Bytes;
impl Kind for Bytes {
    type T = Vec<u8>;
    const WIRE: u8 = 2;
    fn put(value: &Vec<u8>, _: u32, w: &mut Vec<u8>) {
        put_varint(w, value.len() as u64);
        w.extend_from_slice(value);
    }
    fn get(value: &mut Vec<u8>, _: u32, r: &mut Reader<'_>) -> Result<(), Error> {
        *value = r.delimited()?.to_vec();
        Ok(())
    }
    fn is_zero(value: &Vec<u8>) -> bool {
        value.is_empty()
    }
}

/// A generated enum. It is a number, so that unlisted values can be kept.
pub trait EnumType: Default + Copy {
    /// A closed enum (proto2) treats unlisted numbers as unknown fields.
    const CLOSED: bool;
    fn number(self) -> i32;
    fn from_number(number: i32) -> Self;
    /// `Foo_IsValid()`.
    fn is_valid(self) -> bool;
}

pub struct Enum<E>(PhantomData<E>);
impl<E: EnumType> Kind for Enum<E> {
    type T = E;
    const WIRE: u8 = 0;
    fn put(value: &E, number: u32, w: &mut Vec<u8>) {
        Int32::put(&value.number(), number, w);
    }
    fn get(value: &mut E, _: u32, r: &mut Reader<'_>) -> Result<(), Error> {
        *value = E::from_number(r.varint()? as i32);
        Ok(())
    }
    fn known(value: &E) -> bool {
        !E::CLOSED || value.is_valid()
    }
    fn is_zero(value: &E) -> bool {
        value.number() == 0
    }
}

pub struct Msg<M>(PhantomData<M>);
impl<M: Message> Kind for Msg<M> {
    type T = M;
    const WIRE: u8 = 2;
    fn put(value: &M, _: u32, w: &mut Vec<u8>) {
        let data = value.encode();
        put_varint(w, data.len() as u64);
        w.extend_from_slice(&data);
    }
    fn get(value: &mut M, _: u32, r: &mut Reader<'_>) -> Result<(), Error> {
        let data = r.delimited()?;
        merge_message(value, &mut r.nested(data)?, None)
    }
    fn is_zero(_: &M) -> bool {
        false
    }
}

/// The old group encoding, between a start and an end tag.
pub struct Group<M>(PhantomData<M>);
impl<M: Message> Kind for Group<M> {
    type T = M;
    const WIRE: u8 = 3;
    fn put(value: &M, number: u32, w: &mut Vec<u8>) {
        value.encode_to(w);
        put_tag(w, number, 4);
    }
    fn get(value: &mut M, number: u32, r: &mut Reader<'_>) -> Result<(), Error> {
        let mut inner = r.nested(r.data)?;
        merge_message(value, &mut inner, Some(number))?;
        r.data = inner.data;
        Ok(())
    }
    fn is_zero(_: &M) -> bool {
        false
    }
}

/// A message that can contain itself.
pub struct Boxed<K>(PhantomData<K>);
impl<K: Kind> Kind for Boxed<K> {
    type T = Box<K::T>;
    const WIRE: u8 = K::WIRE;
    fn put(value: &Box<K::T>, number: u32, w: &mut Vec<u8>) {
        K::put(value, number, w);
    }
    fn get(value: &mut Box<K::T>, number: u32, r: &mut Reader<'_>) -> Result<(), Error> {
        K::get(value, number, r)
    }
    fn is_zero(_: &Box<K::T>) -> bool {
        false
    }
}

pub fn put_one<K: Kind>(w: &mut Vec<u8>, number: u32, value: &K::T) {
    put_tag(w, number, K::WIRE);
    K::put(value, number, w);
}

pub fn put_opt<K: Kind>(w: &mut Vec<u8>, number: u32, value: &Option<K::T>) {
    if let Some(value) = value {
        put_one::<K>(w, number, value);
    }
}

/// A field without presence, which is left out when it is zero or empty.
pub fn put_plain<K: Kind>(w: &mut Vec<u8>, number: u32, value: &K::T) {
    if !K::is_zero(value) {
        put_one::<K>(w, number, value);
    }
}

pub fn put_rep<K: Kind>(w: &mut Vec<u8>, number: u32, values: &[K::T]) {
    for value in values {
        put_one::<K>(w, number, value);
    }
}

pub fn put_packed<K: Kind>(w: &mut Vec<u8>, number: u32, values: &[K::T]) {
    if !values.is_empty() {
        let mut data = Vec::new();
        for value in values {
            K::put(value, number, &mut data);
        }
        put_one::<Bytes>(w, number, &data);
    }
}

pub fn put_map<K: Kind, V: Kind>(w: &mut Vec<u8>, number: u32, map: &BTreeMap<K::T, V::T>) {
    for (key, value) in map {
        let mut entry = Vec::new();
        put_one::<K>(&mut entry, 1, key);
        put_one::<V>(&mut entry, 2, value);
        put_one::<Bytes>(w, number, &entry);
    }
}

/// Reads one value into `current`, which nested messages are merged into.
/// Returns `None` if a closed enum does not list it.
pub fn get_one<K: Kind>(
    current: Option<K::T>,
    number: u32,
    r: &mut Reader<'_>,
    unknown: &mut Vec<u8>,
) -> Result<Option<K::T>, Error> {
    let mut value = current.unwrap_or_default();
    K::get(&mut value, number, r)?;
    if K::known(&value) {
        return Ok(Some(value));
    }
    put_one::<K>(unknown, number, &value);
    Ok(None)
}

pub fn get_opt<K: Kind>(
    field: &mut Option<K::T>,
    number: u32,
    wire: u8,
    r: &mut Reader<'_>,
    unknown: &mut Vec<u8>,
) -> Result<bool, Error> {
    if wire != K::WIRE {
        return Ok(false);
    }
    // Only a message is merged into the old value. Other kinds replace it, but
    // an unlisted enum value leaves it as it was.
    if matches!(K::WIRE, 2 | 3) {
        *field = get_one::<K>(field.take(), number, r, unknown)?;
    } else if let Some(value) = get_one::<K>(None, number, r, unknown)? {
        *field = Some(value);
    }
    Ok(true)
}

pub fn get_plain<K: Kind>(
    field: &mut K::T,
    number: u32,
    wire: u8,
    r: &mut Reader<'_>,
    unknown: &mut Vec<u8>,
) -> Result<bool, Error> {
    if wire != K::WIRE {
        return Ok(false);
    }
    if let Some(value) = get_one::<K>(None, number, r, unknown)? {
        *field = value;
    }
    Ok(true)
}

/// Accepts packed and unpacked values, whichever the field is declared as.
pub fn get_rep<K: Kind>(
    field: &mut Vec<K::T>,
    number: u32,
    wire: u8,
    r: &mut Reader<'_>,
    unknown: &mut Vec<u8>,
) -> Result<bool, Error> {
    if wire == K::WIRE {
        field.extend(get_one::<K>(None, number, r, unknown)?);
    } else if wire == 2 && !matches!(K::WIRE, 2 | 3) {
        let mut packed = Reader {
            data: r.delimited()?,
            depth: r.depth,
        };
        while !packed.data.is_empty() {
            field.extend(get_one::<K>(None, number, &mut packed, unknown)?);
        }
    } else {
        return Ok(false);
    }
    Ok(true)
}

pub fn get_map<K: Kind<T: Ord>, V: Kind>(
    field: &mut BTreeMap<K::T, V::T>,
    number: u32,
    wire: u8,
    r: &mut Reader<'_>,
    unknown: &mut Vec<u8>,
) -> Result<bool, Error> {
    if wire != 2 {
        return Ok(false);
    }
    let data = r.delimited()?;
    let mut entry = r.nested(data)?;
    let (mut key, mut value) = (K::T::default(), V::T::default());
    while !entry.data.is_empty() {
        match entry.tag()? {
            (1, wire) if wire == K::WIRE => K::get(&mut key, 1, &mut entry)?,
            (2, wire) if wire == V::WIRE => V::get(&mut value, 2, &mut entry)?,
            (_, 4) => return Err(Error::Malformed),
            (other, wire) => entry.skip(other, wire)?,
        }
    }
    if V::known(&value) {
        field.insert(key, value);
    } else {
        put_one::<Bytes>(unknown, number, &data.to_vec());
    }
    Ok(true)
}
