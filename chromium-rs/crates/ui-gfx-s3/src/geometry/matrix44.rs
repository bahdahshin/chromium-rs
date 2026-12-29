// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the inline members of `ui/gfx/geometry/matrix44.h`.
//!
//! The header has no `.cc` file of its own. Its out-of-line methods are defined
//! in `matrix44.cc`, which is ported as the
//! [`crate::geometry::matrix44_ext::Matrix44Ext`] trait.
//!
//! The matrix is stored by columns, as in the C++ code: `matrix[col][row]`.

use crate::geometry::double4::Double4;

/// `gfx::Matrix44`: a 4x4 matrix of doubles, stored by columns.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Matrix44 {
    matrix: [[f64; 4]; 4],
}

impl Default for Matrix44 {
    /// The identity matrix.
    fn default() -> Self {
        Self {
            matrix: [
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
        }
    }
}

impl Matrix44 {
    /// The C++ constructor leaves the values undefined. This port sets them to
    /// zero, so that they are defined.
    pub fn new_uninitialized() -> Self {
        Self {
            matrix: [[0.0; 4]; 4],
        }
    }

    /// Creates a matrix from its 16 values, in the order of the C++ parameters:
    /// the first column is `r0c0, r1c0, r2c0, r3c0`.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        r0c0: f64,
        r1c0: f64,
        r2c0: f64,
        r3c0: f64,
        r0c1: f64,
        r1c1: f64,
        r2c1: f64,
        r3c1: f64,
        r0c2: f64,
        r1c2: f64,
        r2c2: f64,
        r3c2: f64,
        r0c3: f64,
        r1c3: f64,
        r2c3: f64,
        r3c3: f64,
    ) -> Self {
        Self {
            matrix: [
                [r0c0, r1c0, r2c0, r3c0],
                [r0c1, r1c1, r2c1, r3c1],
                [r0c2, r1c2, r2c2, r3c2],
                [r0c3, r1c3, r2c3, r3c3],
            ],
        }
    }

    pub fn is_identity(&self) -> bool {
        *self == Self::default()
    }

    pub fn is_identity_or_translation(&self) -> bool {
        self.col(0) == [1.0, 0.0, 0.0, 0.0]
            && self.col(1) == [0.0, 1.0, 0.0, 0.0]
            && self.col(2) == [0.0, 0.0, 1.0, 0.0]
            && self.matrix[3][3] == 1.0
    }

    pub fn is_scale_or_translation(&self) -> bool {
        let m = &self.matrix;
        [m[0][1], m[0][2], m[0][3], m[1][0]] == [0.0; 4]
            && [m[1][2], m[1][3], m[2][0], m[2][1]] == [0.0; 4]
            && m[2][3] == 0.0
            && m[3][3] == 1.0
    }

    pub fn is_scale(&self) -> bool {
        self.is_scale_or_translation() && self.col(3) == [0.0, 0.0, 0.0, 1.0]
    }

    pub fn is_flat(&self) -> bool {
        let m = &self.matrix;
        self.col(2) == [0.0, 0.0, 1.0, 0.0] && [m[0][2], m[1][2], 0.0, m[3][2]] == [0.0; 4]
    }

    pub fn has_perspective(&self) -> bool {
        let m = &self.matrix;
        [m[0][3], m[1][3], m[2][3], m[3][3]] != [0.0, 0.0, 0.0, 1.0]
    }

    pub fn is_2d_transform(&self) -> bool {
        self.is_flat() && !self.has_perspective()
    }

    /// The value in `row` and `col`. The C++ code does not check the indices.
    /// This port returns `None` when they are out of range.
    pub fn rc(&self, row: usize, col: usize) -> Option<f64> {
        self.matrix.get(col)?.get(row).copied()
    }

    /// Sets the value in `row` and `col`. Returns false, and changes nothing,
    /// when the indices are out of range.
    pub fn set_rc(&mut self, row: usize, col: usize, value: f64) -> bool {
        match self.matrix.get_mut(col).and_then(|c| c.get_mut(row)) {
            Some(slot) => {
                *slot = value;
                true
            }
            None => false,
        }
    }

    /// Column `i`. Only the code of this crate calls it, with `i` from 0 to 3.
    fn col(&self, i: usize) -> Double4 {
        self.matrix[i]
    }

    /// `SetCol`, which is private in C++. It is public here, because the
    /// members of `matrix44.cc` are written outside this file. The C++ code does
    /// not check the index. This port changes nothing when `i` is out of range.
    pub fn set_col(&mut self, i: usize, v: Double4) {
        if let Some(column) = self.matrix.get_mut(i) {
            *column = v;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_identity() {
        let m = Matrix44::default();
        assert!(m.is_identity());
        assert!(m.is_identity_or_translation());
        assert!(m.is_scale_or_translation());
        assert!(m.is_scale());
        assert!(m.is_flat());
        assert!(m.is_2d_transform());
        assert!(!m.has_perspective());
    }

    #[test]
    fn translation_is_not_identity_but_is_a_translation() {
        // The last column holds the translation.
        let m = Matrix44::new(
            1.0, 0.0, 0.0, 0.0, //
            0.0, 1.0, 0.0, 0.0, //
            0.0, 0.0, 1.0, 0.0, //
            5.0, 6.0, 0.0, 1.0,
        );
        assert!(!m.is_identity());
        assert!(m.is_identity_or_translation());
        assert!(m.is_scale_or_translation());
        assert!(!m.is_scale());
        assert!(m.is_2d_transform());
    }

    #[test]
    fn scale_has_no_translation() {
        let m = Matrix44::new(
            2.0, 0.0, 0.0, 0.0, //
            0.0, 3.0, 0.0, 0.0, //
            0.0, 0.0, 1.0, 0.0, //
            0.0, 0.0, 0.0, 1.0,
        );
        assert!(m.is_scale());
        assert!(!m.is_identity_or_translation());
    }

    #[test]
    fn perspective_is_detected_in_the_bottom_row() {
        let mut m = Matrix44::default();
        assert!(m.set_rc(3, 0, 0.5));
        assert!(m.has_perspective());
        assert!(m.is_flat());
        assert!(!m.is_2d_transform());
    }

    #[test]
    fn a_z_component_makes_it_not_flat() {
        let mut m = Matrix44::default();
        assert!(m.set_rc(2, 2, 2.0));
        assert!(!m.is_flat());
        assert!(!m.is_2d_transform());
    }

    #[test]
    fn rc_is_row_then_column_and_checks_the_indices() {
        let m = Matrix44::new(
            1.0, 2.0, 3.0, 4.0, //
            5.0, 6.0, 7.0, 8.0, //
            9.0, 10.0, 11.0, 12.0, //
            13.0, 14.0, 15.0, 16.0,
        );
        // Column 0 is r0c0, r1c0, r2c0, r3c0.
        assert_eq!(m.rc(1, 0), Some(2.0));
        assert_eq!(m.rc(0, 3), Some(13.0));
        assert_eq!(m.rc(4, 0), None);
        assert_eq!(m.rc(0, 4), None);
    }

    #[test]
    fn set_rc_ignores_bad_indices() {
        let mut m = Matrix44::default();
        assert!(!m.set_rc(4, 0, 9.0));
        assert!(!m.set_rc(0, 4, 9.0));
        assert_eq!(m, Matrix44::default());
    }
}
