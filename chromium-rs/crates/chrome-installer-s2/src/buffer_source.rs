// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/zucchini/buffer_source.h` and `buffer_source.cc`.
//!
//! `BufferSource` is a `ConstBufferView` with a cursor: every read moves the
//! start of the view forward. Reads that need more bytes than are left do not
//! move the cursor, except `skip` and `get_region`-style reads that document it.

use std::ops::Deref;

use components_signin_s1::algorithm::sign_extend;
use components_signin_s1::buffer_view::{ConstBufferView, Pod};

/// The most bytes that a LEB128 integer of 32 bits can take.
pub const MAX_LEB128_SIZE: usize = 5;

/// A cursor over a `ConstBufferView`. Derefs to the view for its other methods.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BufferSource<'a> {
    view: ConstBufferView<'a>,
}

impl<'a> Deref for BufferSource<'a> {
    type Target = ConstBufferView<'a>;

    fn deref(&self) -> &ConstBufferView<'a> {
        &self.view
    }
}

impl<'a> BufferSource<'a> {
    /// `BufferSource::FromRange`: the bytes of `data` from `first` to `last`.
    ///
    /// # Panics
    ///
    /// Panics if `first` is after `last`, or `last` is after the end of `data`.
    pub fn from_range(data: &'a [u8], first: usize, last: usize) -> Self {
        BufferSource {
            view: ConstBufferView::from_range(data, first, last),
        }
    }

    /// `explicit BufferSource(const ConstBufferView& buffer)`.
    pub fn new(buffer: ConstBufferView<'a>) -> Self {
        BufferSource { view: buffer }
    }

    /// `BufferSource(const ConstBufferView& buffer, size_type offset)`: a view
    /// into `buffer` that starts at `offset`. The view is truncated if `offset`
    /// is past the end.
    pub fn with_offset(buffer: ConstBufferView<'a>, offset: usize) -> Self {
        let mut source = BufferSource::new(buffer);
        source.skip(offset);
        source
    }

    /// `Skip`: advances the cursor by `n` bytes if there are enough bytes left.
    /// Otherwise moves the cursor to the end and returns false.
    pub fn skip(&mut self, n: usize) -> bool {
        if n > self.remaining() {
            let rest = self.remaining();
            self.view.remove_prefix(rest);
            return false;
        }
        self.view.remove_prefix(n);
        true
    }

    /// `CheckNextValue`: whether `value` equals the value that starts at the
    /// cursor, read as the same type. False if too few bytes are left.
    pub fn check_next_value<T: Pod + PartialEq>(&self, value: T) -> bool {
        if self.remaining() < T::SIZE {
            return false;
        }
        T::from_ne_bytes_slice(self.view.as_span()) == value
    }

    /// `CheckNextBytes`: whether the next `bytes.len()` bytes equal `bytes`.
    pub fn check_next_bytes(&self, bytes: &[u8]) -> bool {
        self.remaining() >= bytes.len() && self.view.as_span().starts_with(bytes)
    }

    /// `ConsumeBytes`: as `check_next_bytes`, and advances the cursor past
    /// `bytes` if they match.
    pub fn consume_bytes(&mut self, bytes: &[u8]) -> bool {
        if !self.check_next_bytes(bytes) {
            return false;
        }
        self.view.remove_prefix(bytes.len());
        true
    }

    /// `GetValue`: reads a `T` at the cursor and advances past it. Returns
    /// `None`, and leaves the cursor, if too few bytes are left.
    pub fn get_value<T: Pod>(&mut self) -> Option<T> {
        if self.remaining() < T::SIZE {
            return None;
        }
        let value = T::from_ne_bytes_slice(self.view.as_span());
        self.view.remove_prefix(T::SIZE);
        Some(value)
    }

    /// `GetPointer`: the C++ returns a pointer into the data. Here the value is
    /// read and copied, and the cursor moves past it the same way. Returns
    /// `None`, and leaves the cursor, if too few bytes are left.
    pub fn get_pointer<T: Pod>(&mut self) -> Option<T> {
        self.get_value::<T>()
    }

    /// `GetArray`: reads `count` values of type `T` at the cursor and advances
    /// past them. Returns `None`, and leaves the cursor, if too few bytes are
    /// left. The check is made before anything is allocated, so a large `count`
    /// from damaged data costs nothing.
    pub fn get_array<T: Pod>(&mut self, count: usize) -> Option<Vec<T>> {
        if self.remaining() / T::SIZE < count {
            return None;
        }
        let bytes = count * T::SIZE;
        let span = self.view.as_span();
        let values = (0..count)
            .map(|i| {
                let start = i * T::SIZE;
                T::from_ne_bytes_slice(span.get(start..).unwrap_or_default())
            })
            .collect();
        self.view.remove_prefix(bytes);
        Some(values)
    }

    /// `GetRegion`: if `count` bytes are left, returns a view of them and
    /// advances the cursor past them. Otherwise returns `None`.
    pub fn get_region(&mut self, count: usize) -> Option<ConstBufferView<'a>> {
        if self.remaining() < count {
            return None;
        }
        let region = ConstBufferView::with_len(self.view.as_span(), count);
        self.view.remove_prefix(count);
        Some(region)
    }

    /// `GetUleb128`: reads an unsigned LEB128 value at the cursor. On success
    /// advances the cursor and returns the value. Otherwise returns `None` and
    /// leaves the cursor. Bits beyond 32 are discarded.
    pub fn get_uleb128(&mut self) -> Option<u32> {
        let span = self.view.as_span();
        let shift_lim = span.len().min(MAX_LEB128_SIZE) * 7;
        let mut value: u32 = 0;
        let mut shift = 0usize;
        let mut index = 0usize;
        while shift < shift_lim {
            let b = u32::from(span.get(index).copied().unwrap_or_default());
            // When `shift == 28`, the shift discards the "???" bits.
            value |= (b & 0x7F) << shift;
            if b & 0x80 == 0 {
                self.view.seek(index + 1);
                return Some(value);
            }
            shift += 7;
            index += 1;
        }
        None
    }

    /// `GetSleb128`: reads a signed LEB128 value at the cursor. On success
    /// advances the cursor and returns the value. Otherwise returns `None` and
    /// leaves the cursor. Bits beyond 32 are discarded.
    pub fn get_sleb128(&mut self) -> Option<i32> {
        let span = self.view.as_span();
        let shift_lim = span.len().min(MAX_LEB128_SIZE) * 7;
        let mut value: i32 = 0;
        let mut shift = 0usize;
        let mut index = 0usize;
        while shift < shift_lim {
            let b = u32::from(span.get(index).copied().unwrap_or_default());
            // When `shift == 28`, the shift discards the "???" bits.
            value |= ((b & 0x7F) << shift) as i32;
            if b & 0x80 == 0 {
                self.view.seek(index + 1);
                let result = if shift == 28 {
                    value
                } else {
                    sign_extend((shift + 6) as u32, value)
                };
                return Some(result);
            }
            shift += 7;
            index += 1;
        }
        None
    }

    /// `SkipLeb128`: advances past a LEB128 value at the cursor without reading
    /// it. Returns false, and leaves the cursor, if no terminating byte is found.
    pub fn skip_leb128(&mut self) -> bool {
        let span = self.view.as_span();
        let lim = span.len().min(MAX_LEB128_SIZE);
        for (index, byte) in span.iter().take(lim).enumerate() {
            if byte & 0x80 == 0 {
                self.view.seek(index + 1);
                return true;
            }
        }
        false
    }

    /// `Remaining`: the number of bytes from the cursor to the end.
    pub fn remaining(&self) -> usize {
        self.view.size()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `ParseHexString`: the bytes of the hex digits, separated by spaces.
    fn parse_hex(text: &str) -> Vec<u8> {
        text.split_whitespace()
            .map(|pair| u8::from_str_radix(pair, 16).unwrap_or_default())
            .collect()
    }

    fn fixture() -> Vec<u8> {
        parse_hex("10 32 54 76 98 BA DC FE 10 00")
    }

    /// A value of 6 bytes: a `u32` and a `u16`, unaligned.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct ValueType {
        a: u32,
        b: u16,
    }

    impl Pod for ValueType {
        const SIZE: usize = 6;

        fn from_ne_bytes_slice(bytes: &[u8]) -> Self {
            ValueType {
                a: u32::from_ne_bytes_slice(bytes),
                b: u16::from_ne_bytes_slice(bytes.get(4..).unwrap_or_default()),
            }
        }

        fn to_ne_bytes_vec(self) -> Vec<u8> {
            let mut out = self.a.to_ne_bytes().to_vec();
            out.extend_from_slice(&self.b.to_ne_bytes());
            out
        }
    }

    #[test]
    fn ctor_with_offset() {
        let bytes = fixture();
        let view = ConstBufferView::new(&bytes);
        for offset in 0..bytes.len() * 2 {
            let source = BufferSource::with_offset(view, offset);
            let expected_remaining = bytes.len() - bytes.len().min(offset);
            assert_eq!(expected_remaining, source.remaining());
        }
        let source1 = BufferSource::with_offset(view, 5);
        assert!(source1.check_next_bytes(&[0xBA, 0xDC, 0xFE, 0x10]));
        let source2 = BufferSource::with_offset(view, 0);
        assert!(source2.check_next_bytes(&[0x10, 0x32, 0x54, 0x76]));
        let source3 = BufferSource::with_offset(view, 9);
        assert!(source3.check_next_bytes(&[0x00]));
    }

    #[test]
    fn skip() {
        let bytes = fixture();
        let mut source = BufferSource::new(ConstBufferView::new(&bytes));
        assert_eq!(bytes.len(), source.remaining());
        assert!(source.skip(2));
        assert_eq!(bytes.len() - 2, source.remaining());
        assert!(source.skip(bytes.len() - 2)); // Skip to end.
        assert_eq!(0, source.remaining());
        assert!(!source.skip(1));
        assert_eq!(0, source.remaining());
        assert!(!source.skip(4));
        assert_eq!(0, source.remaining());
    }

    #[test]
    fn skip_across_end() {
        let bytes = fixture();
        let mut source = BufferSource::new(ConstBufferView::new(&bytes));
        assert_eq!(bytes.len(), source.remaining());
        assert!(source.skip(2));
        assert_eq!(bytes.len() - 2, source.remaining());
        assert!(source.skip(5));
        assert_eq!(bytes.len() - 7, source.remaining());
        assert!(!source.skip(10)); // Skip past end.
        assert_eq!(0, source.remaining());
        assert!(!source.skip(1));
        assert_eq!(0, source.remaining());
        assert!(!source.skip(4));
        assert_eq!(0, source.remaining());
    }

    #[test]
    fn check_next_bytes() {
        let bytes = fixture();
        let mut source = BufferSource::new(ConstBufferView::new(&bytes));
        assert!(source.check_next_bytes(&[0x10, 0x32, 0x54, 0x76]));
        assert!(source.skip(4));
        assert!(source.check_next_bytes(&[0x98, 0xBA, 0xDC, 0xFE]));
        // Cursor has not advanced, so check fails.
        assert!(!source.check_next_bytes(&[0x10, 0x00]));
        assert!(source.skip(4));
        assert_eq!(2, source.remaining());
        // Goes beyond end by 2 bytes.
        assert!(!source.check_next_bytes(&[0x10, 0x00, 0x00, 0x00]));
        assert_eq!(2, source.remaining());
    }

    #[test]
    fn consume_bytes() {
        let bytes = fixture();
        let mut source = BufferSource::new(ConstBufferView::new(&bytes));
        assert!(!source.consume_bytes(&[0x10, 0x00]));
        assert_eq!(bytes.len(), source.remaining());
        assert!(source.consume_bytes(&[0x10, 0x32, 0x54, 0x76]));
        assert_eq!(6, source.remaining());
        assert!(source.consume_bytes(&[0x98, 0xBA, 0xDC, 0xFE]));
        assert_eq!(2, source.remaining());
        // Goes beyond end by 2 bytes.
        assert!(!source.consume_bytes(&[0x10, 0x00, 0x00, 0x00]));
        assert_eq!(2, source.remaining());
    }

    #[test]
    fn check_next_value() {
        let bytes = fixture();
        let mut source = BufferSource::new(ConstBufferView::new(&bytes));
        assert!(source.check_next_value(0x7654_3210_u32));
        assert!(!source.check_next_value(0x0_u32));
        assert!(source.check_next_value(0xFEDC_BA98_7654_3210_u64));
        assert!(!source.check_next_value(0x0_u64));
        assert!(source.skip(8));
        assert_eq!(2, source.remaining());
        // Goes beyond end by 2 bytes.
        assert!(!source.check_next_value(0x1000_u32));
    }

    #[test]
    fn get_value_integral() {
        let bytes = fixture();
        let mut source = BufferSource::new(ConstBufferView::new(&bytes));
        assert_eq!(Some(0x7654_3210_u32), source.get_value::<u32>());
        assert_eq!(6, source.remaining());
        assert_eq!(Some(0xFEDC_BA98_u32), source.get_value::<u32>());
        assert_eq!(2, source.remaining());
        assert_eq!(None, source.get_value::<u32>());
        assert_eq!(2, source.remaining());
    }

    #[test]
    fn get_value_aggregate() {
        let bytes = fixture();
        let mut source = BufferSource::new(ConstBufferView::new(&bytes));
        let value = source.get_value::<ValueType>();
        assert_eq!(
            Some(ValueType {
                a: 0x7654_3210,
                b: 0xBA98
            }),
            value
        );
        assert_eq!(4, source.remaining());
    }

    #[test]
    fn get_value_unaligned() {
        let bytes = fixture();
        let mut source = BufferSource::new(ConstBufferView::new(&bytes));
        assert_eq!(Some(0x10_u8), source.get_value::<u8>());
        assert_eq!(Some(0x5432_u16), source.get_value::<u16>());
        assert_eq!(Some(0xDCBA_9876_u32), source.get_value::<u32>());
    }

    #[test]
    fn get_region() {
        let bytes = fixture();
        let mut source = BufferSource::new(ConstBufferView::new(&bytes));
        let region = source.get_region(0);
        assert_eq!(bytes.len(), source.remaining());
        assert!(region.is_some_and(|region| region.empty()));
        let region = source.get_region(2);
        assert_eq!(Some(vec![0x10, 0x32]), region.map(|r| r.as_span().to_vec()));
        assert_eq!(8, source.remaining());
        assert_eq!(None, source.get_region(bytes.len()));
        assert_eq!(8, source.remaining());
    }

    #[test]
    fn get_pointer_integral() {
        let bytes = fixture();
        let mut source = BufferSource::new(ConstBufferView::new(&bytes));
        assert_eq!(Some(0x7654_3210_u32), source.get_pointer::<u32>());
        assert_eq!(6, source.remaining());
        assert_eq!(Some(0xFEDC_BA98_u32), source.get_pointer::<u32>());
        assert_eq!(2, source.remaining());
        assert_eq!(None, source.get_pointer::<u32>());
        assert_eq!(2, source.remaining());
    }

    #[test]
    fn get_pointer_integral_misaligned() {
        let bytes = fixture();
        let mut source = BufferSource::new(ConstBufferView::new(&bytes));
        assert!(source.skip(1));
        assert_eq!(9, source.remaining());
        assert_eq!(Some(0x9876_5432_u32), source.get_pointer::<u32>());
        assert_eq!(5, source.remaining());
        assert!(source.skip(1));
        assert_eq!(4, source.remaining());
        assert_eq!(Some(0x0010_FEDC_u32), source.get_pointer::<u32>());
        assert_eq!(0, source.remaining());
    }

    #[test]
    fn get_pointer_aggregate() {
        let bytes = fixture();
        let mut source = BufferSource::new(ConstBufferView::new(&bytes));
        let value = source.get_pointer::<ValueType>();
        assert_eq!(
            Some(ValueType {
                a: 0x7654_3210,
                b: 0xBA98
            }),
            value
        );
        assert_eq!(4, source.remaining());
    }

    #[test]
    fn get_array_integral() {
        let bytes = fixture();
        let mut source = BufferSource::new(ConstBufferView::new(&bytes));
        assert_eq!(None, source.get_array::<u32>(3));
        assert_eq!(
            Some(vec![0x7654_3210_u32, 0xFEDC_BA98_u32]),
            source.get_array::<u32>(2)
        );
        assert_eq!(2, source.remaining());
    }

    #[test]
    fn get_array_integral_misaligned() {
        let bytes = fixture();
        let mut source = BufferSource::new(ConstBufferView::new(&bytes));
        assert!(source.skip(1));
        assert_eq!(None, source.get_array::<u32>(3));
        assert_eq!(
            Some(vec![0x9876_5432_u32, 0x10FE_DCBA_u32]),
            source.get_array::<u32>(2)
        );
        assert_eq!(1, source.remaining());
    }

    #[test]
    fn get_array_aggregate() {
        let bytes = fixture();
        let mut source = BufferSource::new(ConstBufferView::new(&bytes));
        assert_eq!(None, source.get_array::<ValueType>(2));
        assert_eq!(
            Some(vec![ValueType {
                a: 0x7654_3210,
                b: 0xBA98
            }]),
            source.get_array::<ValueType>(1)
        );
        assert_eq!(4, source.remaining());
    }

    #[test]
    fn get_array_empty() {
        let bytes = fixture();
        let mut source = BufferSource::new(ConstBufferView::new(&bytes));
        assert_eq!(Some(vec![]), source.get_array::<u32>(0));
        assert_eq!(10, source.remaining());
    }

    /// Runs `GetUleb128` on the bytes in `hex`. Returns the value and the
    /// number of bytes consumed, or `None` on failure. The cursor must not move
    /// on failure.
    fn run_uleb(hex: &str) -> Option<(u32, usize)> {
        let bytes = parse_hex(hex);
        let mut source = BufferSource::new(ConstBufferView::new(&bytes));
        let value = source.get_uleb128();
        let consumed = bytes.len() - source.remaining();
        match value {
            Some(value) => Some((value, consumed)),
            None => {
                assert_eq!(0, consumed);
                None
            }
        }
    }

    /// Runs `GetSleb128` on the bytes in `hex`, as `run_uleb` does.
    fn run_sleb(hex: &str) -> Option<(i32, usize)> {
        let bytes = parse_hex(hex);
        let mut source = BufferSource::new(ConstBufferView::new(&bytes));
        let value = source.get_sleb128();
        let consumed = bytes.len() - source.remaining();
        match value {
            Some(value) => Some((value, consumed)),
            None => {
                assert_eq!(0, consumed);
                None
            }
        }
    }

    /// Runs `SkipLeb128` on the bytes in `hex`. Returns the number of bytes
    /// consumed, or `None` on failure.
    fn run_skip(hex: &str) -> Option<usize> {
        let bytes = parse_hex(hex);
        let mut source = BufferSource::new(ConstBufferView::new(&bytes));
        let success = source.skip_leb128();
        let consumed = bytes.len() - source.remaining();
        if success {
            Some(consumed)
        } else {
            assert_eq!(0, consumed);
            None
        }
    }

    #[test]
    fn get_uleb128() {
        assert_eq!(Some((0x0, 1)), run_uleb("00"));
        assert_eq!(Some((0x20, 1)), run_uleb("20"));
        assert_eq!(Some((0x42, 1)), run_uleb("42"));
        assert_eq!(Some((0x7F, 1)), run_uleb("7F"));
        assert_eq!(None, run_uleb("80")); // Out of data.
        assert_eq!(Some((0x0, 2)), run_uleb("80 00")); // Redundant code.
        assert_eq!(Some((0x80, 2)), run_uleb("80 01"));
        assert_eq!(Some((0x7F, 2)), run_uleb("FF 00")); // Redundant (unsigned).
        assert_eq!(Some((0x3FFF, 2)), run_uleb("FF 7F"));
        assert_eq!(Some((0x0, 1)), run_uleb("00 80")); // Only reads byte 0.
        assert_eq!(None, run_uleb("80 80")); // Out of data.
        assert_eq!(None, run_uleb("F1 88")); // Out of data.
        assert_eq!(Some((0x0, 3)), run_uleb("80 80 00")); // Redundant code.
        assert_eq!(Some((0x4000, 3)), run_uleb("80 80 01"));
        assert_eq!(Some((0x0010_0000, 3)), run_uleb("80 80 40"));
        assert_eq!(Some((0x001F_FFFF, 3)), run_uleb("FF FF 7F"));
        assert_eq!(Some((0x0, 1)), run_uleb("00 00 80")); // Only reads byte 0.
        assert_eq!(None, run_uleb("80 80 80")); // Out of data.
        assert_eq!(None, run_uleb("AB CD EF")); // Out of data.
        assert_eq!(Some((0x0, 4)), run_uleb("80 80 80 00")); // Redundant code.
        assert_eq!(Some((0x0010_0000, 4)), run_uleb("80 80 C0 00"));
        assert_eq!(Some((0x0020_0000, 4)), run_uleb("80 80 80 01"));
        assert_eq!(Some((0x0800_0000, 4)), run_uleb("80 80 80 40"));
        assert_eq!(Some((0x001F_C07F, 4)), run_uleb("FF 80 FF 00"));
        assert_eq!(Some((0x0, 5)), run_uleb("80 80 80 80 00")); // Redundant code.
        assert_eq!(Some((0x1000_0000, 5)), run_uleb("80 80 80 80 01"));
        assert_eq!(Some((0x1020_4081, 5)), run_uleb("81 81 81 81 01"));
        assert_eq!(Some((0x7FFF_FFFF, 5)), run_uleb("FF FF FF FF 07"));
        assert_eq!(Some((0x8000_0000, 5)), run_uleb("80 80 80 80 08"));
        assert_eq!(Some((0xFFFF_FFFF, 5)), run_uleb("FF FF FF FF 0F"));
        assert_eq!(None, run_uleb("FF FF FF FF 80")); // Too long / out of data.
        assert_eq!(Some((0x0FFF_FFFF, 5)), run_uleb("FF FF FF FF 10")); // "1" discarded.
        assert_eq!(Some((0x0000_0000, 5)), run_uleb("80 80 80 80 20")); // "2" discarded.
        assert_eq!(Some((0xA54A_952A, 5)), run_uleb("AA AA AA AA 7A")); // "7" discarded.
        assert_eq!(None, run_uleb("FF FF FF FF FF 00")); // Too long.
    }

    #[test]
    fn get_sleb128() {
        assert_eq!(Some((0x0, 1)), run_sleb("00"));
        assert_eq!(Some((0x20, 1)), run_sleb("20"));
        assert_eq!(Some((-0x3E, 1)), run_sleb("42"));
        assert_eq!(Some((-0x1, 1)), run_sleb("7F"));
        assert_eq!(None, run_sleb("80")); // Out of data.
        assert_eq!(Some((0x0, 2)), run_sleb("80 00")); // Redundant code.
        assert_eq!(Some((0x80, 2)), run_sleb("80 01"));
        assert_eq!(Some((0x7F, 2)), run_sleb("FF 00")); // Not redundant.
        assert_eq!(Some((-0x1, 2)), run_sleb("FF 7F")); // Redundant code.
        assert_eq!(Some((0x0, 1)), run_sleb("00 80")); // Only reads byte 0.
        assert_eq!(None, run_sleb("80 80")); // Out of data.
        assert_eq!(None, run_sleb("F1 88")); // Out of data.
        assert_eq!(Some((0x0, 3)), run_sleb("80 80 00")); // Redundant code.
        assert_eq!(Some((0x4000, 3)), run_sleb("80 80 01"));
        assert_eq!(Some((-0x10_0000, 3)), run_sleb("80 80 40"));
        assert_eq!(Some((-0x1, 3)), run_sleb("FF FF 7F")); // Redundant code.
        assert_eq!(Some((0x0, 1)), run_sleb("00 00 80")); // Only reads byte 0.
        assert_eq!(None, run_sleb("80 80 80")); // Out of data.
        assert_eq!(None, run_sleb("AB CD EF")); // Out of data.
        assert_eq!(Some((0x0, 4)), run_sleb("80 80 80 00")); // Redundant code.
        assert_eq!(Some((0x0010_0000, 4)), run_sleb("80 80 C0 00"));
        assert_eq!(Some((0x0020_0000, 4)), run_sleb("80 80 80 01"));
        assert_eq!(Some((-0x0800_0000, 4)), run_sleb("80 80 80 40"));
        assert_eq!(Some((0x001F_C07F, 4)), run_sleb("FF 80 FF 00"));
        assert_eq!(Some((0x0, 5)), run_sleb("80 80 80 80 00")); // Redundant code.
        assert_eq!(Some((0x1000_0000, 5)), run_sleb("80 80 80 80 01"));
        assert_eq!(Some((0x1020_4081, 5)), run_sleb("81 81 81 81 01"));
        assert_eq!(Some((0x7FFF_FFFF, 5)), run_sleb("FF FF FF FF 07"));
        // Signed 0x80000000 is already negative.
        assert_eq!(Some((i32::MIN, 5)), run_sleb("80 80 80 80 08"));
        assert_eq!(Some((-0x1, 5)), run_sleb("FF FF FF FF 0F")); // Redundant code.
        assert_eq!(None, run_sleb("FF FF FF FF 80")); // Too long / out of data.
        assert_eq!(Some((0x0FFF_FFFF, 5)), run_sleb("FF FF FF FF 10")); // "1" discarded.
        assert_eq!(Some((0x0000_0000, 5)), run_sleb("80 80 80 80 20")); // "2" discarded.
        assert_eq!(Some((-0x5AB5_6AD6, 5)), run_sleb("AA AA AA AA 7A")); // "7" discarded.
        assert_eq!(None, run_sleb("FF FF FF FF FF 00")); // Too long.
    }

    #[test]
    fn skip_leb128() {
        assert_eq!(Some(1), run_skip("00"));
        assert_eq!(Some(1), run_skip("20"));
        assert_eq!(Some(1), run_skip("42"));
        assert_eq!(Some(1), run_skip("7F"));
        assert_eq!(None, run_skip("80")); // Out of data.
        assert_eq!(Some(2), run_skip("80 00")); // Redundant code.
        assert_eq!(Some(2), run_skip("80 01"));
        assert_eq!(Some(2), run_skip("FF 00")); // Redundant (unsigned).
        assert_eq!(Some(2), run_skip("FF 7F"));
        assert_eq!(Some(1), run_skip("00 80")); // Only reads byte 0.
        assert_eq!(None, run_skip("80 80")); // Out of data.
        assert_eq!(None, run_skip("F1 88")); // Out of data.
        assert_eq!(Some(3), run_skip("80 80 00")); // Redundant code.
        assert_eq!(Some(3), run_skip("80 80 01"));
        assert_eq!(Some(3), run_skip("80 80 40"));
        assert_eq!(Some(3), run_skip("FF FF 7F"));
        assert_eq!(Some(1), run_skip("00 00 80")); // Only reads byte 0.
        assert_eq!(None, run_skip("80 80 80")); // Out of data.
        assert_eq!(None, run_skip("AB CD EF")); // Out of data.
        assert_eq!(Some(4), run_skip("80 80 80 00")); // Redundant code.
        assert_eq!(Some(4), run_skip("80 80 C0 00"));
        assert_eq!(Some(4), run_skip("80 80 80 01"));
        assert_eq!(Some(4), run_skip("80 80 80 40"));
        assert_eq!(Some(4), run_skip("FF 80 FF 00"));
        assert_eq!(Some(5), run_skip("80 80 80 80 00")); // Redundant code.
        assert_eq!(Some(5), run_skip("80 80 80 80 01"));
        assert_eq!(Some(5), run_skip("81 81 81 81 01"));
        assert_eq!(Some(5), run_skip("FF FF FF FF 07"));
        assert_eq!(Some(5), run_skip("80 80 80 80 08"));
        assert_eq!(Some(5), run_skip("FF FF FF FF 0F"));
        assert_eq!(None, run_skip("FF FF FF FF 80")); // Too long / out of data.
        assert_eq!(Some(5), run_skip("FF FF FF FF 10")); // "1" discarded.
        assert_eq!(Some(5), run_skip("80 80 80 80 20")); // "2" discarded.
        assert_eq!(Some(5), run_skip("AA AA AA AA 7A")); // "7" discarded.
        assert_eq!(None, run_skip("FF FF FF FF FF 00")); // Too long.
    }
}
