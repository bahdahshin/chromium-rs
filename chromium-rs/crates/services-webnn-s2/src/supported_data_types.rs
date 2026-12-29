// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/webnn/public/cpp/supported_data_types.h`.
//!
//! `base::EnumSet<OperandDataType>` is a bit set here, so that the constants can
//! be `const`. It holds the operand data types with one bit each.

use crate::operand_descriptor::OperandDataType;

/// `webnn::SupportedDataTypes`: a set of operand data types.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SupportedDataTypes {
    bits: u16,
}

impl SupportedDataTypes {
    /// The set with exactly `types`.
    pub const fn from_types(types: &[OperandDataType]) -> Self {
        let mut bits = 0u16;
        let mut index = 0;
        while index < types.len() {
            bits |= 1 << (types[index] as u16);
            index += 1;
        }
        Self { bits }
    }

    /// `Has(data_type)`.
    pub const fn has(&self, data_type: OperandDataType) -> bool {
        self.bits & (1 << (data_type as u16)) != 0
    }

    /// `RetainAll(other)`: keeps only the types that are also in `other`.
    pub fn retain_all(&mut self, other: SupportedDataTypes) {
        self.bits &= other.bits;
    }
}

/// `webnn::DataTypeConstraint`: the sets of data types that operators accept.
pub mod data_type_constraint {
    use super::SupportedDataTypes;
    use crate::operand_descriptor::OperandDataType::{
        Float16, Float32, Int32, Int4, Int64, Int8, Uint32, Uint4, Uint64, Uint8,
    };

    /// `kUint8`.
    pub const K_UINT8: SupportedDataTypes = SupportedDataTypes::from_types(&[Uint8]);
    /// `kInts8`.
    pub const K_INTS8: SupportedDataTypes = SupportedDataTypes::from_types(&[Uint8, Int8]);
    /// `kInts4ToInts8`.
    pub const K_INTS4_TO_INTS8: SupportedDataTypes =
        SupportedDataTypes::from_types(&[Uint4, Int4, Uint8, Int8]);
    /// `kInts4Ints8Ints32`.
    pub const K_INTS4_INTS8_INTS32: SupportedDataTypes =
        SupportedDataTypes::from_types(&[Uint4, Int4, Uint8, Int8, Uint32, Int32]);
    /// `kInt32To64`.
    pub const K_INT32_TO_64: SupportedDataTypes = SupportedDataTypes::from_types(&[Int32, Int64]);
    /// `kFloat32`.
    pub const K_FLOAT32: SupportedDataTypes = SupportedDataTypes::from_types(&[Float32]);
    /// `kFloat16To32`.
    pub const K_FLOAT16_TO_32: SupportedDataTypes =
        SupportedDataTypes::from_types(&[Float16, Float32]);
    /// `kFloat16To32Int8To32`.
    pub const K_FLOAT16_TO_32_INT8_TO_32: SupportedDataTypes =
        SupportedDataTypes::from_types(&[Float16, Float32, Int8, Int32]);
    /// `kFloat16To32Int8To64`.
    pub const K_FLOAT16_TO_32_INT8_TO_64: SupportedDataTypes =
        SupportedDataTypes::from_types(&[Float16, Float32, Int8, Int32, Int64]);
    /// `kFloat16To32Ints32To64`.
    pub const K_FLOAT16_TO_32_INTS32_TO_64: SupportedDataTypes =
        SupportedDataTypes::from_types(&[Float16, Float32, Int32, Uint32, Int64, Uint64]);
    /// `kGatherScatterIndicesSupportedDataTypes`.
    pub const K_GATHER_SCATTER_INDICES_SUPPORTED_DATA_TYPES: SupportedDataTypes =
        SupportedDataTypes::from_types(&[Int32, Uint32, Int64]);
    /// `kAllDataTypesAtLeast8bits`.
    pub const K_ALL_DATA_TYPES_AT_LEAST_8BITS: SupportedDataTypes =
        SupportedDataTypes::from_types(&[
            Float32, Float16, Int32, Uint32, Int64, Uint64, Int8, Uint8,
        ]);
}

#[cfg(test)]
mod tests {
    use super::data_type_constraint::*;
    use super::*;

    #[test]
    fn membership() {
        assert!(K_UINT8.has(OperandDataType::Uint8));
        assert!(!K_UINT8.has(OperandDataType::Int8));
        assert!(K_INTS4_INTS8_INTS32.has(OperandDataType::Uint4));
        assert!(!K_INTS4_INTS8_INTS32.has(OperandDataType::Float32));
        assert!(!K_ALL_DATA_TYPES_AT_LEAST_8BITS.has(OperandDataType::Int4));
    }

    #[test]
    fn retain_all_intersects() {
        let mut types = K_FLOAT16_TO_32_INT8_TO_64;
        types.retain_all(K_INTS8);
        assert_eq!(
            types,
            SupportedDataTypes::from_types(&[OperandDataType::Int8])
        );
    }
}
