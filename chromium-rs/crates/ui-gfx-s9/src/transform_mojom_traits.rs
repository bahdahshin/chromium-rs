// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/mojom/transform_mojom_traits.h`: the mojom union and struct of
//! `gfx::Transform`.
//!
//! The union has two members: an axis-aligned 2D transform, and a full 4x4
//! matrix in column-major order. `Read` builds the transform from either one,
//! and rejects a matrix with a value that is not finite. A null union is the
//! identity, which is what the C++ `SetToNull` gives.
//!
//! Not ported here: `GetTag` and `axis_2d` of `UnionTraits`. Both need to know
//! whether the transform holds a full matrix, and which axis transform it holds.
//! `Transform` keeps these fields private in `ui-gfx-s4` and has no public
//! accessor for them, so the conversion from a `Transform` to the mojom union
//! waits for that accessor.

use chromium_mojom::ui::gfx::geometry::mojom::geometry as geometry_mojom;
use chromium_mojom::ui::gfx::mojom::transform as mojom;
use ui_gfx_s1::geometry::vector2d_f::Vector2dF;
use ui_gfx_s3::geometry::axis_transform2d::AxisTransform2d;
use ui_gfx_s4::geometry::transform::Transform;

/// `UnionTraits::IsNull`: a transform that is the identity is null.
pub fn transform_is_null(transform: &Transform) -> bool {
    transform.is_identity()
}

/// `UnionTraits::SetToNull`: makes the transform the identity.
pub fn transform_set_to_null(out: &mut Transform) {
    out.make_identity();
}

/// `UnionTraits::matrix`: the full matrix in column-major order. The C++
/// `DCHECK` that the transform holds a full matrix is not repeated here, since
/// `get_col_major` gives the matrix for either form.
pub fn transform_matrix(transform: &Transform) -> [f64; 16] {
    let mut matrix_array = [0.0f64; 16];
    transform.get_col_major(&mut matrix_array);
    matrix_array
}

/// `StructTraits<TransformDataView, Transform>::data`: the transform itself.
pub fn transform_data(transform: &Transform) -> &Transform {
    transform
}

/// `Vector2dF` read as `geometry_mojom_traits.h` does: a value that is not
/// finite is rejected.
fn read_vector2d_f(input: &geometry_mojom::Vector2dF) -> Option<Vector2dF> {
    if !input.x.is_finite() || !input.y.is_finite() {
        return None;
    }
    Some(Vector2dF::new(input.x, input.y))
}

/// `UnionTraits::Read` for a transform whose union is present. A null union
/// gives the identity. `None` means the message is rejected: an axis transform
/// with a value that is not finite, or a matrix with one.
pub fn read_transform(input: &Option<mojom::TransformData>) -> Option<Transform> {
    match input {
        None => Some(Transform::default()),
        Some(mojom::TransformData::Axis2d(axis)) => {
            let scale = read_vector2d_f(&axis.scale)?;
            let translation = read_vector2d_f(&axis.translation)?;
            let axis_2d = AxisTransform2d::from_scale_and_translation(scale, translation);
            Some(Transform::from_axis_transform2d(axis_2d))
        }
        Some(mojom::TransformData::Matrix(matrix)) => {
            if matrix.iter().any(|val| !val.is_finite()) {
                return None;
            }
            Some(Transform::col_major(matrix))
        }
    }
}

/// `StructTraits<TransformDataView, Transform>::Read`.
pub fn read_transform_struct(input: &mojom::Transform) -> Option<Transform> {
    read_transform(&input.data)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::ui::gfx::geometry::mojom::geometry as geometry_mojom;

    #[test]
    fn a_null_union_is_the_identity() {
        let transform = read_transform(&None).unwrap_or_default();
        assert!(transform_is_null(&transform));
    }

    #[test]
    fn a_matrix_with_a_value_that_is_not_finite_is_rejected() {
        // The identity, with a translation of 3 in x: not null.
        let mut matrix = [0.0f64; 16];
        matrix[0] = 1.0;
        matrix[5] = 1.0;
        matrix[10] = 1.0;
        matrix[15] = 1.0;
        matrix[12] = 3.0;
        let good = read_transform(&Some(mojom::TransformData::Matrix(matrix)));
        assert!(good.is_some_and(|t| !transform_is_null(&t)));
        matrix[13] = f64::NAN;
        assert!(read_transform(&Some(mojom::TransformData::Matrix(matrix))).is_none());
        matrix[13] = f64::INFINITY;
        assert!(read_transform(&Some(mojom::TransformData::Matrix(matrix))).is_none());
    }

    #[test]
    fn a_matrix_is_read_in_column_major_order() {
        let mut matrix = [0.0f64; 16];
        for (i, value) in matrix.iter_mut().enumerate() {
            *value = i as f64;
        }
        let transform = read_transform(&Some(mojom::TransformData::Matrix(matrix)));
        let transform = transform.unwrap_or_default();
        assert_eq!(transform_matrix(&transform), matrix);
    }

    #[test]
    fn an_axis_transform_rejects_a_value_that_is_not_finite() {
        let axis = geometry_mojom::AxisTransform2d {
            scale: geometry_mojom::Vector2dF { x: 2.0, y: 3.0 },
            translation: geometry_mojom::Vector2dF {
                x: 4.0,
                y: f32::NAN,
            },
        };
        assert!(read_transform(&Some(mojom::TransformData::Axis2d(axis))).is_none());
    }

    #[test]
    fn set_to_null_makes_the_transform_null() {
        let mut transform = Transform::make_translation(1.0, 2.0);
        assert!(!transform_is_null(&transform));
        transform_set_to_null(&mut transform);
        assert!(transform_is_null(&transform));
    }
}
