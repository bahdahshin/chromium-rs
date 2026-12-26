// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/common/common_cmd_format.h`.
//!
//! The C++ types are laid out in shared memory and read through pointers. Here
//! the header fields are plain values, and the data that follows the header is
//! passed in as a byte slice. The layouts keep the C++ sizes and offsets.

use std::marker::PhantomData;
use std::mem::size_of;

/// `gpu::SizedResult<T>`: a 4-byte size in bytes, followed by the results.
/// The data follows the header in memory and is passed in as a slice.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SizedResult<T> {
    /// Size of the data in bytes.
    pub size: u32,
    /// Only here to get the offset of the data, as in C++.
    pub data: i32,
    _type: PhantomData<T>,
}

impl<T> Default for SizedResult<T> {
    fn default() -> Self {
        Self {
            size: 0,
            data: 0,
            _type: PhantomData,
        }
    }
}

impl<T> SizedResult<T> {
    /// Size of the header in bytes, which is where the data starts.
    pub const HEADER_SIZE: usize = size_of::<u32>();

    /// `SizedResult<T>::GetData()`: the data bytes that follow the header in
    /// `buffer`, which starts with this header. Returns the bytes up to `size`,
    /// or the empty slice if `buffer` is too short.
    pub fn get_data<'a>(&self, buffer: &'a [u8]) -> &'a [u8] {
        let size = self.size as usize;
        buffer
            .get(Self::HEADER_SIZE..)
            .and_then(|data| data.get(..size))
            .unwrap_or(&[])
    }

    /// `SizedResult<T>::ComputeSize(num_results)`: the size in bytes of the
    /// header and `num_results` elements. `None` on overflow, like the
    /// invalid `CheckedNumeric` of C++.
    pub fn compute_size(num_results: u32) -> Option<u32> {
        let elements = num_results.checked_mul(size_of::<T>() as u32)?;
        elements.checked_add(size_of::<u32>() as u32)
    }

    /// `SizedResult<T>::ComputeMaxResults(size_of_buffer)`: the number of
    /// elements that fit after the header. 0 if the buffer is too small, or if
    /// its size does not fit in 32 bits.
    pub fn compute_max_results(size_of_buffer: usize) -> u32 {
        if size_of_buffer < size_of::<u32>() {
            return 0;
        }
        match u32::try_from(size_of_buffer) {
            Ok(size) => (size - size_of::<u32>() as u32) / size_of::<T>() as u32,
            Err(_) => 0,
        }
    }

    /// `SetNumResults(num_results)`: sets the size for `num_results` elements.
    ///
    /// # Panics
    /// If the size does not fit in 32 bits, like `ValueOrDie()` in C++.
    pub fn set_num_results(&mut self, num_results: u32) {
        match num_results.checked_mul(size_of::<T>() as u32) {
            Some(bytes) => self.size = bytes,
            None => panic!("SizedResult::set_num_results: size overflows u32"),
        }
    }

    /// `GetNumResults()`: the number of elements in the result.
    ///
    /// # Panics
    /// If the number does not fit in an `i32`, like `ValueOrDie<int32_t>()`.
    pub fn get_num_results(&self) -> i32 {
        let count = self.size / size_of::<T>() as u32;
        match i32::try_from(count) {
            Ok(count) => count,
            Err(_) => panic!("SizedResult::get_num_results: count overflows i32"),
        }
    }

    /// `CopyResult(dst)`: copies `size` bytes of data, read from `data`, into
    /// `dst`. Copies nothing if either slice is shorter than `size`.
    pub fn copy_result(&self, data: &[u8], dst: &mut [u8]) {
        let size = self.size as usize;
        if let (Some(src), Some(out)) = (data.get(..size), dst.get_mut(..size)) {
            out.copy_from_slice(src);
        }
    }
}

/// `gpu::QuerySync`: the shared memory of a query. Packed like the C++ struct,
/// so that `result` is at offset 4 and the size is 12.
#[repr(C, packed(4))]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct QuerySync {
    pub process_count: i32,
    pub result: u64,
}

impl QuerySync {
    /// `QuerySync::Reset()`.
    pub fn reset(&mut self) {
        self.process_count = 0;
        self.result = 0;
    }
}

const _: () = assert!(size_of::<QuerySync>() == 12);
const _: () = assert!(size_of::<SizedResult<i8>>() == 8);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_match_cpp() {
        assert_eq!(size_of::<SizedResult<i8>>(), 8);
        assert_eq!(size_of::<QuerySync>(), 12);
    }

    #[test]
    fn compute_size_and_max_results() {
        assert_eq!(SizedResult::<u32>::compute_size(3), Some(16));
        assert_eq!(SizedResult::<u32>::compute_size(u32::MAX), None);
        assert_eq!(SizedResult::<u32>::compute_max_results(0), 0);
        assert_eq!(SizedResult::<u32>::compute_max_results(3), 0);
        assert_eq!(SizedResult::<u32>::compute_max_results(4), 0);
        assert_eq!(SizedResult::<u32>::compute_max_results(16), 3);
        assert_eq!(SizedResult::<u32>::compute_max_results(usize::MAX), 0);
    }

    #[test]
    fn set_and_get_num_results() {
        let mut result = SizedResult::<u16>::default();
        result.set_num_results(5);
        assert_eq!(result.size, 10);
        assert_eq!(result.get_num_results(), 5);
    }

    #[test]
    fn get_data_and_copy_result() {
        let mut result = SizedResult::<u8>::default();
        result.set_num_results(3);
        let buffer = [3u8, 0, 0, 0, 7, 8, 9, 10];
        assert_eq!(result.get_data(&buffer), &[7, 8, 9]);
        assert_eq!(result.get_data(&buffer[..5]), &[] as &[u8]);
        let mut dst = [0u8; 3];
        result.copy_result(&buffer[4..], &mut dst);
        assert_eq!(dst, [7, 8, 9]);
    }

    #[test]
    fn query_sync_reset() {
        let mut sync = QuerySync {
            process_count: 4,
            result: 9,
        };
        sync.reset();
        assert_eq!(sync, QuerySync::default());
    }
}
