// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/client/transfer_buffer_cmd_copy_helpers.h`: helpers that
//! copy several arrays of different types into a transfer buffer, in as many
//! pieces as the buffer needs, and run a callback for each piece.
//!
//! The C++ takes a variadic list of types. Here the list is a slice of
//! [`Layout`]s, which [`layouts!`] writes from the types, and the arrays are
//! [`CopyArray`]s, which [`Array`] makes from slices. The C++ `CheckedNumeric`
//! results are `Option`s, where `None` is the invalid value.

use crate::transfer_buffer::{Element, ScopedTransferBufferPtr};

/// The size and alignment of one element type. It is what the C++ template
/// reads from `sizeof(T)` and `alignof(T)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    /// `sizeof(T)`.
    pub size: usize,
    /// `alignof(T)`, which is a power of two.
    pub align: usize,
}

/// The [`Layout`] of an element type.
pub const fn layout_of<T: Element>() -> Layout {
    Layout {
        size: T::SIZE,
        align: T::ALIGN,
    }
}

/// `layouts![T1, T2, ...]`: an array of the [`Layout`]s of the types, which is
/// the variadic list `Ts...` of the C++ templates.
#[macro_export]
macro_rules! layouts {
    ($($ty:ty),+ $(,)?) => {
        [$($crate::transfer_buffer_cmd_copy_helpers::layout_of::<$ty>()),+]
    };
}

/// One array of the variadic `Ts*... arrays` of the C++ templates.
pub trait CopyArray {
    /// The layout of the elements.
    fn layout(&self) -> Layout;
    /// The bytes of `count` elements, from element `start`, in native byte
    /// order. The array must have `start + count` elements.
    fn bytes(&self, start: usize, count: usize) -> Vec<u8>;
}

/// A slice of elements, as a [`CopyArray`].
pub struct Array<'a, T: Element>(pub &'a [T]);

impl<T: Element> CopyArray for Array<'_, T> {
    fn layout(&self) -> Layout {
        layout_of::<T>()
    }

    fn bytes(&self, start: usize, count: usize) -> Vec<u8> {
        let mut out = Vec::with_capacity(count * T::SIZE);
        let end = (start + count).min(self.0.len());
        for element in &self.0[start.min(end)..end] {
            element.push_ne_bytes(&mut out);
        }
        out
    }
}

/// The part of a transfer buffer block that the copy helpers use.
pub trait TransferBufferLike {
    /// `valid()`.
    fn valid(&self) -> bool;
    /// `size()`.
    fn size(&self) -> u32;
    /// `Reset(new_size)`.
    fn reset(&mut self, new_size: u32);
    /// `Release()`.
    fn release(&mut self);
    /// Writes `bytes` at `offset` in the block. Returns false if they do not
    /// fit.
    fn write_bytes(&mut self, offset: u32, bytes: &[u8]) -> bool;
    /// Reads `len` bytes at `offset` in the block.
    fn read_bytes(&self, offset: u32, len: u32) -> Option<Vec<u8>>;
}

impl TransferBufferLike for ScopedTransferBufferPtr {
    fn valid(&self) -> bool {
        ScopedTransferBufferPtr::valid(self)
    }

    fn size(&self) -> u32 {
        ScopedTransferBufferPtr::size(self)
    }

    fn reset(&mut self, new_size: u32) {
        ScopedTransferBufferPtr::reset(self, new_size);
    }

    fn release(&mut self) {
        ScopedTransferBufferPtr::release(self);
    }

    fn write_bytes(&mut self, offset: u32, bytes: &[u8]) -> bool {
        ScopedTransferBufferPtr::write_bytes(self, offset, bytes)
    }

    fn read_bytes(&self, offset: u32, len: u32) -> Option<Vec<u8>> {
        ScopedTransferBufferPtr::read_bytes(self, offset, len)
    }
}

/// `CheckedSizeOfPackedTypes<T, Ts...>()`: the sum of the sizes, which is
/// `None` if it does not fit in `T`, here `u32`.
pub fn checked_size_of_packed_types(layouts: &[Layout]) -> Option<u32> {
    debug_assert!(!layouts.is_empty(), "at least one type is required");
    let mut total: u32 = 0;
    for layout in layouts {
        let size = u32::try_from(layout.size).ok()?;
        total = total.checked_add(size)?;
    }
    Some(total)
}

/// `SizeOfPackedTypes<T, Ts...>()`.
///
/// # Panics
///
/// Panics if the sum does not fit in `u32`. The C++ checks this at compile time.
pub fn size_of_packed_types(layouts: &[Layout]) -> u32 {
    let total = checked_size_of_packed_types(layouts);
    assert!(total.is_some(), "the packed size does not fit in 32 bits");
    total.unwrap_or(0)
}

/// `ComputeCheckedCombinedCopySize<Ts...>(count)`: the size of `count` elements
/// of each type, each one aligned, or `None` when it does not fit in `u32`.
pub fn compute_checked_combined_copy_size(count: u32, layouts: &[Layout]) -> Option<u32> {
    let mut combined: Option<u128> = Some(0);
    for layout in layouts {
        debug_assert!(layout.align.is_power_of_two());
        let align = layout.align as u128;
        let current = combined?;
        // `(combined + alignment - 1) & ~(alignment - 1)`, which must fit in u32.
        let aligned = (current + align - 1) & !(align - 1);
        if aligned > u128::from(u32::MAX) {
            return None;
        }
        let sum = aligned + u128::from(count) * layout.size as u128;
        if sum > u128::from(u32::MAX) {
            return None;
        }
        combined = Some(sum);
    }
    combined.and_then(|value| u32::try_from(value).ok())
}

/// `ComputeCombinedCopySize<Ts...>(count)`: the same as
/// [`compute_checked_combined_copy_size`], but `u32::MAX` when it does not fit.
pub fn compute_combined_copy_size(count: u32, layouts: &[Layout]) -> u32 {
    compute_checked_combined_copy_size(count, layouts).unwrap_or(u32::MAX)
}

/// `ComputeMaxCopyCount<Ts...>(buffer_size)`: the largest number of elements
/// of each type that fit in a buffer of `buffer_size` bytes, with the padding.
pub fn compute_max_copy_count(buffer_size: u32, layouts: &[Layout]) -> u32 {
    // Start with the elements packed tightly, and decrease the count until the
    // aligned copies fit.
    let elements_size = size_of_packed_types(layouts);
    let mut copy_count = buffer_size / elements_size;
    while copy_count > 0 {
        let combined = compute_checked_combined_copy_size(copy_count, layouts);
        if combined.is_some_and(|combined| combined <= buffer_size) {
            break;
        }
        copy_count -= 1;
    }
    copy_count
}

/// `CopyArraysToBuffer(count, offset_count, buffer, arrays...)`: copies `count`
/// elements of each array, from element `offset_count`, into the buffer at
/// aligned offsets. It returns the byte offset of each array.
///
/// # Panics
///
/// Panics in debug builds when the arrays do not hold `offset_count + count`
/// elements, and when the offsets do not fit in 32 bits. The C++ CHECKs the
/// latter.
pub fn copy_arrays_to_buffer<B: TransferBufferLike>(
    count: u32,
    offset_count: u32,
    buffer: &mut B,
    arrays: &[&dyn CopyArray],
) -> Vec<u32> {
    debug_assert!(count > 0, "count must be positive");
    debug_assert!(!arrays.is_empty(), "at least one array is required");

    // The length of each copy, in bytes.
    let copy_lengths: Vec<usize> = arrays
        .iter()
        .map(|array| (count as usize) * array.layout().size)
        .collect();

    // The offset of the destination of each copy. The running total is `None`
    // once it no longer fits in 32 bits.
    let mut byte_offsets = vec![0u32; arrays.len()];
    let mut checked_byte_offset = u32::try_from(copy_lengths[0]).ok();
    for index in 1..arrays.len() {
        let align = arrays[index].layout().align as u64;
        debug_assert!(align.is_power_of_two());
        let aligned = checked_byte_offset.and_then(|current| {
            let aligned = (u64::from(current) + align - 1) & !(align - 1);
            u32::try_from(aligned).ok()
        });
        assert!(aligned.is_some(), "the byte offset does not fit in 32 bits");
        let aligned = aligned.unwrap_or(0);
        byte_offsets[index] = aligned;
        checked_byte_offset = u32::try_from(copy_lengths[index])
            .ok()
            .and_then(|length| aligned.checked_add(length));
    }

    for (index, array) in arrays.iter().enumerate() {
        let bytes = array.bytes(offset_count as usize, count as usize);
        debug_assert_eq!(bytes.len(), copy_lengths[index]);
        let written = buffer.write_bytes(byte_offsets[index], &bytes);
        debug_assert!(written, "the copy does not fit in the buffer");
    }
    byte_offsets
}

/// `internal::TransferArraysAndExecute`: copies `count` elements of each array
/// into the buffer, in as many pieces as needed. For each piece it calls `f`
/// with the buffer, the byte offsets of the arrays, the element offset and the
/// number of elements of the piece, and then releases the buffer.
///
/// Returns false if the buffer could not hold even one element.
pub fn transfer_arrays_and_execute<B, F>(
    count: u32,
    buffer: &mut B,
    arrays: &[&dyn CopyArray],
    mut f: F,
) -> bool
where
    B: TransferBufferLike,
    F: FnMut(&B, &[u32], u32, u32),
{
    let layouts: Vec<Layout> = arrays.iter().map(|array| array.layout()).collect();
    debug_assert!(!layouts.is_empty(), "at least one array is required");

    let mut offset_count: u32 = 0;
    let mut count = count;
    while count > 0 {
        let desired_size = compute_combined_copy_size(count, &layouts);
        let mut copy_count = compute_max_copy_count(buffer.size(), &layouts);
        if !buffer.valid() || copy_count == 0 {
            // Reset the buffer to the desired size.
            buffer.reset(desired_size);
            if !buffer.valid() {
                return false;
            }
            // The buffer may be smaller than the desired size, so the number of
            // elements is computed again.
            copy_count = compute_max_copy_count(buffer.size(), &layouts);
            if copy_count == 0 {
                return false;
            }
        }

        let byte_offsets = copy_arrays_to_buffer(copy_count, offset_count, buffer, arrays);
        f(buffer, &byte_offsets, offset_count, copy_count);
        buffer.release();

        offset_count += copy_count;
        count -= copy_count;
    }
    true
}

/// `gpu::TransferArraysAndExecute` for a [`ScopedTransferBufferPtr`].
pub fn transfer_arrays_and_execute_scoped<F>(
    count: u32,
    buffer: &mut ScopedTransferBufferPtr,
    arrays: &[&dyn CopyArray],
    f: F,
) -> bool
where
    F: FnMut(&ScopedTransferBufferPtr, &[u32], u32, u32),
{
    transfer_arrays_and_execute(count, buffer, arrays, f)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A transfer buffer block that is held in a vector, as in the C++ test.
    struct FakeBlock {
        valid: bool,
        max_size: u32,
        buffer: Vec<u8>,
    }

    impl FakeBlock {
        fn new(max_size: u32) -> Self {
            Self {
                valid: false,
                max_size,
                buffer: Vec::new(),
            }
        }
    }

    impl TransferBufferLike for FakeBlock {
        fn valid(&self) -> bool {
            self.valid
        }

        fn size(&self) -> u32 {
            self.buffer.len() as u32
        }

        fn reset(&mut self, size: u32) {
            self.buffer = vec![0; size.min(self.max_size) as usize];
            self.valid = true;
        }

        fn release(&mut self) {
            self.buffer.clear();
        }

        fn write_bytes(&mut self, offset: u32, bytes: &[u8]) -> bool {
            let start = offset as usize;
            let Some(end) = start.checked_add(bytes.len()) else {
                return false;
            };
            if end > self.buffer.len() {
                return false;
            }
            self.buffer[start..end].copy_from_slice(bytes);
            true
        }

        fn read_bytes(&self, offset: u32, len: u32) -> Option<Vec<u8>> {
            let start = offset as usize;
            let end = start.checked_add(len as usize)?;
            self.buffer.get(start..end).map(<[u8]>::to_vec)
        }
    }

    /// The expected arrays of `TransferBufferCmdCopyHelpersTest`: the values
    /// count up through the four arrays.
    struct ExpectedBuffers {
        a: Vec<i8>,
        b: Vec<i16>,
        c: Vec<f32>,
        d: Vec<usize>,
    }

    impl ExpectedBuffers {
        fn new(count: u32) -> Self {
            let mut j: u32 = 0;
            let a = (0..count)
                .map(|_| {
                    let value = j as u8 as i8;
                    j += 1;
                    value
                })
                .collect();
            let b = (0..count)
                .map(|_| {
                    let value = j as u16 as i16;
                    j += 1;
                    value
                })
                .collect();
            let c = (0..count)
                .map(|_| {
                    let value = j as f32;
                    j += 1;
                    value
                })
                .collect();
            let d = (0..count)
                .map(|_| {
                    let value = j as usize;
                    j += 1;
                    value
                })
                .collect();
            Self { a, b, c, d }
        }
    }

    /// `ExpectEqualCopy`: the bytes of the buffer at `transfer_offset` match the
    /// elements of `expected`, from `element_offset`, for `count` elements.
    fn expect_equal_copy<T: Element>(
        block: &FakeBlock,
        transfer_offset: u32,
        expected: &[T],
        element_offset: usize,
        count: usize,
    ) {
        let mut expected_bytes = Vec::new();
        for element in &expected[element_offset..element_offset + count] {
            element.push_ne_bytes(&mut expected_bytes);
        }
        let actual = block
            .read_bytes(transfer_offset, expected_bytes.len() as u32)
            .expect("the copy is in the buffer");
        assert_eq!(actual, expected_bytes);
    }

    fn check_transfer_arrays_and_execute(buffer_size: u32, count: u32) {
        let mut block = FakeBlock::new(buffer_size);
        let expected = ExpectedBuffers::new(count);
        let arrays: [&dyn CopyArray; 4] = [
            &Array(&expected.a),
            &Array(&expected.b),
            &Array(&expected.c),
            &Array(&expected.d),
        ];
        let ok = transfer_arrays_and_execute(
            count,
            &mut block,
            &arrays,
            |block, offsets, copy_offset, copy_count| {
                expect_equal_copy(
                    block,
                    offsets[0],
                    &expected.a,
                    copy_offset as usize,
                    copy_count as usize,
                );
                expect_equal_copy(
                    block,
                    offsets[1],
                    &expected.b,
                    copy_offset as usize,
                    copy_count as usize,
                );
                expect_equal_copy(
                    block,
                    offsets[2],
                    &expected.c,
                    copy_offset as usize,
                    copy_count as usize,
                );
                expect_equal_copy(
                    block,
                    offsets[3],
                    &expected.d,
                    copy_offset as usize,
                    copy_count as usize,
                );
            },
        );
        assert!(ok);
    }

    fn big_struct_layout() -> Layout {
        Layout {
            size: u32::MAX as usize,
            align: 1,
        }
    }

    #[test]
    fn checked_size_of_types() {
        assert_eq!(size_of_packed_types(&layouts![u32, i8]), 4 + 1);
        assert_eq!(size_of_packed_types(&layouts![u8]), 1);
        assert_eq!(size_of_packed_types(&layouts![u32, i32]), 8);
        assert_eq!(size_of_packed_types(&layouts![u32, f32, i32]), 12);
        assert_eq!(size_of_packed_types(&[big_struct_layout()]), u32::MAX);
    }

    #[test]
    fn compute_combined_copy_size_aligned() {
        assert_eq!(
            compute_combined_copy_size(4, &layouts![i8, i32, f32]),
            4 + 4 * 4 + 4 * 4
        );
        assert_eq!(
            compute_combined_copy_size(3, &layouts![f32, i32, i8]),
            3 * 4 + 3 * 4 + 3
        );
        assert_eq!(
            compute_combined_copy_size(1, &[big_struct_layout()]),
            u32::MAX
        );
    }

    #[test]
    fn compute_combined_copy_size_unaligned() {
        assert_eq!(
            compute_combined_copy_size(3, &layouts![i8, i32, f32]),
            4 + 3 * 4 + 3 * 4
        );
        assert_eq!(
            compute_combined_copy_size(5, &layouts![i8, i32, f32]),
            8 + 5 * 4 + 5 * 4
        );
    }

    #[test]
    fn compute_combined_copy_size_overflow() {
        assert_eq!(
            compute_combined_copy_size(1, &[big_struct_layout(), Layout { size: 2, align: 2 }]),
            u32::MAX
        );
        assert_eq!(
            compute_combined_copy_size(1, &[Layout { size: 2, align: 2 }, big_struct_layout()]),
            u32::MAX
        );
        assert_eq!(
            compute_combined_copy_size(u32::MAX / 4 + 1, &layouts![f32]),
            u32::MAX
        );
        assert_eq!(
            compute_combined_copy_size(2, &[big_struct_layout(), big_struct_layout()]),
            u32::MAX
        );
    }

    #[test]
    fn compute_max_copy_count_aligned() {
        assert_eq!(compute_max_copy_count(u32::MAX, &[big_struct_layout()]), 1);
        assert_eq!(compute_max_copy_count(64, &layouts![i32, f32]), 8);
        assert_eq!(compute_max_copy_count(64, &layouts![i8]), 64);
        assert_eq!(compute_max_copy_count(64, &layouts![i16, i8, i8]), 16);
    }

    #[test]
    fn compute_max_copy_count_unaligned() {
        assert_eq!(compute_max_copy_count(64, &layouts![i8, i32, f32]), 7);
        assert_eq!(compute_max_copy_count(64, &layouts![i8, i16, i32]), 9);
    }

    #[test]
    fn compute_max_copy_count_zero() {
        assert_eq!(compute_max_copy_count(0, &layouts![i8]), 0);
        assert_eq!(compute_max_copy_count(0, &layouts![i32, f32]), 0);
        assert_eq!(compute_max_copy_count(0, &[big_struct_layout()]), 0);
    }

    #[test]
    fn compute_max_copy_count_overflow() {
        assert_eq!(
            compute_max_copy_count(size_of_packed_types(&layouts![i8, f32]), &layouts![i8, f32]),
            0
        );
        assert_eq!(
            compute_max_copy_count(
                size_of_packed_types(&layouts![i16, f32]),
                &layouts![i16, f32]
            ),
            0
        );
        assert_eq!(
            compute_max_copy_count(
                size_of_packed_types(&layouts![i8, usize]),
                &layouts![i8, usize]
            ),
            0
        );
        assert_eq!(
            compute_max_copy_count(
                size_of_packed_types(&layouts![i16, usize]),
                &layouts![i16, usize]
            ),
            0
        );
    }

    #[test]
    fn transfer_arrays_and_execute_test() {
        // Aligned: one element, then as many as fit, in a 256 byte buffer.
        check_transfer_arrays_and_execute(256, 1);
        check_transfer_arrays_and_execute(
            256,
            compute_max_copy_count(256, &layouts![i8, i16, f32, usize]),
        );
        // Unaligned: the same in a 257 byte buffer.
        check_transfer_arrays_and_execute(257, 1);
        check_transfer_arrays_and_execute(
            257,
            compute_max_copy_count(257, &layouts![i8, i16, f32, usize]),
        );
        // Large: one element in a buffer of UINT32_MAX bytes. The block only
        // allocates what the elements need.
        check_transfer_arrays_and_execute(u32::MAX, 1);
        check_transfer_arrays_and_execute(
            u32::MAX,
            compute_max_copy_count(256, &layouts![i8, i16, f32, usize]),
        );
    }

    #[test]
    fn transfer_arrays_and_execute_overflow() {
        let max_4096 = compute_max_copy_count(4096, &layouts![i8, i16, f32, usize]);
        let max_4097 = compute_max_copy_count(4097, &layouts![i8, i16, f32, usize]);
        // Aligned transfers, in several pieces.
        check_transfer_arrays_and_execute(256, 256);
        check_transfer_arrays_and_execute(256, 512);
        check_transfer_arrays_and_execute(4096, 64 * max_4096);
        // Unaligned transfers, in several pieces.
        check_transfer_arrays_and_execute(257, 256);
        check_transfer_arrays_and_execute(253, 513);
        check_transfer_arrays_and_execute(4097, max_4097);
    }
}
