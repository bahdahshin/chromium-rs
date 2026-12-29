// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/webnn/public/mojom/supported_tensors_mojom_traits.h`.
//!
//! The C++ `StructTraits` convert between the generated mojom structs and the
//! webnn types. The mojom structs hold their members as values, so the
//! conversions from mojom cannot fail, and they return the value directly.
//!
//! The `data_types` member uses the mapping of
//! `services/webnn/public/mojom/supported_data_types_mojom_traits.h`, which is
//! ported in `services-network-s15`. It is repeated here, since this crate
//! does not depend on that one.

use chromium_mojom::services::webnn::public::mojom::webnn_context_properties as mojom;
use services_webnn_s2::operand_descriptor::OperandDataType;
use services_webnn_s2::supported_data_types::SupportedDataTypes;
use services_webnn_s2::supported_tensors::{SupportedRanks, SupportedTensors};

/// `StructTraits<SupportedRanksDataView, SupportedRanks>::min`.
pub fn min(supported_ranks: &SupportedRanks) -> u32 {
    supported_ranks.min
}

/// `StructTraits<SupportedRanksDataView, SupportedRanks>::max`.
pub fn max(supported_ranks: &SupportedRanks) -> u32 {
    supported_ranks.max
}

/// `StructTraits<SupportedRanksDataView, SupportedRanks>::Read`.
pub fn supported_ranks_from_mojom(data: &mojom::SupportedRanks) -> SupportedRanks {
    SupportedRanks {
        min: data.min,
        max: data.max,
    }
}

/// The mojom form of `supported_ranks`, as the C++ getters `min` and `max`
/// give it.
pub fn supported_ranks_to_mojom(supported_ranks: &SupportedRanks) -> mojom::SupportedRanks {
    mojom::SupportedRanks {
        min: min(supported_ranks),
        max: max(supported_ranks),
    }
}

/// `StructTraits<SupportedDataTypesDataView, SupportedDataTypes>`: the mojom
/// form, with one flag for each data type.
pub fn supported_data_types_to_mojom(
    supported_data_types: &SupportedDataTypes,
) -> mojom::SupportedDataTypes {
    let has = |data_type| supported_data_types.has(data_type);
    mojom::SupportedDataTypes {
        float32: has(OperandDataType::Float32),
        float16: has(OperandDataType::Float16),
        int32: has(OperandDataType::Int32),
        uint32: has(OperandDataType::Uint32),
        int64: has(OperandDataType::Int64),
        uint64: has(OperandDataType::Uint64),
        int8: has(OperandDataType::Int8),
        uint8: has(OperandDataType::Uint8),
        int4: has(OperandDataType::Int4),
        uint4: has(OperandDataType::Uint4),
    }
}

/// `StructTraits<SupportedDataTypesDataView, SupportedDataTypes>::Read`.
pub fn supported_data_types_from_mojom(data: &mojom::SupportedDataTypes) -> SupportedDataTypes {
    let flags = [
        (data.float32, OperandDataType::Float32),
        (data.float16, OperandDataType::Float16),
        (data.int32, OperandDataType::Int32),
        (data.uint32, OperandDataType::Uint32),
        (data.int64, OperandDataType::Int64),
        (data.uint64, OperandDataType::Uint64),
        (data.int8, OperandDataType::Int8),
        (data.uint8, OperandDataType::Uint8),
        (data.int4, OperandDataType::Int4),
        (data.uint4, OperandDataType::Uint4),
    ];
    let types: Vec<OperandDataType> = flags
        .into_iter()
        .filter_map(|(set, data_type)| set.then_some(data_type))
        .collect();
    SupportedDataTypes::from_types(&types)
}

/// `StructTraits<SupportedTensorsDataView, SupportedTensors>::data_types`.
pub fn data_types(supported_tensors: &SupportedTensors) -> SupportedDataTypes {
    supported_tensors.data_types
}

/// `StructTraits<SupportedTensorsDataView, SupportedTensors>::ranks`.
pub fn ranks(supported_tensors: &SupportedTensors) -> SupportedRanks {
    supported_tensors.ranks
}

/// `StructTraits<SupportedTensorsDataView, SupportedTensors>::Read`.
pub fn supported_tensors_from_mojom(data: &mojom::SupportedTensors) -> SupportedTensors {
    SupportedTensors {
        data_types: supported_data_types_from_mojom(&data.data_types),
        ranks: supported_ranks_from_mojom(&data.ranks),
    }
}

/// The mojom form of `supported_tensors`, with the getters `data_types` and
/// `ranks`.
pub fn supported_tensors_to_mojom(supported_tensors: &SupportedTensors) -> mojom::SupportedTensors {
    mojom::SupportedTensors {
        data_types: supported_data_types_to_mojom(&data_types(supported_tensors)),
        ranks: supported_ranks_to_mojom(&ranks(supported_tensors)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_types_map_each_flag_to_its_field() {
        let types =
            SupportedDataTypes::from_types(&[OperandDataType::Float16, OperandDataType::Uint4]);
        let data = supported_data_types_to_mojom(&types);
        assert_eq!(
            data,
            mojom::SupportedDataTypes {
                float16: true,
                uint4: true,
                ..Default::default()
            }
        );
        assert_eq!(supported_data_types_from_mojom(&data), types);
    }

    #[test]
    fn tensors_round_trip_through_mojom() {
        let tensors = SupportedTensors {
            data_types: SupportedDataTypes::from_types(&[OperandDataType::Int32]),
            ranks: SupportedRanks { min: 1, max: 4 },
        };
        let data = supported_tensors_to_mojom(&tensors);
        assert_eq!(data.ranks, mojom::SupportedRanks { min: 1, max: 4 });
        assert!(data.data_types.int32);
        assert_eq!(supported_tensors_from_mojom(&data), tensors);
        assert_eq!(min(&tensors.ranks), 1);
        assert_eq!(max(&tensors.ranks), 4);
    }
}
