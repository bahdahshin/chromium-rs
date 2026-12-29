// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/webnn/public/mojom/supported_data_types_mojom_traits.h`:
//! the `StructTraits` of `webnn::SupportedDataTypes`, one flag per data type.

use chromium_mojom::services::webnn::public::mojom::webnn_context_properties as wire;
use services_webnn_s2::operand_descriptor::OperandDataType;
use services_webnn_s2::supported_data_types::SupportedDataTypes;

/// The flags of a `SupportedDataTypes`, as the getters `float32` … `uint4` of
/// the C++ StructTraits give them.
pub fn supported_data_types_to_mojom(input: &SupportedDataTypes) -> wire::SupportedDataTypes {
    wire::SupportedDataTypes {
        float32: input.has(OperandDataType::Float32),
        float16: input.has(OperandDataType::Float16),
        int32: input.has(OperandDataType::Int32),
        uint32: input.has(OperandDataType::Uint32),
        int64: input.has(OperandDataType::Int64),
        uint64: input.has(OperandDataType::Uint64),
        int8: input.has(OperandDataType::Int8),
        uint8: input.has(OperandDataType::Uint8),
        int4: input.has(OperandDataType::Int4),
        uint4: input.has(OperandDataType::Uint4),
    }
}

/// `StructTraits<SupportedDataTypesDataView, SupportedDataTypes>::Read`. Each
/// set flag adds its type. The read always succeeds.
pub fn supported_data_types_from_mojom(data: &wire::SupportedDataTypes) -> SupportedDataTypes {
    let mut types = Vec::new();
    if data.float32 {
        types.push(OperandDataType::Float32);
    }
    if data.float16 {
        types.push(OperandDataType::Float16);
    }
    if data.int32 {
        types.push(OperandDataType::Int32);
    }
    if data.uint32 {
        types.push(OperandDataType::Uint32);
    }
    if data.int64 {
        types.push(OperandDataType::Int64);
    }
    if data.uint64 {
        types.push(OperandDataType::Uint64);
    }
    if data.int8 {
        types.push(OperandDataType::Int8);
    }
    if data.uint8 {
        types.push(OperandDataType::Uint8);
    }
    if data.int4 {
        types.push(OperandDataType::Int4);
    }
    if data.uint4 {
        types.push(OperandDataType::Uint4);
    }
    SupportedDataTypes::from_types(&types)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_round_trip() {
        let types = [OperandDataType::Float16, OperandDataType::Uint4];
        let supported = SupportedDataTypes::from_types(&types);
        let wire_value = supported_data_types_to_mojom(&supported);
        assert!(wire_value.float16 && wire_value.uint4);
        assert!(!wire_value.float32);
        assert_eq!(supported_data_types_from_mojom(&wire_value), supported);
    }
}
