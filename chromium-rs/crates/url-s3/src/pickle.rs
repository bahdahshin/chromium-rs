// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The part of `base::Pickle` that `Origin` uses to serialize itself: a
//! writer for strings and 64-bit integers, and a reader that goes back over the
//! same format. `chromium-base` has no pickle, so it is written out here.
//!
//! The format is a 4-byte native-endian payload size, then the payload. Each
//! item is written in little-endian order and padded to a multiple of 4 bytes.

/// Builds a pickle: `base::Pickle` with the writes that `Origin` makes.
#[derive(Clone, Debug, Default)]
pub(crate) struct PickleWriter {
    payload: Vec<u8>,
}

impl PickleWriter {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// `WriteString`: a 32-bit length, then the bytes, padded to 4 bytes.
    /// Returns `None` if the length does not fit in 31 bits, as the C++ check does.
    pub(crate) fn write_string(&mut self, value: &[u8]) -> Option<()> {
        let len = i32::try_from(value.len()).ok()?;
        self.payload.extend_from_slice(&len.to_le_bytes());
        self.payload.extend_from_slice(value);
        self.pad();
        Some(())
    }

    /// `WriteUInt64`.
    pub(crate) fn write_u64(&mut self, value: u64) {
        self.payload.extend_from_slice(&value.to_le_bytes());
    }

    /// `AsBytes()`: the header, then the payload. Returns `None` if the payload
    /// is too large for the 32-bit header.
    pub(crate) fn into_bytes(self) -> Option<Vec<u8>> {
        let size = u32::try_from(self.payload.len()).ok()?;
        let mut bytes = Vec::with_capacity(4 + self.payload.len());
        bytes.extend_from_slice(&size.to_le_bytes());
        bytes.extend_from_slice(&self.payload);
        Some(bytes)
    }

    fn pad(&mut self) {
        while !self.payload.len().is_multiple_of(4) {
            self.payload.push(0);
        }
    }
}

/// `base::PickleIterator`: reads the items of a pickle in order.
#[derive(Clone, Debug)]
pub(crate) struct PickleIterator<'a> {
    rest: &'a [u8],
}

impl<'a> PickleIterator<'a> {
    /// `PickleIterator::WithData`: `data` is a whole pickle, header included.
    /// Returns an iterator with nothing to read if the header does not match.
    pub(crate) fn with_data(data: &'a [u8]) -> Self {
        Self {
            rest: payload_of(data).unwrap_or(&[]),
        }
    }

    /// `ReachedEnd`.
    pub(crate) fn reached_end(&self) -> bool {
        self.rest.is_empty()
    }

    /// `ReadUInt64`.
    pub(crate) fn read_u64(&mut self) -> Option<u64> {
        self.take_array::<8>().map(u64::from_le_bytes)
    }

    /// `ReadStringPiece`: a length, then the bytes, then the padding.
    pub(crate) fn read_string_piece(&mut self) -> Option<&'a [u8]> {
        let len = self.take_array::<4>().map(i32::from_le_bytes)?;
        let Ok(len) = usize::try_from(len) else {
            self.rest = &[];
            return None;
        };
        let bytes = self.take(len)?;
        self.align(len);
        Some(bytes)
    }

    fn take(&mut self, len: usize) -> Option<&'a [u8]> {
        let Some((head, tail)) = self.rest.split_at_checked(len) else {
            self.rest = &[];
            return None;
        };
        self.rest = tail;
        Some(head)
    }

    fn take_array<const N: usize>(&mut self) -> Option<[u8; N]> {
        <[u8; N]>::try_from(self.take(N)?).ok()
    }

    fn align(&mut self, len: usize) {
        let pad = (4 - len % 4) % 4;
        let skip = pad.min(self.rest.len());
        self.rest = self.rest.get(skip..).unwrap_or(&[]);
    }
}

/// The payload of a whole pickle, as `PickleIterator::WithData` finds it: the
/// payload size in the header must fit in the data, and the header must be
/// padded to 4 bytes.
fn payload_of(data: &[u8]) -> Option<&[u8]> {
    let header: [u8; 4] = data.get(..4)?.try_into().ok()?;
    let payload_size = usize::try_from(u32::from_le_bytes(header)).ok()?;
    let header_size = data.len().checked_sub(payload_size)?;
    if header_size < 4 || !header_size.is_multiple_of(4) {
        return None;
    }
    data.get(header_size..)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strings_and_integers_round_trip() {
        let mut writer = PickleWriter::new();
        writer
            .write_string(b"https://example.com")
            .unwrap_or_default();
        writer.write_u64(0x0102_0304_0506_0708);
        let bytes = writer.into_bytes().unwrap_or_default();
        let mut reader = PickleIterator::with_data(&bytes);
        assert_eq!(
            reader.read_string_piece(),
            Some(&b"https://example.com"[..])
        );
        assert_eq!(reader.read_u64(), Some(0x0102_0304_0506_0708));
        assert!(reader.reached_end());
    }

    #[test]
    fn bad_header_reads_nothing() {
        let mut reader = PickleIterator::with_data(&[9, 0, 0, 0]);
        assert!(reader.reached_end());
        assert_eq!(reader.read_string_piece(), None);
    }
}
