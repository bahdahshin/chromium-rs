// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A 3x3 matrix of single precision floats, `gfx::Matrix3F`
//! (`ui/gfx/geometry/matrix3_f.h` and `.cc`).

use std::ops::{Add, Sub};

use ui_gfx_s3::geometry::vector3d_f::{dot_product, Vector3dF};

/// Index of each element in the row-major array, as in the C++ enum.
#[derive(Clone, Copy)]
enum MatrixCoordinates {
    M00,
    M01,
    M02,
    M10,
    M11,
    M12,
    M20,
    M21,
    M22,
}

impl MatrixCoordinates {
    const fn index(self) -> usize {
        self as usize
    }
}

/// Determinant computed in `f64`, as `Determinant3x3` does in the C++.
fn determinant_3x3(data: &[f32; 9]) -> f64 {
    use MatrixCoordinates::*;
    let d = |c: MatrixCoordinates| f64::from(data[c.index()]);
    d(M00) * (d(M11) * d(M22) - d(M12) * d(M21))
        + d(M01) * (d(M12) * d(M20) - d(M10) * d(M22))
        + d(M02) * (d(M10) * d(M21) - d(M11) * d(M20))
}

/// A 3x3 matrix of `f32`, stored row by row.
///
/// Row and column indices are `usize`. Indices of 3 or more panic, where the
/// C++ only checks them with `DCHECK`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Matrix3F {
    data: [f32; 9],
}

impl Matrix3F {
    fn array_index(i: usize, j: usize) -> usize {
        assert!(i < 3 && j < 3, "Matrix3F index out of range");
        i * 3 + j
    }

    /// Returns a matrix with all elements zero.
    pub fn zeros() -> Self {
        Self { data: [0.0; 9] }
    }

    /// Returns a matrix with all elements one.
    pub fn ones() -> Self {
        Self { data: [1.0; 9] }
    }

    /// Returns the identity matrix.
    pub fn identity() -> Self {
        let mut matrix = Self::zeros();
        matrix.set_all(1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0);
        matrix
    }

    /// Returns the outer product `a * bt^T`.
    pub fn from_outer_product(a: &Vector3dF, bt: &Vector3dF) -> Self {
        let mut matrix = Self::zeros();
        matrix.set_all(
            a.x() * bt.x(),
            a.x() * bt.y(),
            a.x() * bt.z(),
            a.y() * bt.x(),
            a.y() * bt.y(),
            a.y() * bt.z(),
            a.z() * bt.x(),
            a.z() * bt.y(),
            a.z() * bt.z(),
        );
        matrix
    }

    /// Returns the element at row `i` and column `j`.
    pub fn get(&self, i: usize, j: usize) -> f32 {
        self.data[Self::array_index(i, j)]
    }

    /// Sets the element at row `i` and column `j`.
    pub fn set(&mut self, i: usize, j: usize, v: f32) {
        self.data[Self::array_index(i, j)] = v;
    }

    /// Sets all nine elements, row by row.
    #[allow(clippy::too_many_arguments)]
    pub fn set_all(
        &mut self,
        m00: f32,
        m01: f32,
        m02: f32,
        m10: f32,
        m11: f32,
        m12: f32,
        m20: f32,
        m21: f32,
        m22: f32,
    ) {
        self.data = [m00, m01, m02, m10, m11, m12, m20, m21, m22];
    }

    /// Returns row `i` as a vector.
    pub fn get_row(&self, i: usize) -> Vector3dF {
        Vector3dF::new(
            self.data[Self::array_index(i, 0)],
            self.data[Self::array_index(i, 1)],
            self.data[Self::array_index(i, 2)],
        )
    }

    /// Returns column `i` as a vector.
    pub fn get_column(&self, i: usize) -> Vector3dF {
        Vector3dF::new(
            self.data[Self::array_index(0, i)],
            self.data[Self::array_index(1, i)],
            self.data[Self::array_index(2, i)],
        )
    }

    /// Sets column `i` from the vector `c`.
    pub fn set_column(&mut self, i: usize, c: &Vector3dF) {
        self.data[Self::array_index(0, i)] = c.x();
        self.data[Self::array_index(1, i)] = c.y();
        self.data[Self::array_index(2, i)] = c.z();
    }

    /// Returns the sum of the trace, the diagonal elements added together.
    pub fn trace(&self) -> f32 {
        self.data[Self::array_index(0, 0)]
            + self.data[Self::array_index(1, 1)]
            + self.data[Self::array_index(2, 2)]
    }

    /// Returns true if all elements are equal to those of `rhs`.
    pub fn is_equal(&self, rhs: &Self) -> bool {
        self.data == rhs.data
    }

    /// Returns true if every element differs from that of `rhs` by at most
    /// `precision`.
    pub fn is_near(&self, rhs: &Self, precision: f32) -> bool {
        debug_assert!(precision >= 0.0);
        // Written as in the C++ (`abs(diff) > precision` fails the test), so
        // that a NaN difference counts as near.
        !self
            .data
            .iter()
            .zip(rhs.data.iter())
            .any(|(a, b)| (a - b).abs() > precision)
    }

    /// Returns the inverse if the matrix is not singular, and zeros otherwise.
    pub fn inverse(&self) -> Self {
        use MatrixCoordinates::*;
        let d = &self.data;
        let e = |c: MatrixCoordinates| d[c.index()];
        let mut inverse = Self::zeros();
        let determinant = determinant_3x3(d);
        if f64::from(f32::EPSILON) > determinant.abs() {
            return inverse; // Singular matrix. Returns zeros.
        }
        // The products are computed in f32 and divided as f64, as in the C++.
        let q = |x: f32| (f64::from(x) / determinant) as f32;
        inverse.set_all(
            q(e(M11) * e(M22) - e(M12) * e(M21)),
            q(e(M02) * e(M21) - e(M01) * e(M22)),
            q(e(M01) * e(M12) - e(M02) * e(M11)),
            q(e(M12) * e(M20) - e(M10) * e(M22)),
            q(e(M00) * e(M22) - e(M02) * e(M20)),
            q(e(M02) * e(M10) - e(M00) * e(M12)),
            q(e(M10) * e(M21) - e(M11) * e(M20)),
            q(e(M01) * e(M20) - e(M00) * e(M21)),
            q(e(M00) * e(M11) - e(M01) * e(M10)),
        );
        inverse
    }

    /// Returns the transpose of this matrix.
    pub fn transpose(&self) -> Self {
        use MatrixCoordinates::*;
        let d = &self.data;
        let e = |c: MatrixCoordinates| d[c.index()];
        let mut transpose = Self::zeros();
        transpose.set_all(
            e(M00),
            e(M10),
            e(M20),
            e(M01),
            e(M11),
            e(M21),
            e(M02),
            e(M12),
            e(M22),
        );
        transpose
    }

    /// Returns the determinant, rounded to f32.
    pub fn determinant(&self) -> f32 {
        determinant_3x3(&self.data) as f32
    }

    /// Returns the matrix as text, with four decimals and explicit signs.
    pub fn to_string_cc(&self) -> String {
        let d = &self.data;
        format!(
            "[[{:+.4}, {:+.4}, {:+.4}], [{:+.4}, {:+.4}, {:+.4}], [{:+.4}, {:+.4}, {:+.4}]]",
            d[0], d[1], d[2], d[3], d[4], d[5], d[6], d[7], d[8]
        )
    }
}

impl Add for Matrix3F {
    type Output = Matrix3F;

    /// Element-wise sum, as `Matrix3F::Add`.
    fn add(self, rhs: Matrix3F) -> Matrix3F {
        let mut result = Self::zeros();
        for (r, (a, b)) in result
            .data
            .iter_mut()
            .zip(self.data.iter().zip(rhs.data.iter()))
        {
            *r = a + b;
        }
        result
    }
}

impl Sub for Matrix3F {
    type Output = Matrix3F;

    /// Element-wise difference, as `Matrix3F::Subtract`.
    fn sub(self, rhs: Matrix3F) -> Matrix3F {
        let mut result = Self::zeros();
        for (r, (a, b)) in result
            .data
            .iter_mut()
            .zip(self.data.iter().zip(rhs.data.iter()))
        {
            *r = a - b;
        }
        result
    }
}

/// Matrix product `lhs * rhs`.
pub fn matrix_product(lhs: &Matrix3F, rhs: &Matrix3F) -> Matrix3F {
    let mut result = Matrix3F::zeros();
    for i in 0..3 {
        for j in 0..3 {
            result.set(i, j, dot_product(&lhs.get_row(i), &rhs.get_column(j)));
        }
    }
    result
}

/// Matrix times column vector `lhs * rhs`.
pub fn matrix_product_vector(lhs: &Matrix3F, rhs: &Vector3dF) -> Vector3dF {
    Vector3dF::new(
        dot_product(&lhs.get_row(0), rhs),
        dot_product(&lhs.get_row(1), rhs),
        dot_product(&lhs.get_row(2), rhs),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(values: [f32; 9]) -> Matrix3F {
        let mut matrix = Matrix3F::zeros();
        matrix.set_all(
            values[0], values[1], values[2], values[3], values[4], values[5], values[6], values[7],
            values[8],
        );
        matrix
    }

    #[test]
    fn constructors() {
        assert_eq!(Matrix3F::zeros(), m([0.0; 9]));
        assert_eq!(Matrix3F::ones(), m([1.0; 9]));
        assert_eq!(
            Matrix3F::identity(),
            m([1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0])
        );
        let outer = Matrix3F::from_outer_product(
            &Vector3dF::new(1.0, 2.0, 3.0),
            &Vector3dF::new(4.0, 5.0, 6.0),
        );
        assert_eq!(outer, m([4.0, 5.0, 6.0, 8.0, 10.0, 12.0, 12.0, 15.0, 18.0]));
    }

    #[test]
    fn element_access() {
        let mut matrix = Matrix3F::zeros();
        matrix.set(1, 2, 7.5);
        assert_eq!(matrix.get(1, 2), 7.5);
        matrix.set_column(0, &Vector3dF::new(1.0, 2.0, 3.0));
        assert_eq!(matrix.get_column(0), Vector3dF::new(1.0, 2.0, 3.0));
        assert_eq!(matrix.get_row(0), Vector3dF::new(1.0, 0.0, 0.0));
        let id = Matrix3F::identity();
        assert_eq!(id.trace(), 3.0);
    }

    #[test]
    fn comparison_and_arithmetic() {
        let a = m([1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0]);
        let b = m([1.0; 9]);
        assert!(a.is_equal(&a));
        assert!(!a.is_equal(&b));
        assert!(a.is_near(&a, 0.0));
        assert!(!a.is_near(&b, 0.5));
        assert!(a.is_near(&b, 8.0));
        assert_eq!(a + b, m([2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0]));
        assert_eq!(a - b, m([0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0]));
        assert_eq!(
            a.transpose(),
            m([1.0, 4.0, 7.0, 2.0, 5.0, 8.0, 3.0, 6.0, 9.0])
        );
    }

    #[test]
    fn determinant_and_inverse() {
        let a = m([2.0, 0.0, 0.0, 0.0, 4.0, 0.0, 0.0, 0.0, 8.0]);
        assert_eq!(a.determinant(), 64.0);
        assert_eq!(
            a.inverse(),
            m([0.5, 0.0, 0.0, 0.0, 0.25, 0.0, 0.0, 0.0, 0.125])
        );
        // A singular matrix inverts to zeros.
        let singular = m([1.0, 2.0, 3.0, 2.0, 4.0, 6.0, 0.0, 0.0, 1.0]);
        assert_eq!(singular.inverse(), Matrix3F::zeros());
        let product = matrix_product(&a, &a.inverse());
        assert!(product.is_near(&Matrix3F::identity(), 1e-6));
    }

    #[test]
    fn products_and_text() {
        let a = m([1.0, 2.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]);
        let b = m([1.0, 0.0, 0.0, 3.0, 1.0, 0.0, 0.0, 0.0, 2.0]);
        assert_eq!(
            matrix_product(&a, &b),
            m([7.0, 2.0, 0.0, 3.0, 1.0, 0.0, 0.0, 0.0, 2.0])
        );
        assert_eq!(
            matrix_product_vector(&a, &Vector3dF::new(1.0, 1.0, 1.0)),
            Vector3dF::new(3.0, 1.0, 1.0)
        );
        assert_eq!(
            Matrix3F::identity().to_string_cc(),
            "[[+1.0000, +0.0000, +0.0000], [+0.0000, +1.0000, +0.0000], [+0.0000, +0.0000, +1.0000]]"
        );
    }
}
