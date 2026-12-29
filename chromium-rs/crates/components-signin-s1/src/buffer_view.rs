// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/zucchini/buffer_view.h`.
//!
//! `BufferViewBase<const uint8_t>` is [`ConstBufferView`] and
//! `BufferViewBase<uint8_t>` is [`MutableBufferView`]. The C++ pointers are
//! slices: `FromRange(first, last)` takes indices into a slice, and `seek` takes
//! an offset. `begin` and `end` return the addresses of the first byte and of one
//! past the last byte.
//!
//! Each C++ `CHECK` is an `assert!`, with a `# Panics` note.

use std::ops::{Index, IndexMut};

use crate::algorithm::{align_ceil, inclusive_clamp};

/// A region of a buffer: `offset` and `size`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct BufferRegion {
    pub offset: usize,
    pub size: usize,
}

impl BufferRegion {
    /// `lo`: the first offset.
    pub const fn lo(&self) -> usize {
        self.offset
    }

    /// `hi`: the offset past the last byte. Wraps around like the C++ sum.
    pub fn hi(&self) -> usize {
        self.offset.wrapping_add(self.size)
    }

    /// `FitsIn`: whether the region is inside a container of `container_size`.
    pub fn fits_in(&self, container_size: usize) -> bool {
        self.offset <= container_size && container_size - self.offset >= self.size
    }

    /// `InclusiveClamp`: `v` limited to `[lo, hi]`.
    pub fn inclusive_clamp(&self, v: usize) -> usize {
        inclusive_clamp(v, self.lo(), self.hi())
    }
}

/// A value that can be read from and written to bytes in native byte order.
pub trait Pod: Sized {
    /// The size in bytes.
    const SIZE: usize;

    /// Reads a value from the first `SIZE` bytes of `bytes`. Shorter input
    /// gives zero bytes for the missing part.
    fn from_ne_bytes_slice(bytes: &[u8]) -> Self;

    /// The bytes of the value, in native byte order.
    fn to_ne_bytes_vec(self) -> Vec<u8>;
}

macro_rules! impl_pod {
    ($($t:ty),* $(,)?) => {
        $(
            impl Pod for $t {
                const SIZE: usize = std::mem::size_of::<$t>();

                fn from_ne_bytes_slice(bytes: &[u8]) -> Self {
                    let mut buf = [0u8; std::mem::size_of::<$t>()];
                    for (dst, src) in buf.iter_mut().zip(bytes) {
                        *dst = *src;
                    }
                    <$t>::from_ne_bytes(buf)
                }

                fn to_ne_bytes_vec(self) -> Vec<u8> {
                    self.to_ne_bytes().to_vec()
                }
            }
        )*
    };
}

impl_pod!(u8, u16, u32, u64);

/// Returns how many bytes to skip so that a view that starts at `begin` is on an
/// `alignment` boundary of `origin`, or `None` if the view is too short.
fn align_skip(begin: usize, len: usize, origin: &[u8], alignment: usize) -> Option<usize> {
    debug_assert!(alignment > 0);
    let origin_begin = origin.as_ptr() as usize;
    assert!(origin_begin <= begin, "view starts before the origin");
    assert!(
        begin + len <= origin_begin + origin.len(),
        "view ends after the origin"
    );
    let offset = begin - origin_begin;
    let skip = align_ceil(offset, alignment) - offset;
    (skip <= len).then_some(skip)
}

/// A read-only view of bytes: `ConstBufferView`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ConstBufferView<'a> {
    span: &'a [u8],
}

impl<'a> ConstBufferView<'a> {
    /// The constructor from a slice.
    pub const fn new(span: &'a [u8]) -> Self {
        ConstBufferView { span }
    }

    /// The constructor from the first `count` bytes of `data`.
    ///
    /// # Panics
    ///
    /// Panics if `count` is larger than `data`.
    pub fn with_len(data: &'a [u8], count: usize) -> Self {
        assert!(count <= data.len(), "count is larger than the data");
        ConstBufferView {
            span: data.get(..count).unwrap_or_default(),
        }
    }

    /// `FromRange`: the bytes of `data` from `first` to `last`.
    ///
    /// # Panics
    ///
    /// Panics if `first` is after `last`, or `last` is after the end of `data`.
    pub fn from_range(data: &'a [u8], first: usize, last: usize) -> Self {
        assert!(first <= last, "first is after last");
        assert!(last <= data.len(), "last is after the end of the data");
        ConstBufferView {
            span: data.get(first..last).unwrap_or_default(),
        }
    }

    /// `size`.
    pub fn size(&self) -> usize {
        self.span.len()
    }

    /// `empty`.
    pub fn empty(&self) -> bool {
        self.span.is_empty()
    }

    /// `begin`: the address of the first byte.
    pub fn begin(&self) -> *const u8 {
        self.span.as_ptr()
    }

    /// `end`: the address one past the last byte.
    pub fn end(&self) -> *const u8 {
        self.span.as_ptr().wrapping_add(self.span.len())
    }

    /// `cbegin`. Same as `begin`.
    pub fn cbegin(&self) -> *const u8 {
        self.begin()
    }

    /// `cend`. Same as `end`.
    pub fn cend(&self) -> *const u8 {
        self.end()
    }

    /// `covers`: whether `region` is inside the view.
    pub fn covers(&self, region: &BufferRegion) -> bool {
        region.fits_in(self.size())
    }

    /// `covers_array`: whether `num` elements of `elt_size` bytes, from `offset`,
    /// are inside the view.
    pub fn covers_array(&self, offset: usize, num: usize, elt_size: usize) -> bool {
        debug_assert!(elt_size > 0);
        offset <= self.size() && (self.size() - offset) / elt_size >= num
    }

    /// `operator[](BufferRegion)`: the part of the view in `region`.
    ///
    /// # Panics
    ///
    /// Panics if `region` is not inside the view.
    pub fn sub_view(&self, region: BufferRegion) -> ConstBufferView<'a> {
        assert!(region.fits_in(self.size()), "region is outside the view");
        ConstBufferView {
            span: self
                .span
                .get(region.offset..region.offset + region.size)
                .unwrap_or_default(),
        }
    }

    /// `read<T>(pos)`: the value of type `T` at `pos`, in native byte order.
    ///
    /// # Panics
    ///
    /// Panics if `T` does not fit in the view at `pos`.
    pub fn read<T: Pod>(&self, pos: usize) -> T {
        let rest = self.span.get(pos..);
        assert!(rest.is_some(), "pos is after the end of the view");
        let bytes = rest.unwrap_or_default();
        assert!(bytes.len() >= T::SIZE, "the value does not fit in the view");
        T::from_ne_bytes_slice(bytes)
    }

    /// `can_access<T>(pos)`: whether a `T` can be read at `pos`.
    pub fn can_access<T: Pod>(&self, pos: usize) -> bool {
        pos < self.size() && self.size() - pos >= T::SIZE
    }

    /// `local_region`: the whole view, from offset 0.
    pub fn local_region(&self) -> BufferRegion {
        BufferRegion {
            offset: 0,
            size: self.size(),
        }
    }

    /// `as_span`.
    pub fn as_span(&self) -> &'a [u8] {
        self.span
    }

    /// `equals`: whether the two views have the same bytes.
    pub fn equals(&self, other: &ConstBufferView<'_>) -> bool {
        self.span == other.span
    }

    /// `shrink`: keeps the first `new_size` bytes.
    ///
    /// # Panics
    ///
    /// Panics if `new_size` is larger than the view.
    pub fn shrink(&mut self, new_size: usize) {
        assert!(new_size <= self.size(), "new_size is larger than the view");
        self.span = self.span.get(..new_size).unwrap_or_default();
    }

    /// `remove_prefix`: drops the first `n` bytes.
    ///
    /// # Panics
    ///
    /// Panics if `n` is larger than the view.
    pub fn remove_prefix(&mut self, n: usize) {
        assert!(n <= self.size(), "n is larger than the view");
        self.span = self.span.get(n..).unwrap_or_default();
    }

    /// `seek`: the view starts at `offset` bytes into the view.
    ///
    /// # Panics
    ///
    /// Panics if `offset` is larger than the view.
    pub fn seek(&mut self, offset: usize) {
        self.remove_prefix(offset);
    }

    /// `AlignOn`: moves the start forward to a multiple of `alignment` relative to
    /// `origin`. Returns false, and leaves the view unchanged, if that is past
    /// the end.
    ///
    /// # Panics
    ///
    /// Panics if the view is not inside `origin`. `alignment` must not be 0.
    pub fn align_on(&mut self, origin: &ConstBufferView<'_>, alignment: usize) -> bool {
        match align_skip(
            self.span.as_ptr() as usize,
            self.span.len(),
            origin.span,
            alignment,
        ) {
            Some(skip) => {
                self.remove_prefix(skip);
                true
            }
            None => false,
        }
    }
}

impl Index<usize> for ConstBufferView<'_> {
    type Output = u8;

    /// `operator[](index)`.
    ///
    /// # Panics
    ///
    /// Panics if `index` is outside the view.
    fn index(&self, index: usize) -> &u8 {
        &self.span[index]
    }
}

/// A view of bytes that can be written to: `MutableBufferView`.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct MutableBufferView<'a> {
    span: &'a mut [u8],
}

impl<'a> MutableBufferView<'a> {
    /// The constructor from a slice.
    pub fn new(span: &'a mut [u8]) -> Self {
        MutableBufferView { span }
    }

    /// The constructor from the first `count` bytes of `data`.
    ///
    /// # Panics
    ///
    /// Panics if `count` is larger than `data`.
    pub fn with_len(data: &'a mut [u8], count: usize) -> Self {
        assert!(count <= data.len(), "count is larger than the data");
        MutableBufferView {
            span: data.get_mut(..count).unwrap_or_default(),
        }
    }

    /// `FromRange`: the bytes of `data` from `first` to `last`.
    ///
    /// # Panics
    ///
    /// Panics if `first` is after `last`, or `last` is after the end of `data`.
    pub fn from_range(data: &'a mut [u8], first: usize, last: usize) -> Self {
        assert!(first <= last, "first is after last");
        assert!(last <= data.len(), "last is after the end of the data");
        MutableBufferView {
            span: data.get_mut(first..last).unwrap_or_default(),
        }
    }

    /// `BufferViewBase(const BufferViewBase<T>&)`: a read-only view of the same bytes.
    pub fn as_const(&self) -> ConstBufferView<'_> {
        ConstBufferView::new(self.span)
    }

    /// `size`.
    pub fn size(&self) -> usize {
        self.span.len()
    }

    /// `empty`.
    pub fn empty(&self) -> bool {
        self.span.is_empty()
    }

    /// `begin`: the address of the first byte.
    pub fn begin(&self) -> *const u8 {
        self.as_const().begin()
    }

    /// `end`: the address one past the last byte.
    pub fn end(&self) -> *const u8 {
        self.as_const().end()
    }

    /// `cbegin`. Same as `begin`.
    pub fn cbegin(&self) -> *const u8 {
        self.begin()
    }

    /// `cend`. Same as `end`.
    pub fn cend(&self) -> *const u8 {
        self.end()
    }

    /// `covers`: whether `region` is inside the view.
    pub fn covers(&self, region: &BufferRegion) -> bool {
        self.as_const().covers(region)
    }

    /// `covers_array`: see [`ConstBufferView::covers_array`].
    pub fn covers_array(&self, offset: usize, num: usize, elt_size: usize) -> bool {
        self.as_const().covers_array(offset, num, elt_size)
    }

    /// `operator[](BufferRegion)`: the read-only part of the view in `region`.
    ///
    /// # Panics
    ///
    /// Panics if `region` is not inside the view.
    pub fn sub_view(&self, region: BufferRegion) -> ConstBufferView<'_> {
        self.as_const().sub_view(region)
    }

    /// `read<T>(pos)`. See [`ConstBufferView::read`].
    ///
    /// # Panics
    ///
    /// Panics if `T` does not fit in the view at `pos`.
    pub fn read<T: Pod>(&self, pos: usize) -> T {
        self.as_const().read(pos)
    }

    /// `write<T>(pos, value)`: writes `value` at `pos`, in native byte order.
    ///
    /// # Panics
    ///
    /// Panics if `T` does not fit in the view at `pos`.
    pub fn write<T: Pod>(&mut self, pos: usize, value: T) {
        let rest = self.span.get_mut(pos..);
        assert!(rest.is_some(), "pos is after the end of the view");
        let bytes = rest.unwrap_or_default();
        let value_bytes = value.to_ne_bytes_vec();
        assert!(
            bytes.len() >= value_bytes.len(),
            "the value does not fit in the view"
        );
        for (dst, src) in bytes.iter_mut().zip(value_bytes) {
            *dst = src;
        }
    }

    /// `can_access<T>(pos)`. See [`ConstBufferView::can_access`].
    pub fn can_access<T: Pod>(&self, pos: usize) -> bool {
        self.as_const().can_access::<T>(pos)
    }

    /// `local_region`: the whole view, from offset 0.
    pub fn local_region(&self) -> BufferRegion {
        self.as_const().local_region()
    }

    /// `as_span`: the bytes, read-only.
    pub fn as_span(&self) -> &[u8] {
        self.span
    }

    /// `equals`: whether the two views have the same bytes.
    pub fn equals(&self, other: &ConstBufferView<'_>) -> bool {
        self.as_const().equals(other)
    }

    /// `shrink`. See [`ConstBufferView::shrink`].
    ///
    /// # Panics
    ///
    /// Panics if `new_size` is larger than the view.
    pub fn shrink(&mut self, new_size: usize) {
        assert!(new_size <= self.size(), "new_size is larger than the view");
        let span = std::mem::take(&mut self.span);
        self.span = span.get_mut(..new_size).unwrap_or_default();
    }

    /// `remove_prefix`. See [`ConstBufferView::remove_prefix`].
    ///
    /// # Panics
    ///
    /// Panics if `n` is larger than the view.
    pub fn remove_prefix(&mut self, n: usize) {
        assert!(n <= self.size(), "n is larger than the view");
        let span = std::mem::take(&mut self.span);
        self.span = span.get_mut(n..).unwrap_or_default();
    }

    /// `seek`. See [`ConstBufferView::seek`].
    ///
    /// # Panics
    ///
    /// Panics if `offset` is larger than the view.
    pub fn seek(&mut self, offset: usize) {
        self.remove_prefix(offset);
    }

    /// `AlignOn`. See [`ConstBufferView::align_on`].
    ///
    /// # Panics
    ///
    /// Panics if the view is not inside `origin`. `alignment` must not be 0.
    pub fn align_on(&mut self, origin: &ConstBufferView<'_>, alignment: usize) -> bool {
        match align_skip(
            self.span.as_ptr() as usize,
            self.span.len(),
            origin.as_span(),
            alignment,
        ) {
            Some(skip) => {
                self.remove_prefix(skip);
                true
            }
            None => false,
        }
    }
}

impl Index<usize> for MutableBufferView<'_> {
    type Output = u8;

    /// `operator[](index)`.
    ///
    /// # Panics
    ///
    /// Panics if `index` is outside the view.
    fn index(&self, index: usize) -> &u8 {
        &self.span[index]
    }
}

impl IndexMut<usize> for MutableBufferView<'_> {
    /// `operator[](index)` for writing.
    ///
    /// # Panics
    ///
    /// Panics if `index` is outside the view.
    fn index_mut(&mut self, index: usize) -> &mut u8 {
        &mut self.span[index]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Parses bytes written as hex pairs separated by spaces.
    fn parse_hex_string(text: &str) -> Vec<u8> {
        text.split_whitespace()
            .map(|pair| u8::from_str_radix(pair, 16).unwrap_or(0))
            .collect()
    }

    fn sample_bytes() -> Vec<u8> {
        parse_hex_string("10 32 54 76 98 BA DC FE 10 00")
    }

    #[test]
    fn size() {
        let bytes = sample_bytes();
        for len in 0..=bytes.len() {
            assert_eq!(len, ConstBufferView::with_len(&bytes, len).size());
            let mut copy = bytes.clone();
            assert_eq!(len, MutableBufferView::with_len(&mut copy, len).size());
        }
    }

    #[test]
    fn empty() {
        let bytes = sample_bytes();
        // Empty view.
        assert!(ConstBufferView::with_len(&bytes, 0).empty());
        let mut copy = bytes.clone();
        assert!(MutableBufferView::with_len(&mut copy, 0).empty());
        for len in 1..=bytes.len() {
            assert!(!ConstBufferView::with_len(&bytes, len).empty());
            let mut copy = bytes.clone();
            assert!(!MutableBufferView::with_len(&mut copy, len).empty());
        }
    }

    #[test]
    fn from_range() {
        let raw_data: [u8; 10] = [0x10, 0x32, 0x54, 0x76, 0x98, 0xBA, 0xDC, 0xFE, 0x10, 0x00];
        let buffer = ConstBufferView::from_range(&raw_data, 0, raw_data.len());
        assert_eq!(sample_bytes().len(), buffer.size());
        assert_eq!(raw_data.as_ptr(), buffer.begin());
        let mut raw_copy = raw_data;
        let mutable_buffer = MutableBufferView::from_range(&mut raw_copy, 0, raw_data.len());
        assert_eq!(sample_bytes().len(), mutable_buffer.size());
    }

    #[test]
    #[should_panic]
    fn from_range_reversed_panics() {
        let raw_data: [u8; 10] = [0x10, 0x32, 0x54, 0x76, 0x98, 0xBA, 0xDC, 0xFE, 0x10, 0x00];
        let _ = ConstBufferView::from_range(&raw_data, 10, 0);
    }

    #[test]
    #[should_panic]
    fn mutable_from_range_reversed_panics() {
        let mut raw_data: [u8; 10] = [0x10, 0x32, 0x54, 0x76, 0x98, 0xBA, 0xDC, 0xFE, 0x10, 0x00];
        let _ = MutableBufferView::from_range(&mut raw_data, 1, 0);
    }

    #[test]
    fn subscript() {
        let bytes = sample_bytes();
        let view = ConstBufferView::new(&bytes);
        assert_eq!(0x10, view[0]);
        // C++ checks with static_assert that view[0] is not assignable. In Rust,
        // Index returns a shared reference, so it cannot be assigned either.
        let mut copy = bytes.clone();
        let ptr = copy.as_ptr();
        let mut mutable_view = MutableBufferView::new(&mut copy);
        assert_eq!(ptr, mutable_view.begin());
        assert_eq!(ptr, &mutable_view[0] as *const u8);
        mutable_view[0] = 42;
        assert_eq!(42, mutable_view[0]);
    }

    #[test]
    fn sub_region() {
        let bytes = sample_bytes();
        let view = ConstBufferView::new(&bytes);
        let sub_view = view.sub_view(BufferRegion { offset: 2, size: 4 });
        assert_eq!(view.begin().wrapping_add(2), sub_view.begin());
        assert_eq!(4, sub_view.size());
    }

    #[test]
    fn shrink() {
        let bytes = sample_bytes();
        let mut buffer = ConstBufferView::new(&bytes);
        buffer.shrink(bytes.len());
        assert_eq!(bytes.len(), buffer.size());
        buffer.shrink(2);
        assert_eq!(2, buffer.size());
    }

    #[test]
    #[should_panic]
    fn shrink_past_end_panics() {
        let bytes = sample_bytes();
        let mut buffer = ConstBufferView::new(&bytes);
        buffer.shrink(2);
        buffer.shrink(bytes.len());
    }

    #[test]
    fn read() {
        let bytes = sample_bytes();
        let buffer = ConstBufferView::new(&bytes);
        assert_eq!(0x10u8, buffer.read::<u8>(0));
        assert_eq!(0x54u8, buffer.read::<u8>(2));
        assert_eq!(0x3210u16, buffer.read::<u16>(0));
        assert_eq!(0x7654u16, buffer.read::<u16>(2));
        assert_eq!(0x7654_3210u32, buffer.read::<u32>(0));
        assert_eq!(0xBA98_7654u32, buffer.read::<u32>(2));
        assert_eq!(0xFEDC_BA98_7654_3210u64, buffer.read::<u64>(0));
        assert_eq!(0x00u8, buffer.read::<u8>(9));
        assert_eq!(0x0010_FEDCu32, buffer.read::<u32>(6));
    }

    #[test]
    #[should_panic]
    fn read_past_end_panics() {
        let bytes = sample_bytes();
        let buffer = ConstBufferView::new(&bytes);
        let _ = buffer.read::<u8>(10);
    }

    #[test]
    #[should_panic]
    fn read_partly_past_end_panics() {
        let bytes = sample_bytes();
        let buffer = ConstBufferView::new(&bytes);
        let _ = buffer.read::<u32>(7);
    }

    #[test]
    fn write() {
        let mut bytes = sample_bytes();
        let mut buffer = MutableBufferView::new(&mut bytes);
        buffer.write::<u32>(0, 0x0123_4567);
        buffer.write::<u32>(4, 0x89AB_CDEF);
        assert_eq!(
            parse_hex_string("67 45 23 01 EF CD AB 89 10 00"),
            buffer.as_span().to_vec()
        );
        buffer.write::<u8>(9, 0xFF);
        buffer.write::<u32>(6, 0xFFFF_FFFF);
        assert_eq!(
            parse_hex_string("67 45 23 01 EF CD FF FF FF FF"),
            buffer.as_span().to_vec()
        );
    }

    #[test]
    #[should_panic]
    fn write_past_end_panics() {
        let mut bytes = sample_bytes();
        let mut buffer = MutableBufferView::new(&mut bytes);
        buffer.write::<u8>(10, 0xFF);
    }

    #[test]
    #[should_panic]
    fn write_partly_past_end_panics() {
        let mut bytes = sample_bytes();
        let mut buffer = MutableBufferView::new(&mut bytes);
        buffer.write::<u32>(7, 0xFFFF_FFFF);
    }

    #[test]
    fn can_access() {
        let mut bytes = sample_bytes();
        let buffer = MutableBufferView::new(&mut bytes);
        assert!(buffer.can_access::<u32>(0));
        assert!(buffer.can_access::<u32>(6));
        assert!(!buffer.can_access::<u32>(7));
        assert!(!buffer.can_access::<u32>(10));
        assert!(!buffer.can_access::<u32>(0xFFFF_FFFF));
        assert!(buffer.can_access::<u8>(0));
        assert!(buffer.can_access::<u8>(7));
        assert!(buffer.can_access::<u8>(9));
        assert!(!buffer.can_access::<u8>(10));
        assert!(!buffer.can_access::<u8>(0xFFFF_FFFF));
    }

    #[test]
    fn local_region() {
        let bytes = sample_bytes();
        let view = ConstBufferView::new(&bytes);
        let region = view.local_region();
        assert_eq!(0, region.offset);
        assert_eq!(bytes.len(), region.size);
    }

    #[test]
    fn covers() {
        assert!(ConstBufferView::default().covers(&BufferRegion { offset: 0, size: 0 }));
        assert!(!ConstBufferView::default().covers(&BufferRegion { offset: 0, size: 1 }));
        let bytes = sample_bytes();
        let n = bytes.len();
        let view = ConstBufferView::new(&bytes);
        let r = |offset: usize, size: usize| BufferRegion { offset, size };
        assert!(view.covers(&r(0, 0)));
        assert!(view.covers(&r(0, 1)));
        assert!(view.covers(&r(0, n)));
        assert!(!view.covers(&r(0, n + 1)));
        assert!(!view.covers(&r(1, n)));
        assert!(view.covers(&r(n - 1, 0)));
        assert!(view.covers(&r(n - 1, 1)));
        assert!(!view.covers(&r(n - 1, 2)));
        assert!(view.covers(&r(n, 0)));
        assert!(!view.covers(&r(n, 1)));
        assert!(!view.covers(&r(n + 1, 0)));
        assert!(!view.covers(&r(n + 1, 1)));
        assert!(!view.covers(&r(1, usize::MAX)));
        assert!(!view.covers(&r(usize::MAX, 1)));
        assert!(!view.covers(&r(usize::MAX, usize::MAX)));
    }

    #[test]
    fn covers_array() {
        let bytes = sample_bytes();
        let n = bytes.len();
        let view = ConstBufferView::new(&bytes);
        for i in 1..=n {
            assert!(view.covers_array(0, 1, i));
            assert!(view.covers_array(0, i, 1));
            assert!(view.covers_array(0, i, n / i));
            assert!(view.covers_array(0, n / i, i));
            if i < n {
                assert!(view.covers_array(i, 1, n - i));
                assert!(view.covers_array(i, n - i, 1));
            }
            assert!(view.covers_array(n - (n / i) * i, 1, n / i));
        }
        assert!(view.covers_array(0, 0, n));
        assert!(view.covers_array(n - 1, 0, n));
        assert!(view.covers_array(n, 0, n));
        assert!(view.covers_array(0, 0, 0x10000));
        assert!(view.covers_array(n - 1, 0, 0x10000));
        assert!(view.covers_array(n, 0, 0x10000));
        assert!(!view.covers_array(0, 1, n + 1));
        assert!(!view.covers_array(0, 2, n));
        assert!(!view.covers_array(0, n + 11, 1));
        assert!(!view.covers_array(0, n, 2));
        assert!(!view.covers_array(1, n, 1));
        assert!(!view.covers_array(n, 1, 1));
        assert!(view.covers_array(n, 0, 1));
        assert!(!view.covers_array(0, 0x10000, 0x10000));
    }

    #[test]
    fn equals() {
        // Almost identical to `bytes`, except at 2 places.
        let bytes = sample_bytes();
        let bytes2 = parse_hex_string("10 32 54 76 98 AB CD FE 10 00");
        let view1 = ConstBufferView::new(&bytes);
        let view2 = ConstBufferView::new(&bytes2);
        let r = |offset: usize, size: usize| BufferRegion { offset, size };
        assert!(view1.equals(&view1));
        assert!(view2.equals(&view2));
        assert!(!view1.equals(&view2));
        assert!(!view2.equals(&view1));
        assert!(view1.sub_view(r(0, 0)).equals(&view2.sub_view(r(0, 0))));
        assert!(view1.sub_view(r(0, 0)).equals(&view2.sub_view(r(5, 0))));
        assert!(view1.sub_view(r(0, 5)).equals(&view2.sub_view(r(0, 5))));
        assert!(!view1.sub_view(r(0, 6)).equals(&view2.sub_view(r(0, 6))));
        assert!(!view1.sub_view(r(0, 7)).equals(&view1.sub_view(r(0, 6))));
        assert!(view1.sub_view(r(5, 3)).equals(&view1.sub_view(r(5, 3))));
        assert!(!view1.sub_view(r(5, 1)).equals(&view1.sub_view(r(5, 3))));
        assert!(view2.sub_view(r(0, 1)).equals(&view2.sub_view(r(8, 1))));
        assert!(!view2.sub_view(r(1, 1)).equals(&view2.sub_view(r(8, 1))));
    }

    #[test]
    fn align_on() {
        let bytes = sample_bytes();
        let image = ConstBufferView::new(&bytes);
        let mut view = image;
        assert_eq!(10, view.size());
        let get_pos = |view: &ConstBufferView| -> usize {
            (view.begin() as usize) - (image.begin() as usize)
        };
        assert_eq!(0, get_pos(&view));
        view.remove_prefix(1);
        assert_eq!(1, get_pos(&view));
        view.remove_prefix(4);
        assert_eq!(5, get_pos(&view));
        // Align.
        assert!(view.align_on(&image, 1)); // Trivial case.
        assert_eq!(5, get_pos(&view));
        assert!(view.align_on(&image, 2));
        assert_eq!(6, get_pos(&view));
        assert!(view.align_on(&image, 2));
        assert_eq!(6, get_pos(&view));
        assert!(view.align_on(&image, 4));
        assert_eq!(8, get_pos(&view));
        assert!(view.align_on(&image, 2));
        assert_eq!(8, get_pos(&view));
        view.remove_prefix(1);
        assert_eq!(9, get_pos(&view));
        // Pos is at 9, align to 4 would yield 12, but size is 10, so this fails.
        assert!(!view.align_on(&image, 4));
        assert_eq!(9, get_pos(&view));
        assert!(view.align_on(&image, 2));
        assert_eq!(10, get_pos(&view));
    }
}
