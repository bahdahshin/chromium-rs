// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `skia/public/mojom/skcolorspace_mojom_traits.h`.
//!
//! The `skia.mojom` DataView types are not in `chromium-mojom`, and neither is
//! `skcms` or `SkColorSpace`. The reads are therefore written against the
//! traits [`SkcmsMatrix3x3DataView`], [`SkcmsTransferFunctionDataView`] and
//! [`SkColorSpaceDataView`], and the color space against [`SkColorSpace`] and
//! [`SkColorSpaceFactory`]. The structs [`SkcmsMatrix3x3`] and
//! [`SkcmsTransferFunction`] have the fields of `skcms`.
//!
//! The C++ `StructTraits` specialisations are the functions of this module.
//! Where the C++ returns `bool` from `Read`, the Rust returns `Option`.

/// `skcms_Matrix3x3`: `vals[row][column]`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SkcmsMatrix3x3 {
    pub vals: [[f32; 3]; 3],
}

/// `skcms_TransferFunction`: the parameters g, a, b, c, d, e, f.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SkcmsTransferFunction {
    pub g: f32,
    pub a: f32,
    pub b: f32,
    pub c: f32,
    pub d: f32,
    pub e: f32,
    pub f: f32,
}

/// The `skia.mojom.SkcmsMatrix3x3DataView` calls that `Read` makes.
pub trait SkcmsMatrix3x3DataView {
    /// `GetValsDataView()`: the nine values, or `None` when the array is null.
    fn vals(&self) -> Option<Vec<f32>>;
}

/// The `skia.mojom.SkcmsTransferFunctionDataView` calls that `Read` makes.
pub trait SkcmsTransferFunctionDataView {
    fn g(&self) -> f32;
    fn a(&self) -> f32;
    fn b(&self) -> f32;
    fn c(&self) -> f32;
    fn d(&self) -> f32;
    fn e(&self) -> f32;
    fn f(&self) -> f32;
}

/// The `skia.mojom.SkColorSpaceDataView` calls that `Read` makes. Each
/// `read_*` returns `None` when the field cannot be read, and `Some(None)` for
/// a null optional.
pub trait SkColorSpaceDataView {
    fn read_to_linear(&self) -> Option<Option<SkcmsTransferFunction>>;
    fn read_to_xyzd50(&self) -> Option<Option<SkcmsMatrix3x3>>;
}

/// The `SkColorSpace` calls that the traits make.
pub trait SkColorSpace {
    /// `SkColorSpace::transferFn()`: writes the transfer function into `out`.
    fn transfer_fn(&self, out: &mut SkcmsTransferFunction);

    /// `SkColorSpace::toXYZD50()`: writes the matrix into `out`. The C++
    /// function returns a boolean, which is true in every case.
    fn to_xyzd50(&self, out: &mut SkcmsMatrix3x3) -> bool;
}

/// `SkColorSpace::MakeRGB()`: builds a color space from its parameters. Returns
/// `None` when Skia returns a null color space.
pub trait SkColorSpaceFactory: Sized {
    fn make_rgb(to_linear: SkcmsTransferFunction, to_xyzd50: SkcmsMatrix3x3) -> Option<Self>;
}

/// `StructTraits<SkcmsMatrix3x3DataView, skcms_Matrix3x3>::vals()`: the nine
/// values in row-major order.
pub fn matrix3x3_vals(input: &SkcmsMatrix3x3) -> [f32; 9] {
    let mut out = [0.0; 9];
    for (i, row) in input.vals.iter().enumerate() {
        for (j, value) in row.iter().enumerate() {
            out[3 * i + j] = *value;
        }
    }
    out
}

/// `StructTraits<SkcmsMatrix3x3DataView, skcms_Matrix3x3>::Read()`. Fails when
/// the array is null, does not have nine values, or holds a value that is not
/// finite.
pub fn matrix3x3_read(data: &dyn SkcmsMatrix3x3DataView) -> Option<SkcmsMatrix3x3> {
    let values = data.vals()?;
    if values.len() != 9 {
        return None;
    }
    let mut out = SkcmsMatrix3x3 {
        vals: [[0.0; 3]; 3],
    };
    for (i, row) in out.vals.iter_mut().enumerate() {
        for (j, cell) in row.iter_mut().enumerate() {
            let value = values[3 * i + j];
            if !value.is_finite() {
                return None;
            }
            *cell = value;
        }
    }
    Some(out)
}

/// `StructTraits<SkcmsTransferFunctionDataView, skcms_TransferFunction>::Read()`.
/// Fails when one of the seven parameters is not finite.
pub fn transfer_function_read(
    data: &dyn SkcmsTransferFunctionDataView,
) -> Option<SkcmsTransferFunction> {
    let trfn = SkcmsTransferFunction {
        g: data.g(),
        a: data.a(),
        b: data.b(),
        c: data.c(),
        d: data.d(),
        e: data.e(),
        f: data.f(),
    };
    let all = [trfn.g, trfn.a, trfn.b, trfn.c, trfn.d, trfn.e, trfn.f];
    if all.iter().all(|value| value.is_finite()) {
        Some(trfn)
    } else {
        None
    }
}

/// `StructTraits<SkColorSpaceDataView, sk_sp<SkColorSpace>>::to_linear()`:
/// `None` for a null color space, else the transfer function of the color space,
/// which starts from `{1, 1, 0, 0, 0, 0, 0}`.
pub fn color_space_to_linear(input: Option<&dyn SkColorSpace>) -> Option<SkcmsTransferFunction> {
    let color_space = input?;
    let mut trfn = SkcmsTransferFunction {
        g: 1.0,
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 0.0,
        e: 0.0,
        f: 0.0,
    };
    color_space.transfer_fn(&mut trfn);
    Some(trfn)
}

/// `StructTraits<SkColorSpaceDataView, sk_sp<SkColorSpace>>::to_xyzd50()`: `None`
/// for a null color space, else the matrix, which starts from the identity.
///
/// # Panics
///
/// Panics when the color space reports failure, as the C++ `CHECK(result)` does.
pub fn color_space_to_xyzd50(input: Option<&dyn SkColorSpace>) -> Option<SkcmsMatrix3x3> {
    let color_space = input?;
    let mut matrix = SkcmsMatrix3x3 {
        vals: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
    };
    let result = color_space.to_xyzd50(&mut matrix);
    assert!(result, "CHECK(result) failed in to_xyzd50");
    Some(matrix)
}

/// `StructTraits<SkColorSpaceDataView, sk_sp<SkColorSpace>>::Read()`. Returns
/// `None` when a field cannot be read, or when only one of the two fields is
/// present. Returns `Some(None)` when both are null, and otherwise the color
/// space that the factory makes.
pub fn color_space_read<T: SkColorSpaceFactory>(
    data: &dyn SkColorSpaceDataView,
) -> Option<Option<T>> {
    let to_linear = data.read_to_linear()?;
    let to_xyzd50 = data.read_to_xyzd50()?;
    match (to_linear, to_xyzd50) {
        (Some(linear), Some(xyzd50)) => Some(T::make_rgb(linear, xyzd50)),
        (None, None) => Some(None),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    struct FakeMatrix(Option<Vec<f32>>);

    impl SkcmsMatrix3x3DataView for FakeMatrix {
        fn vals(&self) -> Option<Vec<f32>> {
            self.0.clone()
        }
    }

    struct FakeTrfn([f32; 7]);

    impl SkcmsTransferFunctionDataView for FakeTrfn {
        fn g(&self) -> f32 {
            self.0[0]
        }
        fn a(&self) -> f32 {
            self.0[1]
        }
        fn b(&self) -> f32 {
            self.0[2]
        }
        fn c(&self) -> f32 {
            self.0[3]
        }
        fn d(&self) -> f32 {
            self.0[4]
        }
        fn e(&self) -> f32 {
            self.0[5]
        }
        fn f(&self) -> f32 {
            self.0[6]
        }
    }

    struct FakeColorSpaceData {
        to_linear: Option<Option<SkcmsTransferFunction>>,
        to_xyzd50: Option<Option<SkcmsMatrix3x3>>,
    }

    impl SkColorSpaceDataView for FakeColorSpaceData {
        fn read_to_linear(&self) -> Option<Option<SkcmsTransferFunction>> {
            self.to_linear
        }
        fn read_to_xyzd50(&self) -> Option<Option<SkcmsMatrix3x3>> {
            self.to_xyzd50
        }
    }

    /// A color space whose transfer function and matrix are fixed.
    struct FakeColorSpace {
        trfn: SkcmsTransferFunction,
        matrix_ok: bool,
        matrix: SkcmsMatrix3x3,
    }

    impl SkColorSpace for FakeColorSpace {
        fn transfer_fn(&self, out: &mut SkcmsTransferFunction) {
            *out = self.trfn;
        }
        fn to_xyzd50(&self, out: &mut SkcmsMatrix3x3) -> bool {
            *out = self.matrix;
            self.matrix_ok
        }
    }

    /// A color space made by the factory; it records the parameters it got.
    #[derive(Debug, PartialEq)]
    struct FakeRgb {
        linear_g: f32,
        xyzd50_00: f32,
    }

    impl SkColorSpaceFactory for FakeRgb {
        fn make_rgb(to_linear: SkcmsTransferFunction, to_xyzd50: SkcmsMatrix3x3) -> Option<Self> {
            Some(FakeRgb {
                linear_g: to_linear.g,
                xyzd50_00: to_xyzd50.vals[0][0],
            })
        }
    }

    fn identity() -> SkcmsMatrix3x3 {
        SkcmsMatrix3x3 {
            vals: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        }
    }

    fn trfn() -> SkcmsTransferFunction {
        SkcmsTransferFunction {
            g: 2.2,
            a: 1.0,
            b: 0.0,
            c: 0.0,
            d: 0.0,
            e: 0.0,
            f: 0.0,
        }
    }

    #[test]
    fn matrix_vals_are_row_major() {
        let m = SkcmsMatrix3x3 {
            vals: [[1.0, 2.0, 3.0], [4.0, 5.0, 6.0], [7.0, 8.0, 9.0]],
        };
        assert_eq!(
            [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0],
            matrix3x3_vals(&m)
        );
    }

    #[test]
    fn matrix_read_accepts_nine_finite_values_row_major() {
        let data = FakeMatrix(Some(vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0]));
        let m = matrix3x3_read(&data).expect("nine finite values");
        assert_eq!([[1.0, 2.0, 3.0], [4.0, 5.0, 6.0], [7.0, 8.0, 9.0]], m.vals);
    }

    #[test]
    fn matrix_read_rejects_null_and_wrong_size() {
        assert_eq!(None, matrix3x3_read(&FakeMatrix(None)));
        assert_eq!(None, matrix3x3_read(&FakeMatrix(Some(vec![1.0; 8]))));
        assert_eq!(None, matrix3x3_read(&FakeMatrix(Some(vec![1.0; 10]))));
    }

    #[test]
    fn matrix_read_rejects_non_finite_values() {
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let mut values = vec![1.0; 9];
            values[4] = bad;
            assert_eq!(None, matrix3x3_read(&FakeMatrix(Some(values))));
        }
    }

    #[test]
    fn transfer_function_read_copies_all_parameters() {
        let data = FakeTrfn([2.2, 1.0, 0.5, 0.25, 0.125, 0.0625, 0.03125]);
        let t = transfer_function_read(&data).expect("finite parameters");
        assert_eq!(
            SkcmsTransferFunction {
                g: 2.2,
                a: 1.0,
                b: 0.5,
                c: 0.25,
                d: 0.125,
                e: 0.0625,
                f: 0.03125,
            },
            t
        );
    }

    #[test]
    fn transfer_function_read_rejects_each_non_finite_parameter() {
        for index in 0..7 {
            for bad in [f32::NAN, f32::INFINITY] {
                let mut values = [1.0; 7];
                values[index] = bad;
                assert_eq!(None, transfer_function_read(&FakeTrfn(values)));
            }
        }
    }

    #[test]
    fn to_linear_is_none_for_null_and_starts_from_the_default() {
        assert_eq!(None, color_space_to_linear(None));

        let cs = FakeColorSpace {
            trfn: SkcmsTransferFunction { g: 2.2, ..trfn() },
            matrix_ok: true,
            matrix: identity(),
        };
        assert_eq!(Some(trfn()), color_space_to_linear(Some(&cs)));
    }

    #[test]
    fn to_linear_keeps_the_default_for_fields_the_color_space_does_not_set() {
        struct Partial;
        impl SkColorSpace for Partial {
            fn transfer_fn(&self, out: &mut SkcmsTransferFunction) {
                out.g = 3.0;
            }
            fn to_xyzd50(&self, _out: &mut SkcmsMatrix3x3) -> bool {
                true
            }
        }
        let t = color_space_to_linear(Some(&Partial)).expect("a color space");
        assert_eq!(3.0, t.g);
        assert_eq!(1.0, t.a);
        assert_eq!(0.0, t.b);
    }

    #[test]
    fn to_xyzd50_is_none_for_null_and_returns_the_matrix() {
        assert_eq!(None, color_space_to_xyzd50(None));

        let matrix = SkcmsMatrix3x3 {
            vals: [[0.5, 0.0, 0.0], [0.0, 0.5, 0.0], [0.0, 0.0, 0.5]],
        };
        let cs = FakeColorSpace {
            trfn: trfn(),
            matrix_ok: true,
            matrix,
        };
        assert_eq!(Some(matrix), color_space_to_xyzd50(Some(&cs)));
    }

    #[test]
    #[should_panic(expected = "CHECK(result)")]
    fn to_xyzd50_panics_when_the_color_space_reports_failure() {
        let cs = FakeColorSpace {
            trfn: trfn(),
            matrix_ok: false,
            matrix: identity(),
        };
        let _ = color_space_to_xyzd50(Some(&cs));
    }

    #[test]
    fn read_builds_a_color_space_from_both_fields() {
        let data = FakeColorSpaceData {
            to_linear: Some(Some(trfn())),
            to_xyzd50: Some(Some(identity())),
        };
        let read: Option<Option<FakeRgb>> = color_space_read(&data);
        assert_eq!(
            Some(Some(FakeRgb {
                linear_g: 2.2,
                xyzd50_00: 1.0,
            })),
            read
        );
    }

    #[test]
    fn read_gives_null_when_both_fields_are_null() {
        let data = FakeColorSpaceData {
            to_linear: Some(None),
            to_xyzd50: Some(None),
        };
        let read: Option<Option<FakeRgb>> = color_space_read(&data);
        assert_eq!(Some(None), read);
    }

    #[test]
    fn read_fails_when_only_one_field_is_null() {
        let only_linear = FakeColorSpaceData {
            to_linear: Some(Some(trfn())),
            to_xyzd50: Some(None),
        };
        let only_matrix = FakeColorSpaceData {
            to_linear: Some(None),
            to_xyzd50: Some(Some(identity())),
        };
        assert_eq!(None, color_space_read::<FakeRgb>(&only_linear));
        assert_eq!(None, color_space_read::<FakeRgb>(&only_matrix));
    }

    #[test]
    fn read_fails_when_a_field_cannot_be_read() {
        let bad_linear = FakeColorSpaceData {
            to_linear: None,
            to_xyzd50: Some(Some(identity())),
        };
        assert_eq!(None, color_space_read::<FakeRgb>(&bad_linear));

        let bad_matrix = FakeColorSpaceData {
            to_linear: Some(Some(trfn())),
            to_xyzd50: None,
        };
        assert_eq!(None, color_space_read::<FakeRgb>(&bad_matrix));
    }

    #[test]
    fn read_checks_the_linear_field_before_the_matrix() {
        struct CountingData {
            matrix_reads: Cell<usize>,
        }
        impl SkColorSpaceDataView for CountingData {
            fn read_to_linear(&self) -> Option<Option<SkcmsTransferFunction>> {
                None
            }
            fn read_to_xyzd50(&self) -> Option<Option<SkcmsMatrix3x3>> {
                self.matrix_reads.set(self.matrix_reads.get() + 1);
                Some(None)
            }
        }
        let data = CountingData {
            matrix_reads: Cell::new(0),
        };
        assert_eq!(None, color_space_read::<FakeRgb>(&data));
        assert_eq!(0, data.matrix_reads.get());
    }
}
