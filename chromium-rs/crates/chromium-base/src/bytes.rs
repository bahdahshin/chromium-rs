// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Reading and writing bytes, after `base::SpanReader` and `base::SpanWriter`.

/// Reads from a slice. A failed read consumes nothing.
#[derive(Clone, Debug)]
pub struct Reader<'a> {
    rest: &'a [u8],
    read: usize,
}

macro_rules! read_int {
    ($($be:ident $le:ident $type:ty),*) => {$(
        pub fn $be(&mut self) -> Option<$type> {
            self.array().map(<$type>::from_be_bytes)
        }
        pub fn $le(&mut self) -> Option<$type> {
            self.array().map(<$type>::from_le_bytes)
        }
    )*};
}

impl<'a> Reader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self {
            rest: data,
            read: 0,
        }
    }
    pub fn read(&mut self, len: usize) -> Option<&'a [u8]> {
        let (head, tail) = self.rest.split_at_checked(len)?;
        self.rest = tail;
        self.read += len;
        Some(head)
    }
    pub fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.read(N)?.try_into().ok()
    }
    pub fn u8(&mut self) -> Option<u8> {
        self.array().map(|[b]| b)
    }
    read_int!(u16_be u16_le u16, u32_be u32_le u32, u64_be u64_le u64);

    pub fn remaining(&self) -> &'a [u8] {
        self.rest
    }
    pub fn num_read(&self) -> usize {
        self.read
    }
}

/// Appends to a growable buffer. Unlike `SpanWriter`, it never runs out.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Writer(Vec<u8>);

macro_rules! write_int {
    ($($be:ident $le:ident $type:ty),*) => {$(
        pub fn $be(&mut self, value: $type) {
            self.0.extend(value.to_be_bytes());
        }
        pub fn $le(&mut self, value: $type) {
            self.0.extend(value.to_le_bytes());
        }
    )*};
}

impl Writer {
    pub fn write(&mut self, bytes: &[u8]) {
        self.0.extend_from_slice(bytes);
    }
    pub fn u8(&mut self, value: u8) {
        self.0.push(value);
    }
    write_int!(u16_be u16_le u16, u32_be u32_le u32, u64_be u64_le u64);

    pub fn as_slice(&self) -> &[u8] {
        &self.0
    }
    pub fn into_vec(self) -> Vec<u8> {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let mut writer = Writer::default();
        writer.u8(1);
        writer.u16_be(0x0203);
        writer.u32_le(0x0403_0201);
        let bytes = writer.into_vec();
        assert_eq!(vec![1, 2, 3, 1, 2, 3, 4], bytes);
        let mut reader = Reader::new(&bytes);
        assert_eq!(Some(1), reader.u8());
        assert_eq!(None, reader.u64_be());
        assert_eq!(Some(0x0203), reader.u16_be());
        assert_eq!(Some(0x0403_0201), reader.u32_le());
        assert_eq!((None, 7), (reader.u8(), reader.num_read()));
    }
}
