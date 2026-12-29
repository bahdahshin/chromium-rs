// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/webnn/public/cpp/operand_descriptor.{h,cc}`.
//!
//! The C++ `CHECK` is an `assert!` with a `# Panics` note. The C++
//! `ValueOrDie` is a `panic!` with a `# Panics` note.
//!
//! The error messages of `webnn_errors.h` (`ErrorWithLabel` and
//! `NotSupportedTensorSizeError`) are defined in a file outside this slice. They
//! are taken as the [`WebNnErrors`] trait, which the caller implements.

use std::cmp::Ordering;

use crate::context_properties::ContextProperties;

/// `webnn::kMaxTensorRank`: the maximum rank of any WebNN operand.
pub const MAX_TENSOR_RANK: usize = 8;

/// `webnn::OperandDataType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum OperandDataType {
    #[default]
    Float32,
    Float16,
    Int32,
    Uint32,
    Int64,
    Uint64,
    Int8,
    Uint8,
    Int4,
    Uint4,
}

impl OperandDataType {
    /// `kMinValue`, which is `kFloat32`.
    pub const MIN_VALUE: OperandDataType = OperandDataType::Float32;
    /// `kMaxValue`, which is `kUint4`.
    pub const MAX_VALUE: OperandDataType = OperandDataType::Uint4;
}

/// The error messages that `webnn_errors.h` declares. Defined outside this
/// slice, so the caller supplies them.
pub trait WebNnErrors {
    /// `webnn::ErrorWithLabel(label, error_message)`.
    fn error_with_label(&self, label: &str, error_message: &str) -> String;

    /// `webnn::NotSupportedTensorSizeError(byte_length, size_limit)`.
    fn not_supported_tensor_size_error(&self, byte_length: u64, size_limit: u64) -> String;
}

/// `webnn::OperandDescriptor`: the data type, shape and pending permutation of
/// an operand.
#[derive(Clone, Debug, Default)]
pub struct OperandDescriptor {
    data_type: OperandDataType,
    shape: Vec<u32>,
    pending_permutation: Vec<u32>,
}

impl OperandDescriptor {
    /// `ValidateAndGetByteLength`: validates the tensor and returns its byte
    /// length, for `bits_per_element` bits per element and `shape`.
    ///
    /// The byte length is at least one. A dimension must fit in an `i32`, the
    /// product of the dimensions must fit in an `i32`, and the product must not be
    /// negative (it is then converted to `u64`).
    pub fn validate_and_get_byte_length<T: Copy + Into<i128>>(
        bits_per_element: usize,
        shape: &[T],
    ) -> Result<u64, String> {
        // Tracked at crbug.com/329482489: Specify the max rank of an operand. Consider
        // exposing different ranks for different backends (e.g. Core ML supports
        // only up to rank 5).
        if shape.len() > MAX_TENSOR_RANK {
            return Err("Invalid descriptor: The maximum rank of an operand is 8.".to_owned());
        }
        // Enforce dimension range according to
        // https://www.w3.org/TR/webnn/#valid-dimension.
        let mut dimensions = Vec::with_capacity(shape.len());
        for &dimension in shape {
            let wide: i128 = dimension.into();
            match i32::try_from(wide) {
                Ok(value) => dimensions.push(value),
                Err(_) => {
                    return Err(
                        "Invalid descriptor: All dimensions must be in the range of \
                                int32_t."
                            .to_owned(),
                    );
                }
            }
        }
        // The checked product stays invalid once an overflow has happened.
        let mut number_of_elements: Option<i32> = Some(1);
        for dimension in dimensions {
            number_of_elements = number_of_elements.and_then(|n| n.checked_mul(dimension));
        }
        let Some(number_of_elements) = number_of_elements else {
            return Err("Invalid descriptor: The number of elements is too large.".to_owned());
        };
        // A negative product cannot be cast to `uint64_t`, so it is too large.
        let byte_length_error = || "Invalid descriptor: The byte length is too large.".to_owned();
        let elements = u64::try_from(number_of_elements).map_err(|_| byte_length_error())?;
        // Since the data stored in memory are in 8-bits bytes, here we need to make
        // up an integer multiple of 8 to calculate the number of bytes.
        let number_of_bytes = elements
            .checked_mul(bits_per_element as u64)
            .and_then(|bits| bits.checked_add(7))
            .map(|bits| bits / 8)
            .ok_or_else(byte_length_error)?;
        if usize::try_from(number_of_bytes).is_err() {
            return Err(byte_length_error());
        }
        if number_of_bytes == 0 {
            // Tracked at crbug.com/329471677: Consider supporting size 0 dimensions.
            return Err("Invalid descriptor: All dimensions should be positive.".to_owned());
        }
        Ok(number_of_bytes)
    }

    /// `Create`: a valid descriptor, or the error message that may be returned to
    /// script. `label` is the label of the operand.
    pub fn create<L, E: WebNnErrors>(
        context_properties: &ContextProperties<L>,
        errors: &E,
        data_type: OperandDataType,
        shape: &[u32],
        label: &str,
    ) -> Result<Self, String> {
        let byte_length =
            Self::validate_and_get_byte_length(Self::get_bits_per_element(data_type), shape)
                .map_err(|error| errors.error_with_label(label, &error))?;
        if byte_length > context_properties.tensor_byte_length_limit {
            return Err(errors.error_with_label(
                label,
                &errors.not_supported_tensor_size_error(
                    byte_length,
                    context_properties.tensor_byte_length_limit,
                ),
            ));
        }
        Ok(Self::from_parts(data_type, shape.to_vec(), Vec::new()))
    }

    /// `CreateForDeserialization`: validates everything except the tensor size
    /// limit, which the caller checks later.
    pub fn create_for_deserialization(
        data_type: OperandDataType,
        shape: &[u32],
        pending_permutation: &[u32],
    ) -> Result<Self, String> {
        Self::validate_and_get_byte_length(Self::get_bits_per_element(data_type), shape)?;
        if !pending_permutation.is_empty() {
            is_valid_permutation(pending_permutation, data_type, shape)?;
        }
        Ok(Self::from_parts(
            data_type,
            shape.to_vec(),
            pending_permutation.to_vec(),
        ))
    }

    /// `UnsafeCreateForTesting`: skips the validation checks. It may be used to
    /// create an invalid descriptor, to test that its deserialization fails.
    pub fn unsafe_create_for_testing(
        data_type: OperandDataType,
        shape: &[u32],
        pending_permutation: &[u32],
    ) -> Self {
        Self::from_parts(data_type, shape.to_vec(), pending_permutation.to_vec())
    }

    /// `GetBitsPerElement`: the bit size of `data_type`.
    pub fn get_bits_per_element(data_type: OperandDataType) -> usize {
        match data_type {
            OperandDataType::Float32 => 32,
            OperandDataType::Float16 => 16,
            OperandDataType::Int32 => 32,
            OperandDataType::Uint32 => 32,
            OperandDataType::Int64 => 64,
            OperandDataType::Uint64 => 64,
            OperandDataType::Int8 => 8,
            OperandDataType::Uint8 => 8,
            OperandDataType::Int4 => 4,
            OperandDataType::Uint4 => 4,
        }
    }

    /// `OperandDescriptor(mojo::DefaultConstruct::Tag)`. The C++ leaves the data
    /// type uninitialized; here it is `Float32`, as in the default constructor.
    pub fn default_construct() -> Self {
        Self::default()
    }

    /// The private constructor `OperandDescriptor(data_type, shape)` and the one
    /// with a permutation. Both are one function here.
    fn from_parts(
        data_type: OperandDataType,
        shape: Vec<u32>,
        pending_permutation: Vec<u32>,
    ) -> Self {
        Self {
            data_type,
            shape,
            pending_permutation,
        }
    }

    /// `data_type()`.
    pub fn data_type(&self) -> OperandDataType {
        self.data_type
    }

    /// `shape()`.
    pub fn shape(&self) -> &[u32] {
        &self.shape
    }

    /// `pending_permutation()`.
    pub fn pending_permutation(&self) -> &[u32] {
        &self.pending_permutation
    }

    /// `Rank()`: the number of dimensions, as a `uint32_t`.
    pub fn rank(&self) -> u32 {
        self.shape.len() as u32
    }

    /// `PackedByteLength()`: the total byte length, assuming perfect packing.
    ///
    /// # Panics
    ///
    /// Panics if the byte length does not fit in `usize`. A descriptor made by
    /// [`Self::create`] never does.
    pub fn packed_byte_length(&self) -> usize {
        // Overflow checks are not needed here because this same calculation is
        // performed with overflow checking in `create()`. `self` would not exist if
        // those checks failed.
        let bytes = (Self::get_bits_per_element(self.data_type) as u64)
            .checked_mul(self.number_of_elements() as u64)
            .and_then(|bits| bits.checked_add(7))
            .map(|bits| bits / 8)
            .and_then(|bytes| usize::try_from(bytes).ok());
        match bytes {
            Some(bytes) => bytes,
            None => panic!("PackedByteLength overflows"),
        }
    }

    /// `NumberOfElements()`: the product of the dimensions. The product wraps, as
    /// `std::accumulate` with `std::multiplies` does in C++.
    pub fn number_of_elements(&self) -> usize {
        self.shape.iter().fold(1usize, |product, &dimension| {
            product.wrapping_mul(dimension as usize)
        })
    }

    /// `SetPendingPermutation(permutation)`.
    ///
    /// # Panics
    ///
    /// Panics if `permutation` is not a valid permutation of the shape.
    pub fn set_pending_permutation(&mut self, permutation: &[u32]) {
        assert!(is_valid_permutation(permutation, self.data_type, &self.shape).is_ok());
        self.pending_permutation = permutation.to_vec();
    }
}

/// `operator==`: compares the data type and the shape, not the permutation.
impl PartialEq for OperandDescriptor {
    fn eq(&self, other: &Self) -> bool {
        self.data_type == other.data_type && self.shape == other.shape
    }
}

impl Eq for OperandDescriptor {}

/// `operator<=>`: compares the data type, then the shape.
impl Ord for OperandDescriptor {
    fn cmp(&self, other: &Self) -> Ordering {
        self.data_type
            .cmp(&other.data_type)
            .then_with(|| self.shape.cmp(&other.shape))
    }
}

impl PartialOrd for OperandDescriptor {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// `IsValidPermutation`: checks that `permutation` has one entry per dimension
/// of `shape`, and that it is a permutation of `0..rank`.
fn is_valid_permutation(
    permutation: &[u32],
    data_type: OperandDataType,
    shape: &[u32],
) -> Result<(), String> {
    // Tracked at crbug.com/428232161: Support sub-byte transposes.
    if OperandDescriptor::get_bits_per_element(data_type) < 8 {
        return Err(
            "Invalid descriptor: Permutation is not supported for sub-byte data types.".to_owned(),
        );
    }
    if permutation.len() != shape.len() {
        return Err("Invalid descriptor: Permutation size doesn't match with shape.".to_owned());
    }
    let mut sorted_permutation = permutation.to_vec();
    sorted_permutation.sort_unstable();
    for (index, &value) in sorted_permutation.iter().enumerate() {
        if value as usize != index {
            return Err("Invalid descriptor: Permutation contains invalid dimension.".to_owned());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bits_per_element() {
        assert_eq!(
            OperandDescriptor::get_bits_per_element(OperandDataType::Float32),
            32
        );
        assert_eq!(
            OperandDescriptor::get_bits_per_element(OperandDataType::Float16),
            16
        );
        assert_eq!(
            OperandDescriptor::get_bits_per_element(OperandDataType::Int64),
            64
        );
        assert_eq!(
            OperandDescriptor::get_bits_per_element(OperandDataType::Uint8),
            8
        );
        assert_eq!(
            OperandDescriptor::get_bits_per_element(OperandDataType::Int4),
            4
        );
        assert_eq!(
            OperandDescriptor::get_bits_per_element(OperandDataType::MIN_VALUE),
            32
        );
        assert_eq!(
            OperandDescriptor::get_bits_per_element(OperandDataType::MAX_VALUE),
            4
        );
    }

    #[test]
    fn byte_length_rounds_sub_byte_up() {
        // Five 4-bit elements take three bytes.
        assert_eq!(
            OperandDescriptor::validate_and_get_byte_length(4, &[5u32]),
            Ok(3)
        );
        // A scalar of 1 bit takes one byte.
        assert_eq!(
            OperandDescriptor::validate_and_get_byte_length(1, &[] as &[u32]),
            Ok(1)
        );
    }

    #[test]
    fn byte_length_rejects_rank_above_eight() {
        assert_eq!(
            OperandDescriptor::validate_and_get_byte_length(8, &[1u32; 9]),
            Err("Invalid descriptor: The maximum rank of an operand is 8.".to_owned())
        );
        assert!(OperandDescriptor::validate_and_get_byte_length(8, &[1u32; 8]).is_ok());
    }

    #[test]
    fn byte_length_rejects_dimensions_out_of_int32() {
        assert_eq!(
            OperandDescriptor::validate_and_get_byte_length(8, &[0x8000_0000u32]),
            Err("Invalid descriptor: All dimensions must be in the range of int32_t.".to_owned())
        );
        assert_eq!(
            OperandDescriptor::validate_and_get_byte_length(8, &[-1i64]),
            Err("Invalid descriptor: The byte length is too large.".to_owned())
        );
    }

    #[test]
    fn byte_length_rejects_element_overflow() {
        assert_eq!(
            OperandDescriptor::validate_and_get_byte_length(8, &[0x1_0000u32, 0x1_0000]),
            Err("Invalid descriptor: The number of elements is too large.".to_owned())
        );
    }

    #[test]
    fn byte_length_rejects_zero_dimension() {
        assert_eq!(
            OperandDescriptor::validate_and_get_byte_length(8, &[0u32, 4]),
            Err("Invalid descriptor: All dimensions should be positive.".to_owned())
        );
    }

    #[test]
    fn negative_product_is_too_large_but_negative_dimensions_pass_the_range() {
        // Two negative dimensions multiply to a positive number of elements.
        assert_eq!(
            OperandDescriptor::validate_and_get_byte_length(8, &[-2i32, -3]),
            Ok(6)
        );
    }

    #[test]
    fn create_reports_size_limit_with_label() {
        struct Errors;
        impl WebNnErrors for Errors {
            fn error_with_label(&self, label: &str, error_message: &str) -> String {
                format!("{label}: {error_message}")
            }
            fn not_supported_tensor_size_error(&self, byte_length: u64, size_limit: u64) -> String {
                format!("size {byte_length} > {size_limit}")
            }
        }
        let props = ContextProperties::new(
            crate::context_properties::InputOperandLayout::Nchw,
            crate::context_properties::Resample2DAxes::Any,
            crate::context_properties::BatchNormalizationAxis::Any,
            15,
            (),
        );
        assert_eq!(
            OperandDescriptor::create(&props, &Errors, OperandDataType::Float32, &[4], "x"),
            Err("x: size 16 > 15".to_owned())
        );
        let ok = OperandDescriptor::create(&props, &Errors, OperandDataType::Int8, &[4], "x");
        assert_eq!(ok.map(|d| d.shape().to_vec()), Ok(vec![4]));
    }

    #[test]
    fn create_for_deserialization_checks_the_permutation() {
        assert!(OperandDescriptor::create_for_deserialization(
            OperandDataType::Float32,
            &[2, 3],
            &[1, 0]
        )
        .is_ok());
        assert_eq!(
            OperandDescriptor::create_for_deserialization(OperandDataType::Int4, &[2, 3], &[1, 0])
                .map(|_| ()),
            Err(
                "Invalid descriptor: Permutation is not supported for sub-byte data types."
                    .to_owned()
            )
        );
        assert_eq!(
            OperandDescriptor::create_for_deserialization(OperandDataType::Float32, &[2, 3], &[1])
                .map(|_| ()),
            Err("Invalid descriptor: Permutation size doesn't match with shape.".to_owned())
        );
        assert_eq!(
            OperandDescriptor::create_for_deserialization(
                OperandDataType::Float32,
                &[2, 3],
                &[0, 2]
            )
            .map(|_| ()),
            Err("Invalid descriptor: Permutation contains invalid dimension.".to_owned())
        );
    }

    #[test]
    fn packed_length_and_elements() {
        let descriptor =
            OperandDescriptor::unsafe_create_for_testing(OperandDataType::Uint4, &[3, 3], &[]);
        assert_eq!(descriptor.number_of_elements(), 9);
        assert_eq!(descriptor.packed_byte_length(), 5);
        assert_eq!(descriptor.rank(), 2);
    }

    #[test]
    fn equality_and_ordering_ignore_the_permutation() {
        let mut a =
            OperandDescriptor::unsafe_create_for_testing(OperandDataType::Float32, &[2, 2], &[]);
        let b =
            OperandDescriptor::unsafe_create_for_testing(OperandDataType::Float32, &[2, 2], &[]);
        a.set_pending_permutation(&[1, 0]);
        assert_eq!(a, b);
        assert_eq!(a.cmp(&b), Ordering::Equal);
        let c = OperandDescriptor::unsafe_create_for_testing(OperandDataType::Float16, &[9], &[]);
        // kFloat32 is before kFloat16 in the C++ enum, so the Float16 descriptor is greater.
        assert!(b < c);
    }

    #[test]
    #[should_panic(expected = "is_valid_permutation")]
    fn set_pending_permutation_checks() {
        let mut descriptor =
            OperandDescriptor::unsafe_create_for_testing(OperandDataType::Float32, &[2], &[]);
        descriptor.set_pending_permutation(&[0, 0]);
    }
}
