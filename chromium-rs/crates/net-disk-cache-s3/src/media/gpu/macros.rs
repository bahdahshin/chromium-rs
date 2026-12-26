// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/gpu/macros.h`: the copies of arrays. The `DVLOG_IF` and
//! `DLOG_IF` logging macros are not ported.

/// `SafeArrayMemcpy(to, from)` for arrays of `T`. The C++ overloads for a C array
/// and a `std::array` are one function here, since a Rust array is both.
pub fn safe_array_memcpy<T: Copy, const N: usize>(to: &mut [T; N], from: &[T; N]) {
    to.copy_from_slice(from);
}

/// `SafeArrayMemcpy(to, from)` for two-dimensional arrays of `T`.
pub fn safe_array_memcpy_2d<T: Copy, const N: usize, const M: usize>(
    to: &mut [[T; M]; N],
    from: &[[T; M]; N],
) {
    for (row_to, row_from) in to.iter_mut().zip(from.iter()) {
        row_to.copy_from_slice(row_from);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_arrays() {
        let from = [1, 2, 3];
        let mut to = [0; 3];
        safe_array_memcpy(&mut to, &from);
        assert_eq!(to, from);

        let from2 = [[1u8, 2], [3, 4], [5, 6]];
        let mut to2 = [[0u8; 2]; 3];
        safe_array_memcpy_2d(&mut to2, &from2);
        assert_eq!(to2, from2);
    }
}
