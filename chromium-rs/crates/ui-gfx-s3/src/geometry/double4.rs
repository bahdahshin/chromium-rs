// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/gfx/geometry/double4.h`.
//!
//! The C++ header uses the GCC and Clang vector extensions. Here a vector of
//! four lanes is a plain array, and the functions work on the lanes in order,
//! as the vector code does.

/// `gfx::Double4`: four doubles.
pub type Double4 = [f64; 4];

/// `gfx::Float4`: four floats.
pub type Float4 = [f32; 4];

/// `gfx::DoubleBoolean4`: four lanes of 64-bit masks, as a comparison of two
/// `Double4` gives. A lane is all ones when the comparison is true.
pub type DoubleBoolean4 = [i64; 4];

/// `gfx::FloatBoolean4`: four lanes of 32-bit masks.
pub type FloatBoolean4 = [i32; 4];

/// `gfx::Sum`: the sum of the four lanes, added in order.
pub fn sum(v: Double4) -> f64 {
    v[0] + v[1] + v[2] + v[3]
}

/// `gfx::LoadDouble4`: copies four values into a vector.
pub fn load_double4(s: &[f64; 4]) -> Double4 {
    *s
}

/// `gfx::StoreDouble4`: copies the four lanes of `v` into `d`.
pub fn store_double4(v: Double4, d: &mut [f64; 4]) {
    *d = v;
}

/// `gfx::AllTrue` for a `DoubleBoolean4`: the lanes are all ones when every
/// comparison was true, so the result is the bitwise and of the lanes.
pub fn all_true_double(b4: DoubleBoolean4) -> i64 {
    b4[0] & b4[1] & b4[2] & b4[3]
}

/// `gfx::AllTrue` for a `FloatBoolean4`.
pub fn all_true_float(b4: FloatBoolean4) -> i32 {
    b4[0] & b4[1] & b4[2] & b4[3]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sum_adds_the_lanes() {
        assert_eq!(sum([1.0, 2.0, 3.0, 4.5]), 10.5);
    }

    #[test]
    fn load_and_store_copy_the_lanes() {
        let source = [1.0, -2.0, 0.5, 8.0];
        let v = load_double4(&source);
        let mut out = [0.0; 4];
        store_double4(v, &mut out);
        assert_eq!(out, source);
    }

    #[test]
    fn all_true_needs_every_lane() {
        assert_eq!(all_true_double([-1, -1, -1, -1]), -1);
        assert_eq!(all_true_double([-1, -1, 0, -1]), 0);
        assert_eq!(all_true_float([-1, -1, -1, -1]), -1);
        assert_eq!(all_true_float([-1, 0, -1, -1]), 0);
    }
}
