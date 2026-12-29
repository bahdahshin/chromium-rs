// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/webnn/public/mojom/operand_descriptor_mojom_traits.{h,cc}`.
//!
//! `StructTraits<webnn::mojom::OperandDescriptorDataView, webnn::OperandDescriptor>`
//! and `EnumTraits<webnn::mojom::DataType, webnn::OperandDataType>`.

use chromium_mojom::services::webnn::public::mojom::webnn_graph::{
    DataType, OperandDescriptor as MojomOperandDescriptor,
};
use services_webnn_s2::operand_descriptor::{OperandDataType, OperandDescriptor};

/// The traits of `webnn::OperandDescriptor` and `webnn::OperandDataType`.
pub struct OperandDescriptorTraits;

impl OperandDescriptorTraits {
    /// `StructTraits::data_type`.
    pub fn data_type(descriptor: &OperandDescriptor) -> OperandDataType {
        descriptor.data_type()
    }

    /// `StructTraits::shape`.
    pub fn shape(descriptor: &OperandDescriptor) -> &[u32] {
        descriptor.shape()
    }

    /// `StructTraits::pending_permutation`.
    pub fn pending_permutation(descriptor: &OperandDescriptor) -> &[u32] {
        descriptor.pending_permutation()
    }

    /// `StructTraits::Read`. Returns `None` where the C++ returns false: the
    /// descriptor is not valid for its data type, shape and permutation.
    pub fn read(data: &MojomOperandDescriptor) -> Option<OperandDescriptor> {
        let data_type = Self::from_mojom_data_type(data.data_type);
        OperandDescriptor::create_for_deserialization(
            data_type,
            &data.shape,
            &data.pending_permutation,
        )
        .ok()
    }

    /// `EnumTraits<mojom::DataType, OperandDataType>::ToMojom`.
    pub fn to_mojom_data_type(input: OperandDataType) -> DataType {
        match input {
            OperandDataType::Float32 => DataType::kFloat32,
            OperandDataType::Float16 => DataType::kFloat16,
            OperandDataType::Int32 => DataType::kInt32,
            OperandDataType::Uint32 => DataType::kUint32,
            OperandDataType::Int64 => DataType::kInt64,
            OperandDataType::Uint64 => DataType::kUint64,
            OperandDataType::Int8 => DataType::kInt8,
            OperandDataType::Uint8 => DataType::kUint8,
            OperandDataType::Int4 => DataType::kInt4,
            OperandDataType::Uint4 => DataType::kUint4,
        }
    }

    /// `EnumTraits<mojom::DataType, OperandDataType>::FromMojom`.
    pub fn from_mojom_data_type(input: DataType) -> OperandDataType {
        match input {
            DataType::kFloat32 => OperandDataType::Float32,
            DataType::kFloat16 => OperandDataType::Float16,
            DataType::kInt32 => OperandDataType::Int32,
            DataType::kUint32 => OperandDataType::Uint32,
            DataType::kInt64 => OperandDataType::Int64,
            DataType::kUint64 => OperandDataType::Uint64,
            DataType::kInt8 => OperandDataType::Int8,
            DataType::kUint8 => OperandDataType::Uint8,
            DataType::kInt4 => OperandDataType::Int4,
            DataType::kUint4 => OperandDataType::Uint4,
        }
    }
}

#[cfg(test)]
mod tests {
    //! The tests of `operand_descriptor_mojom_traits_unittest.cc`. A round trip is
    //! the serialization of the struct's fields, then [`OperandDescriptorTraits::read`],
    //! as `mojo::test::SerializeAndDeserialize` does.

    use super::*;
    use services_webnn_s2::context_properties::{
        BatchNormalizationAxis, ContextProperties, InputOperandLayout, Resample2DAxes,
    };
    use services_webnn_s2::operand_descriptor::WebNnErrors;

    /// The serialization of the struct's getters.
    fn serialize(descriptor: &OperandDescriptor) -> MojomOperandDescriptor {
        MojomOperandDescriptor {
            data_type: OperandDescriptorTraits::to_mojom_data_type(descriptor.data_type()),
            shape: descriptor.shape().to_vec(),
            pending_permutation: descriptor.pending_permutation().to_vec(),
        }
    }

    /// `SerializeAndDeserialize`: `Some` where the read succeeds.
    fn round_trip(input: &OperandDescriptor) -> Option<OperandDescriptor> {
        OperandDescriptorTraits::read(&serialize(input))
    }

    /// `CreateInvalidOperandDescriptor()`: the value that the output has before
    /// a read, which a failed read must leave unchanged.
    fn invalid_descriptor() -> OperandDescriptor {
        OperandDescriptor::unsafe_create_for_testing(OperandDataType::Float32, &[0], &[])
    }

    struct TestErrors;

    impl WebNnErrors for TestErrors {
        fn error_with_label(&self, label: &str, error_message: &str) -> String {
            format!("{label}: {error_message}")
        }

        fn not_supported_tensor_size_error(&self, byte_length: u64, size_limit: u64) -> String {
            format!("tensor byte length {byte_length} exceeds {size_limit}")
        }
    }

    fn created(
        data_type: OperandDataType,
        shape: &[u32],
        pending_permutation: &[u32],
    ) -> Option<OperandDescriptor> {
        OperandDescriptor::create_for_deserialization(data_type, shape, pending_permutation).ok()
    }

    #[test]
    fn basic() {
        let input = created(OperandDataType::Int32, &[2, 3], &[]).unwrap();
        assert!(invalid_descriptor() != input);
        let output = round_trip(&input).unwrap();
        assert!(output == input);
    }

    #[test]
    fn int4() {
        let input = created(OperandDataType::Int4, &[3, 3], &[]).unwrap();
        let output = round_trip(&input).unwrap();
        assert!(output == input);
        // 9 int4 elements are packed in 5 bytes.
        assert_eq!(output.number_of_elements(), 9);
        assert_eq!(output.packed_byte_length(), 5);
    }

    #[test]
    fn empty_shape() {
        // Descriptors with an empty shape are treated as scalars.
        let input = created(OperandDataType::Int32, &[], &[]).unwrap();
        let output = round_trip(&input).unwrap();
        assert!(output == input);
        assert_eq!(output.number_of_elements(), 1);
        assert_eq!(output.packed_byte_length(), 4); // int32 is 4 bytes.
    }

    #[test]
    fn zero_dimension() {
        // Descriptors with a zero-length dimension are not supported.
        let shape = [2, 0, 3];
        assert!(created(OperandDataType::Int32, &shape, &[]).is_none());
        let input =
            OperandDescriptor::unsafe_create_for_testing(OperandDataType::Int32, &shape, &[]);
        assert!(round_trip(&input).is_none());
    }

    #[test]
    fn number_of_elements_too_large() {
        // The number of elements overflows the max size_t on all platforms.
        let shape = [2, u32::MAX, u32::MAX];
        // Using int4 so that the byte length won't overflow the max size_t on 64-bit
        // platforms.
        assert!(created(OperandDataType::Int4, &shape, &[]).is_none());
        let input =
            OperandDescriptor::unsafe_create_for_testing(OperandDataType::Int4, &shape, &[]);
        assert!(round_trip(&input).is_none());
    }

    #[test]
    fn byte_length_too_large() {
        // The number of elements won't overflow the max size_t on 64-bit platforms.
        let shape = [u32::MAX / 2, u32::MAX];
        // The byte length overflows the max size_t on all platforms.
        assert!(created(OperandDataType::Int64, &shape, &[]).is_none());
        let input =
            OperandDescriptor::unsafe_create_for_testing(OperandDataType::Int64, &shape, &[]);
        assert!(round_trip(&input).is_none());
    }

    #[test]
    fn byte_length_exceed_tensor_size_limit() {
        // The large tensor out of byte length limit can be created, serialized and
        // deserialized with `OperandDescriptor::CreateForDeserialization` but not
        // `OperandDescriptor::Create`.
        let shape = [u32::try_from(i32::MAX / 4).unwrap(), 2];
        let input = created(OperandDataType::Int32, &shape, &[]).unwrap();
        let output = round_trip(&input).unwrap();
        assert!(output == input);

        // `GetContextPropertiesForTesting()` has `tensor_byte_length_limit` of
        // `INT_MAX`. Only that limit is needed here.
        let properties = ContextProperties::new(
            InputOperandLayout::Nchw,
            Resample2DAxes::Any,
            BatchNormalizationAxis::Any,
            u64::try_from(i32::MAX).unwrap(),
            (),
        );
        assert!(OperandDescriptor::create(
            &properties,
            &TestErrors,
            OperandDataType::Int32,
            &shape,
            "clamp",
        )
        .is_err());
    }

    #[test]
    fn data_type() {
        let input = OperandDataType::Uint32;
        let output = OperandDescriptorTraits::from_mojom_data_type(
            OperandDescriptorTraits::to_mojom_data_type(input),
        );
        assert_eq!(output, input);
    }

    #[test]
    fn invalid_size_pending_permutation() {
        let shape = [1, 2];
        assert!(created(OperandDataType::Int64, &shape, &[1]).is_none());
        let input =
            OperandDescriptor::unsafe_create_for_testing(OperandDataType::Int64, &shape, &[1]);
        assert!(round_trip(&input).is_none());
    }

    #[test]
    fn invalid_dimension_pending_permutation() {
        let shape = [1, 2];
        assert!(created(OperandDataType::Int64, &shape, &[3, 2]).is_none());
        let input =
            OperandDescriptor::unsafe_create_for_testing(OperandDataType::Int64, &shape, &[3, 2]);
        assert!(round_trip(&input).is_none());
    }

    #[test]
    fn sub_byte_pending_permutation() {
        let shape = [1, 2];
        assert!(created(OperandDataType::Int4, &shape, &[1, 0]).is_none());
        let input =
            OperandDescriptor::unsafe_create_for_testing(OperandDataType::Int4, &shape, &[1, 0]);
        assert!(round_trip(&input).is_none());
    }
}
