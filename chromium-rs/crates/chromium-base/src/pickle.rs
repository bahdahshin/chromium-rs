// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `base::Pickle`: values one after another, each padded to 4 bytes.
//!
//! The payload is little-endian, as on every system Chromium runs on. A pickle
//! starts with its payload size in 4 bytes, and a larger header can follow.
//! Attachments are not here.

use crate::bytes::Reader;

const HEADER_SIZE: usize = 4;

/// `base::Pickle`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pickle {
    /// Header bytes after the payload size.
    extra_header: Vec<u8>,
    payload: Vec<u8>,
}

impl Default for Pickle {
    fn default() -> Self {
        Self::new()
    }
}

macro_rules! write {
    ($(#[$doc:meta])* $name:ident, $type:ty) => {
        $(#[$doc])*
        pub fn $name(&mut self, value: $type) {
            self.write_bytes(&value.to_le_bytes());
        }
    };
}

impl Pickle {
    pub fn new() -> Self {
        Self::with_header_size(HEADER_SIZE)
    }

    /// A pickle with room for a header of `size` bytes, rounded up to 4. A size
    /// under 4 is taken as 4, where C++ stops the program.
    pub fn with_header_size(size: usize) -> Self {
        let size = size.max(HEADER_SIZE).next_multiple_of(4);
        Self {
            extra_header: vec![0; size - HEADER_SIZE],
            payload: Vec::new(),
        }
    }

    /// `WithData`: a copy of a whole pickle. `None` if the header does not fit
    /// the data, where C++ returns a pickle without data.
    pub fn with_data(data: &[u8]) -> Option<Self> {
        let payload = payload_of(data)?;
        let header = data.len().checked_sub(payload.len())?;
        Some(Self {
            extra_header: data.get(HEADER_SIZE..header)?.to_vec(),
            payload: payload.to_vec(),
        })
    }

    /// `AsBytes()`.
    pub fn as_bytes(&self) -> Vec<u8> {
        // The payload never gets longer than `u32::MAX`, see `write_bytes`.
        let size = u32::try_from(self.payload.len()).unwrap_or(u32::MAX);
        let mut out = size.to_le_bytes().to_vec();
        out.extend_from_slice(&self.extra_header);
        out.extend_from_slice(&self.payload);
        out
    }
    /// `size()`: header and payload.
    pub fn size(&self) -> usize {
        HEADER_SIZE + self.extra_header.len() + self.payload.len()
    }
    pub fn payload_size(&self) -> usize {
        self.payload.len()
    }
    pub fn payload_bytes(&self) -> &[u8] {
        &self.payload
    }
    /// The header after the payload size.
    pub fn extra_header_mut(&mut self) -> &mut [u8] {
        &mut self.extra_header
    }
    /// `PickleIterator(pickle)`.
    pub fn iter(&self) -> PickleIterator<'_> {
        PickleIterator {
            reader: Reader::new(&self.payload),
        }
    }

    /// `WriteBool`: 4 bytes.
    pub fn write_bool(&mut self, value: bool) {
        self.write_int(i32::from(value));
    }
    write!(write_int, i32);
    write!(
        /// `WriteUInt16`: 4 bytes with the padding.
        write_u16,
        u16
    );
    write!(write_u32, u32);
    write!(
        /// `WriteInt64`, and `WriteLong`.
        write_i64,
        i64
    );
    write!(write_u64, u64);
    write!(write_float, f32);
    write!(write_double, f64);

    /// `WriteString` and `WriteData`: the length, then the bytes. A length over
    /// `i32::MAX` writes nothing, where C++ stops the program.
    pub fn write_string(&mut self, value: impl AsRef<[u8]>) {
        let value = value.as_ref();
        if let Ok(len) = i32::try_from(value.len()) {
            self.write_int(len);
            self.write_bytes(value);
        }
    }
    /// `WriteString16`: the length in units, then the units.
    pub fn write_string16(&mut self, value: &[u16]) {
        if let Ok(len) = i32::try_from(value.len()) {
            self.write_int(len);
            let bytes: Vec<u8> = value.iter().flat_map(|c| c.to_le_bytes()).collect();
            self.write_bytes(&bytes);
        }
    }
    /// `WriteBytes`: no length, padded to 4 bytes. Nothing is written if the
    /// payload would not fit in 32 bits, where C++ stops the program.
    pub fn write_bytes(&mut self, bytes: &[u8]) {
        let len = self.payload.len().saturating_add(bytes.len());
        if len <= (u32::MAX - 3) as usize {
            self.payload.extend_from_slice(bytes);
            self.payload.resize(len.next_multiple_of(4), 0);
        }
    }
}

/// `base::PickleIterator`. A read that fails skips to the end, so later reads
/// fail too.
#[derive(Clone, Debug)]
pub struct PickleIterator<'a> {
    reader: Reader<'a>,
}

macro_rules! read {
    ($(#[$doc:meta])* $name:ident, $type:ty) => {
        $(#[$doc])*
        pub fn $name(&mut self) -> Option<$type> {
            self.read_bytes(size_of::<$type>())?
                .try_into()
                .ok()
                .map(<$type>::from_le_bytes)
        }
    };
}

impl<'a> PickleIterator<'a> {
    /// `PickleIterator::WithData`: a whole pickle with its header. Reads
    /// nothing if the header does not fit the data.
    pub fn with_data(data: &'a [u8]) -> Self {
        Self {
            reader: Reader::new(payload_of(data).unwrap_or(&[])),
        }
    }

    /// `ReadBool`: the first of 4 bytes.
    pub fn read_bool(&mut self) -> Option<bool> {
        Some(self.read_bytes(1)?.first()? != &0)
    }
    read!(read_int, i32);
    read!(read_u16, u16);
    read!(read_u32, u32);
    read!(
        /// `ReadInt64`, and `ReadLong`.
        read_i64,
        i64
    );
    read!(read_u64, u64);
    read!(read_float, f32);
    read!(read_double, f64);

    /// `ReadLength`: an `int` that is not negative.
    pub fn read_length(&mut self) -> Option<usize> {
        let len = usize::try_from(self.read_int()?).ok();
        if len.is_none() {
            self.skip_to_end();
        }
        len
    }
    /// `ReadStringPiece` and `ReadData`.
    pub fn read_string(&mut self) -> Option<&'a [u8]> {
        let len = self.read_length()?;
        self.read_bytes(len)
    }
    /// `ReadString16`.
    pub fn read_string16(&mut self) -> Option<Vec<u16>> {
        // The length is an `int`, so twice as much fits.
        let len = self.read_length()? * 2;
        let units = self.read_bytes(len)?.chunks_exact(2);
        Some(
            units
                .filter_map(|c| Some(u16::from_le_bytes(c.try_into().ok()?)))
                .collect(),
        )
    }
    /// `ReadBytes`: `len` bytes, then the padding, if there is any.
    pub fn read_bytes(&mut self, len: usize) -> Option<&'a [u8]> {
        let bytes = self.reader.read(len);
        if bytes.is_none() {
            self.skip_to_end();
        }
        let padding = (4 - len % 4) % 4;
        self.reader.read(padding.min(self.reader.remaining().len()));
        bytes
    }
    /// `ReachedEnd`.
    pub fn reached_end(&self) -> bool {
        self.remaining_bytes() == 0
    }
    /// `RemainingBytes`.
    pub fn remaining_bytes(&self) -> usize {
        self.reader.remaining().len()
    }

    fn skip_to_end(&mut self) {
        self.reader.read(self.reader.remaining().len());
    }
}

fn payload_of(data: &[u8]) -> Option<&[u8]> {
    let size = u32::from_le_bytes(*data.first_chunk()?);
    let header = data.len().checked_sub(usize::try_from(size).ok()?)?;
    if header < HEADER_SIZE || !header.is_multiple_of(4) {
        return None;
    }
    data.get(header..)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `PickleTest.EncodeDecode`, and the 16-bit and floating point tests.
    #[test]
    fn encode_decode() {
        let mut pickle = Pickle::new();
        pickle.write_bool(false);
        pickle.write_bool(true);
        pickle.write_int(2_093_847_192);
        pickle.write_i64(1_093_847_192);
        pickle.write_u16(32_123);
        pickle.write_u32(1_593_847_192);
        pickle.write_i64(-0x7E8C_A925_3104_BDFC);
        pickle.write_u64(0xCE8C_A925_3104_BDF7);
        pickle.write_float(3.25);
        pickle.write_double(-0.1);
        pickle.write_string("Hello world");
        pickle.write_string16(&"Hello, world".encode_utf16().collect::<Vec<_>>());
        pickle.write_string(b"AAA\0BBB\0");
        let bytes = pickle.as_bytes();
        assert_eq!(bytes.len(), pickle.size());
        let copy = Pickle::with_data(&bytes);
        assert_eq!(Some(&pickle), copy.as_ref());
        for mut iter in [pickle.iter(), PickleIterator::with_data(&bytes)] {
            assert_eq!(Some(false), iter.read_bool());
            assert_eq!(Some(true), iter.read_bool());
            assert_eq!(Some(2_093_847_192), iter.read_int());
            assert_eq!(Some(1_093_847_192), iter.read_i64());
            assert_eq!(Some(32_123), iter.read_u16());
            assert_eq!(Some(1_593_847_192), iter.read_u32());
            assert_eq!(Some(-0x7E8C_A925_3104_BDFC), iter.read_i64());
            assert_eq!(Some(0xCE8C_A925_3104_BDF7), iter.read_u64());
            assert_eq!(Some(3.25), iter.read_float());
            assert_eq!(Some(-0.1), iter.read_double());
            assert_eq!(Some(&b"Hello world"[..]), iter.read_string());
            let text = iter.read_string16().unwrap_or_default();
            assert_eq!("Hello, world", String::from_utf16_lossy(&text));
            assert_eq!(Some(&b"AAA\0BBB\0"[..]), iter.read_string());
            assert!(iter.reached_end());
            assert_eq!(None, iter.read_int());
        }
    }

    #[test]
    fn padding() {
        let mut pickle = Pickle::new();
        pickle.write_string("abcde");
        pickle.write_u16(1);
        assert_eq!(
            b"\x10\0\0\0\x05\0\0\0abcde\0\0\0\x01\0\0\0"[..],
            pickle.as_bytes()
        );
    }

    #[test]
    fn bad_data() {
        for data in [&b""[..], b"\0\0\0", b"\x05\0\0\0abcd", b"\xff\xff\xff\xff"] {
            assert!(PickleIterator::with_data(data).reached_end());
            assert_eq!(None, Pickle::with_data(data));
        }
        // A negative length, and one that is too long: nothing more can be read.
        for len in [-1, 5, i32::MAX] {
            let mut pickle = Pickle::new();
            pickle.write_int(len);
            pickle.write_int(7);
            let mut iter = pickle.iter();
            assert_eq!(None, iter.read_string());
            assert_eq!(None, iter.read_int());
            assert_eq!(None, pickle.iter().read_string16());
        }
    }

    #[test]
    fn larger_header() {
        let mut pickle = Pickle::with_header_size(10);
        pickle.write_int(5);
        pickle.extra_header_mut().fill(9);
        let bytes = pickle.as_bytes();
        assert_eq!(16, bytes.len());
        assert_eq!(Some(5), PickleIterator::with_data(&bytes).read_int());
    }
}
