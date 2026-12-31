// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/webnn/public/mojom/context_properties_mojom_traits.h`.
//!
//! The C++ `StructTraits` become plain functions. The data type limits are a
//! type parameter, because their mojom conversion is supplied by the caller.

use chromium_mojom::services::webnn::public::mojom::webnn_context_properties as wire;
use services_webnn_s2::context_properties::{
    BatchNormalizationAxis, ContextProperties, InputOperandLayout, Resample2DAxes,
};

/// The mojom `InputOperandLayout` of a layout.
pub fn input_operand_layout_to_mojom(layout: InputOperandLayout) -> wire::InputOperandLayout {
    match layout {
        InputOperandLayout::Nchw => wire::InputOperandLayout::kChannelsFirst,
        InputOperandLayout::Nhwc => wire::InputOperandLayout::kChannelsLast,
    }
}

/// The mojom `Resample2DAxes` of an axes value.
pub fn resample_2d_axes_to_mojom(axes: Resample2DAxes) -> wire::Resample2DAxes {
    match axes {
        Resample2DAxes::ChannelsFirst => wire::Resample2DAxes::kChannelsFirst,
        Resample2DAxes::ChannelsLast => wire::Resample2DAxes::kChannelsLast,
        Resample2DAxes::Any => wire::Resample2DAxes::kAny,
    }
}

/// The mojom `BatchNormalizationAxis` of an axis value.
pub fn batch_normalization_axis_to_mojom(
    axis: BatchNormalizationAxis,
) -> wire::BatchNormalizationAxis {
    match axis {
        BatchNormalizationAxis::ChannelsFirst => wire::BatchNormalizationAxis::kChannelsFirst,
        BatchNormalizationAxis::Any => wire::BatchNormalizationAxis::kAny,
    }
}

/// `StructTraits<ContextPropertiesDataView, ContextProperties>::Write`:
/// converts the properties to the mojom struct. `limits_to_mojom` converts the
/// data type limits.
pub fn context_properties_to_mojom<L>(
    properties: &ContextProperties<L>,
    limits_to_mojom: impl FnOnce(&L) -> wire::DataTypeLimits,
) -> wire::ContextProperties {
    wire::ContextProperties {
        input_operand_layout: input_operand_layout_to_mojom(properties.input_operand_layout),
        resample_2d_axes: resample_2d_axes_to_mojom(properties.resample_2d_axes),
        batch_normalization_axis: batch_normalization_axis_to_mojom(
            properties.batch_normalization_axis,
        ),
        tensor_byte_length_limit: properties.tensor_byte_length_limit,
        data_type_limits: limits_to_mojom(&properties.data_type_limits),
    }
}

/// `StructTraits<ContextPropertiesDataView, ContextProperties>::Read`. Every
/// enum value of the mojom struct is mapped, so no value is rejected. The data
/// type limits are kept as they are in the mojom struct.
pub fn context_properties_from_mojom(
    data: wire::ContextProperties,
) -> ContextProperties<wire::DataTypeLimits> {
    let input_operand_layout = match data.input_operand_layout {
        wire::InputOperandLayout::kChannelsFirst => InputOperandLayout::Nchw,
        wire::InputOperandLayout::kChannelsLast => InputOperandLayout::Nhwc,
    };
    let resample_2d_axes = match data.resample_2d_axes {
        wire::Resample2DAxes::kAny => Resample2DAxes::Any,
        wire::Resample2DAxes::kChannelsFirst => Resample2DAxes::ChannelsFirst,
        wire::Resample2DAxes::kChannelsLast => Resample2DAxes::ChannelsLast,
    };
    let batch_normalization_axis = match data.batch_normalization_axis {
        wire::BatchNormalizationAxis::kAny => BatchNormalizationAxis::Any,
        wire::BatchNormalizationAxis::kChannelsFirst => BatchNormalizationAxis::ChannelsFirst,
    };
    ContextProperties {
        input_operand_layout,
        resample_2d_axes,
        batch_normalization_axis,
        tensor_byte_length_limit: data.tensor_byte_length_limit,
        data_type_limits: data.data_type_limits,
    }
}

#[cfg(test)]
mod tests {
    use services_webnn_s2::operand_descriptor::OperandDataType;
    use services_webnn_s2::supported_data_types::SupportedDataTypes;
    use services_webnn_s2::supported_tensors::{SupportedRanks, SupportedTensors};
    use services_webnn_s3::data_type_limits::DataTypeLimits;

    use super::*;

    #[test]
    fn enum_values_round_trip() {
        assert_eq!(
            input_operand_layout_to_mojom(InputOperandLayout::Nhwc),
            wire::InputOperandLayout::kChannelsLast
        );
        assert_eq!(
            resample_2d_axes_to_mojom(Resample2DAxes::Any),
            wire::Resample2DAxes::kAny
        );
        assert_eq!(
            batch_normalization_axis_to_mojom(BatchNormalizationAxis::ChannelsFirst),
            wire::BatchNormalizationAxis::kChannelsFirst
        );
    }

    /// `kMaxRank` of the C++ test.
    const MAX_RANK: SupportedRanks = SupportedRanks::up_to(8);

    /// `webnn::SupportedDataTypes::All()`: every operand data type.
    const ALL_DATA_TYPES: [OperandDataType; 10] = [
        OperandDataType::Float32,
        OperandDataType::Float16,
        OperandDataType::Int32,
        OperandDataType::Uint32,
        OperandDataType::Int64,
        OperandDataType::Uint64,
        OperandDataType::Int8,
        OperandDataType::Uint8,
        OperandDataType::Int4,
        OperandDataType::Uint4,
    ];

    /// `{types, kMaxRank}`: the data types with ranks up to 8.
    fn tensors(types: &[OperandDataType]) -> SupportedTensors {
        SupportedTensors {
            data_types: SupportedDataTypes::from_types(types),
            ranks: MAX_RANK,
        }
    }

    /// `{types}` of a field that holds only data types.
    fn data_types(types: &[OperandDataType]) -> SupportedDataTypes {
        SupportedDataTypes::from_types(types)
    }

    /// The C++ `DataTypeLimits` table of the `input` value of `Basic`, one argument
    /// per field in the order of the constructor.
    fn input_limits() -> DataTypeLimits {
        DataTypeLimits::new(
            tensors(&ALL_DATA_TYPES),                                       // input
            tensors(&[OperandDataType::Float16, OperandDataType::Float32]), // constant
            tensors(&[OperandDataType::Int32, OperandDataType::Int64]),     // arg_min_max_input
            tensors(&[OperandDataType::Float16, OperandDataType::Float32]), // arg_min_max_output
            tensors(&[OperandDataType::Float16, OperandDataType::Float32]), // batch_normalization_input
            tensors(&[OperandDataType::Float16, OperandDataType::Float32]), // batch_normalization_mean
            tensors(&[OperandDataType::Float16, OperandDataType::Float32]), // cast_input
            tensors(&[OperandDataType::Float16]),                           // clamp_input
            tensors(&[OperandDataType::Int32, OperandDataType::Int64]),     // concat_inputs
            tensors(&ALL_DATA_TYPES),                                       // conv2d_input
            tensors(&ALL_DATA_TYPES),                                       // conv2d_bias
            tensors(&ALL_DATA_TYPES), // conv_transpose2d_input
            tensors(&ALL_DATA_TYPES), // conv_transpose2d_bias
            tensors(&ALL_DATA_TYPES), // cumulative_sum_input
            tensors(&[OperandDataType::Float16, OperandDataType::Float32]), // dequantize_linear_input
            tensors(&[OperandDataType::Float16, OperandDataType::Float32]), // dequantize_linear_scale
            tensors(&[OperandDataType::Float16, OperandDataType::Float32]), // add_input
            tensors(&ALL_DATA_TYPES),                                       // sub_input
            tensors(&ALL_DATA_TYPES),                                       // mul_input
            tensors(&ALL_DATA_TYPES),                                       // div_input
            tensors(&[OperandDataType::Float16, OperandDataType::Float32]), // max_input
            tensors(&[OperandDataType::Int32, OperandDataType::Int64]),     // min_input
            tensors(&[OperandDataType::Float16, OperandDataType::Int8]),    // pow_input
            tensors(&[OperandDataType::Float16]),                           // equal_input
            tensors(&[OperandDataType::Float16]),                           // greater_input
            tensors(&[OperandDataType::Float16]), // greater_or_equal_input
            tensors(&[OperandDataType::Float16]), // lesser_input
            tensors(&[OperandDataType::Float16]), // lesser_or_equal_input
            tensors(&[OperandDataType::Float16]), // not_equal_input
            tensors(&[OperandDataType::Float16]), // logical_and_input
            tensors(&[OperandDataType::Float16]), // logical_or_input
            tensors(&[OperandDataType::Float16]), // logical_xor_input
            tensors(&ALL_DATA_TYPES),             // logical_not_input
            tensors(&ALL_DATA_TYPES),             // is_nan_input
            tensors(&ALL_DATA_TYPES),             // is_infinite_input
            data_types(&[OperandDataType::Uint64]), // logical_output
            tensors(&[OperandDataType::Float16, OperandDataType::Float32]), // abs_input
            tensors(&[OperandDataType::Float16, OperandDataType::Float32]), // ceil_input
            tensors(&[OperandDataType::Float16, OperandDataType::Float32]), // cos_input
            tensors(&[OperandDataType::Float16, OperandDataType::Float32]), // erf_input
            tensors(&[OperandDataType::Float16, OperandDataType::Float32]), // exp_input
            tensors(&[OperandDataType::Float16, OperandDataType::Float32]), // floor_input
            tensors(&[OperandDataType::Float16, OperandDataType::Float32]), // identity_input
            tensors(&ALL_DATA_TYPES),             // log_input
            tensors(&[OperandDataType::Float16, OperandDataType::Float32]), // neg_input
            tensors(&[OperandDataType::Float16, OperandDataType::Float32]), // reciprocal_input
            tensors(&[OperandDataType::Float16, OperandDataType::Float32]), // round_even_input
            tensors(&[OperandDataType::Uint8]),   // sign_input
            tensors(&ALL_DATA_TYPES),             // sin_input
            tensors(&ALL_DATA_TYPES),             // sqrt_input
            tensors(&ALL_DATA_TYPES),             // tan_input
            tensors(&ALL_DATA_TYPES),             // elu_input
            tensors(&ALL_DATA_TYPES),             // expand_input
            tensors(&ALL_DATA_TYPES),             // gather_input
            tensors(&ALL_DATA_TYPES),             // gather_indices
            tensors(&[OperandDataType::Uint64]),  // gather_elements_input
            tensors(&[OperandDataType::Float16, OperandDataType::Float32]), // gather_elements_indices
            tensors(&ALL_DATA_TYPES),                                       // gather_nd_input
            tensors(&[
                OperandDataType::Int32,
                OperandDataType::Uint32,
                OperandDataType::Int64,
            ]), // gather_nd_indices
            tensors(&[OperandDataType::Float16, OperandDataType::Float32]), // gelu_input
            tensors(&ALL_DATA_TYPES),                                       // gemm_a
            tensors(&ALL_DATA_TYPES),                                       // gemm_c
            tensors(&[OperandDataType::Float32]),                           // gru_input
            tensors(&[OperandDataType::Float32]),                           // gru_bias
            tensors(&[OperandDataType::Float32]),                           // gru_output_sequence
            tensors(&[OperandDataType::Float32]),                           // gru_cell_input
            tensors(&[OperandDataType::Float32]),                           // gru_cell_bias
            tensors(&[OperandDataType::Float32]),                           // hard_sigmoid_input
            tensors(&[OperandDataType::Float32]),                           // hard_swish_input
            tensors(&[OperandDataType::Float32]), // instance_normalization_input
            tensors(&[OperandDataType::Float32]), // instance_normalization_scale
            tensors(&[OperandDataType::Float32]), // layer_normalization_input
            tensors(&[OperandDataType::Float32]), // leaky_relu_input
            tensors(&[OperandDataType::Float32]), // linear_input
            tensors(&[OperandDataType::Float32]), // lstm_input
            tensors(&[OperandDataType::Float32]), // lstm_bias
            tensors(&[OperandDataType::Float32]), // lstm_output_sequence
            tensors(&[OperandDataType::Float16, OperandDataType::Float32]), // lstm_cell_input
            tensors(&[OperandDataType::Float16, OperandDataType::Float32]), // lstm_cell_bias
            tensors(&ALL_DATA_TYPES),             // matmul_input
            tensors(&[OperandDataType::Float16, OperandDataType::Float32]), // pad_input
            tensors(&[OperandDataType::Float16, OperandDataType::Float32]), // average_pool2d_input
            tensors(&[OperandDataType::Uint8]),   // l2_pool2d_input
            tensors(&ALL_DATA_TYPES),             // max_pool2d_input
            tensors(&ALL_DATA_TYPES),             // prelu_input
            tensors(&[OperandDataType::Float32]), // quantize_linear_input
            tensors(&[OperandDataType::Float16, OperandDataType::Int8]), // quantize_linear_zero_point
            tensors(&[OperandDataType::Float16, OperandDataType::Uint8]), // reduce_l1_input
            tensors(&[OperandDataType::Uint8]),                          // reduce_l2_input
            tensors(&ALL_DATA_TYPES),                                    // reduce_log_sum_input
            tensors(&ALL_DATA_TYPES),                                    // reduce_log_sum_exp_input
            tensors(&ALL_DATA_TYPES),                                    // reduce_max_input
            tensors(&[OperandDataType::Float16, OperandDataType::Float32]), // reduce_mean_input
            tensors(&[OperandDataType::Float32]),                        // reduce_min_input
            tensors(&ALL_DATA_TYPES),                                    // reduce_product_input
            tensors(&ALL_DATA_TYPES),                                    // reduce_sum_input
            tensors(&[OperandDataType::Int32, OperandDataType::Int64]),  // reduce_sum_square_input
            tensors(&ALL_DATA_TYPES),                                    // relu_input
            tensors(&ALL_DATA_TYPES),                                    // resample2d_input
            tensors(&ALL_DATA_TYPES),                                    // reshape_input
            tensors(&ALL_DATA_TYPES),                                    // reverse_input
            tensors(&[OperandDataType::Float16, OperandDataType::Float32]), // scatter_elements_input
            tensors(&[OperandDataType::Int32, OperandDataType::Uint32]), // scatter_elements_indices
            tensors(&[OperandDataType::Float16, OperandDataType::Float32]), // scatter_nd_input
            tensors(&[OperandDataType::Int32, OperandDataType::Uint32]), // scatter_nd_indices
            tensors(&[OperandDataType::Float16, OperandDataType::Float32]), // scatter_nd_updates
            tensors(&ALL_DATA_TYPES),                                    // sigmoid_input
            tensors(&ALL_DATA_TYPES),                                    // slice_input
            tensors(&[OperandDataType::Float16, OperandDataType::Uint8]), // softmax_input
            tensors(&[OperandDataType::Float16, OperandDataType::Uint32]), // softplus_input
            tensors(&ALL_DATA_TYPES),                                    // softsign_input
            tensors(&[OperandDataType::Float16, OperandDataType::Int8]), // split_input
            tensors(&[OperandDataType::Float16, OperandDataType::Uint8]), // tanh_input
            tensors(&[OperandDataType::Uint8]),                          // tile_input
            tensors(&ALL_DATA_TYPES),                                    // transpose_input
            tensors(&ALL_DATA_TYPES),                                    // triangular_input
            tensors(&ALL_DATA_TYPES),                                    // where_condition
            tensors(&[OperandDataType::Float16, OperandDataType::Float32]), // where_value
        )
    }

    /// The mojom form of a set of data types, one flag for each type.
    fn data_types_to_wire(set: SupportedDataTypes) -> wire::SupportedDataTypes {
        wire::SupportedDataTypes {
            float32: set.has(OperandDataType::Float32),
            float16: set.has(OperandDataType::Float16),
            int32: set.has(OperandDataType::Int32),
            uint32: set.has(OperandDataType::Uint32),
            int64: set.has(OperandDataType::Int64),
            uint64: set.has(OperandDataType::Uint64),
            int8: set.has(OperandDataType::Int8),
            uint8: set.has(OperandDataType::Uint8),
            int4: set.has(OperandDataType::Int4),
            uint4: set.has(OperandDataType::Uint4),
        }
    }

    /// The data types whose flags are set.
    fn data_types_from_wire(set: &wire::SupportedDataTypes) -> SupportedDataTypes {
        let flags = [
            (set.float32, OperandDataType::Float32),
            (set.float16, OperandDataType::Float16),
            (set.int32, OperandDataType::Int32),
            (set.uint32, OperandDataType::Uint32),
            (set.int64, OperandDataType::Int64),
            (set.uint64, OperandDataType::Uint64),
            (set.int8, OperandDataType::Int8),
            (set.uint8, OperandDataType::Uint8),
            (set.int4, OperandDataType::Int4),
            (set.uint4, OperandDataType::Uint4),
        ];
        let types: Vec<OperandDataType> = flags
            .into_iter()
            .filter(|(enabled, _)| *enabled)
            .map(|(_, data_type)| data_type)
            .collect();
        SupportedDataTypes::from_types(&types)
    }

    fn tensors_to_wire(tensors: SupportedTensors) -> wire::SupportedTensors {
        wire::SupportedTensors {
            data_types: data_types_to_wire(tensors.data_types),
            ranks: wire::SupportedRanks {
                min: tensors.ranks.min,
                max: tensors.ranks.max,
            },
        }
    }

    fn tensors_from_wire(tensors: &wire::SupportedTensors) -> SupportedTensors {
        SupportedTensors {
            data_types: data_types_from_wire(&tensors.data_types),
            ranks: SupportedRanks {
                min: tensors.ranks.min,
                max: tensors.ranks.max,
            },
        }
    }

    /// The mojom `DataTypeLimits` of the limits, field by field.
    fn limits_to_wire(limits: &DataTypeLimits) -> wire::DataTypeLimits {
        wire::DataTypeLimits {
            input: tensors_to_wire(limits.input),
            constant: tensors_to_wire(limits.constant),
            arg_min_max_input: tensors_to_wire(limits.arg_min_max_input),
            arg_min_max_output: tensors_to_wire(limits.arg_min_max_output),
            batch_normalization_input: tensors_to_wire(limits.batch_normalization_input),
            batch_normalization_mean: tensors_to_wire(limits.batch_normalization_mean),
            cast_input: tensors_to_wire(limits.cast_input),
            clamp_input: tensors_to_wire(limits.clamp_input),
            concat_inputs: tensors_to_wire(limits.concat_inputs),
            conv2d_input: tensors_to_wire(limits.conv2d_input),
            conv2d_bias: tensors_to_wire(limits.conv2d_bias),
            conv_transpose2d_input: tensors_to_wire(limits.conv_transpose2d_input),
            conv_transpose2d_bias: tensors_to_wire(limits.conv_transpose2d_bias),
            cumulative_sum_input: tensors_to_wire(limits.cumulative_sum_input),
            dequantize_linear_input: tensors_to_wire(limits.dequantize_linear_input),
            dequantize_linear_scale: tensors_to_wire(limits.dequantize_linear_scale),
            add_input: tensors_to_wire(limits.add_input),
            sub_input: tensors_to_wire(limits.sub_input),
            mul_input: tensors_to_wire(limits.mul_input),
            div_input: tensors_to_wire(limits.div_input),
            max_input: tensors_to_wire(limits.max_input),
            min_input: tensors_to_wire(limits.min_input),
            pow_input: tensors_to_wire(limits.pow_input),
            equal_input: tensors_to_wire(limits.equal_input),
            greater_input: tensors_to_wire(limits.greater_input),
            greater_or_equal_input: tensors_to_wire(limits.greater_or_equal_input),
            lesser_input: tensors_to_wire(limits.lesser_input),
            lesser_or_equal_input: tensors_to_wire(limits.lesser_or_equal_input),
            not_equal_input: tensors_to_wire(limits.not_equal_input),
            logical_and_input: tensors_to_wire(limits.logical_and_input),
            logical_or_input: tensors_to_wire(limits.logical_or_input),
            logical_xor_input: tensors_to_wire(limits.logical_xor_input),
            logical_not_input: tensors_to_wire(limits.logical_not_input),
            is_nan_input: tensors_to_wire(limits.is_nan_input),
            is_infinite_input: tensors_to_wire(limits.is_infinite_input),
            logical_output: data_types_to_wire(limits.logical_output),
            abs_input: tensors_to_wire(limits.abs_input),
            ceil_input: tensors_to_wire(limits.ceil_input),
            cos_input: tensors_to_wire(limits.cos_input),
            erf_input: tensors_to_wire(limits.erf_input),
            exp_input: tensors_to_wire(limits.exp_input),
            floor_input: tensors_to_wire(limits.floor_input),
            identity_input: tensors_to_wire(limits.identity_input),
            log_input: tensors_to_wire(limits.log_input),
            neg_input: tensors_to_wire(limits.neg_input),
            reciprocal_input: tensors_to_wire(limits.reciprocal_input),
            round_even_input: tensors_to_wire(limits.round_even_input),
            sign_input: tensors_to_wire(limits.sign_input),
            sin_input: tensors_to_wire(limits.sin_input),
            sqrt_input: tensors_to_wire(limits.sqrt_input),
            tan_input: tensors_to_wire(limits.tan_input),
            elu_input: tensors_to_wire(limits.elu_input),
            expand_input: tensors_to_wire(limits.expand_input),
            gather_input: tensors_to_wire(limits.gather_input),
            gather_indices: tensors_to_wire(limits.gather_indices),
            gather_elements_input: tensors_to_wire(limits.gather_elements_input),
            gather_elements_indices: tensors_to_wire(limits.gather_elements_indices),
            gather_nd_input: tensors_to_wire(limits.gather_nd_input),
            gather_nd_indices: tensors_to_wire(limits.gather_nd_indices),
            gelu_input: tensors_to_wire(limits.gelu_input),
            gemm_a: tensors_to_wire(limits.gemm_a),
            gemm_c: tensors_to_wire(limits.gemm_c),
            gru_input: tensors_to_wire(limits.gru_input),
            gru_bias: tensors_to_wire(limits.gru_bias),
            gru_output_sequence: tensors_to_wire(limits.gru_output_sequence),
            gru_cell_input: tensors_to_wire(limits.gru_cell_input),
            gru_cell_bias: tensors_to_wire(limits.gru_cell_bias),
            hard_sigmoid_input: tensors_to_wire(limits.hard_sigmoid_input),
            hard_swish_input: tensors_to_wire(limits.hard_swish_input),
            instance_normalization_input: tensors_to_wire(limits.instance_normalization_input),
            instance_normalization_scale: tensors_to_wire(limits.instance_normalization_scale),
            layer_normalization_input: tensors_to_wire(limits.layer_normalization_input),
            leaky_relu_input: tensors_to_wire(limits.leaky_relu_input),
            linear_input: tensors_to_wire(limits.linear_input),
            lstm_input: tensors_to_wire(limits.lstm_input),
            lstm_bias: tensors_to_wire(limits.lstm_bias),
            lstm_output_sequence: tensors_to_wire(limits.lstm_output_sequence),
            lstm_cell_input: tensors_to_wire(limits.lstm_cell_input),
            lstm_cell_bias: tensors_to_wire(limits.lstm_cell_bias),
            matmul_input: tensors_to_wire(limits.matmul_input),
            pad_input: tensors_to_wire(limits.pad_input),
            average_pool2d_input: tensors_to_wire(limits.average_pool2d_input),
            l2_pool2d_input: tensors_to_wire(limits.l2_pool2d_input),
            max_pool2d_input: tensors_to_wire(limits.max_pool2d_input),
            prelu_input: tensors_to_wire(limits.prelu_input),
            quantize_linear_input: tensors_to_wire(limits.quantize_linear_input),
            quantize_linear_zero_point: tensors_to_wire(limits.quantize_linear_zero_point),
            reduce_l1_input: tensors_to_wire(limits.reduce_l1_input),
            reduce_l2_input: tensors_to_wire(limits.reduce_l2_input),
            reduce_log_sum_input: tensors_to_wire(limits.reduce_log_sum_input),
            reduce_log_sum_exp_input: tensors_to_wire(limits.reduce_log_sum_exp_input),
            reduce_max_input: tensors_to_wire(limits.reduce_max_input),
            reduce_mean_input: tensors_to_wire(limits.reduce_mean_input),
            reduce_min_input: tensors_to_wire(limits.reduce_min_input),
            reduce_product_input: tensors_to_wire(limits.reduce_product_input),
            reduce_sum_input: tensors_to_wire(limits.reduce_sum_input),
            reduce_sum_square_input: tensors_to_wire(limits.reduce_sum_square_input),
            relu_input: tensors_to_wire(limits.relu_input),
            resample2d_input: tensors_to_wire(limits.resample2d_input),
            reshape_input: tensors_to_wire(limits.reshape_input),
            reverse_input: tensors_to_wire(limits.reverse_input),
            scatter_elements_input: tensors_to_wire(limits.scatter_elements_input),
            scatter_elements_indices: tensors_to_wire(limits.scatter_elements_indices),
            scatter_nd_input: tensors_to_wire(limits.scatter_nd_input),
            scatter_nd_indices: tensors_to_wire(limits.scatter_nd_indices),
            scatter_nd_updates: tensors_to_wire(limits.scatter_nd_updates),
            sigmoid_input: tensors_to_wire(limits.sigmoid_input),
            slice_input: tensors_to_wire(limits.slice_input),
            softmax_input: tensors_to_wire(limits.softmax_input),
            softplus_input: tensors_to_wire(limits.softplus_input),
            softsign_input: tensors_to_wire(limits.softsign_input),
            split_input: tensors_to_wire(limits.split_input),
            tanh_input: tensors_to_wire(limits.tanh_input),
            tile_input: tensors_to_wire(limits.tile_input),
            transpose_input: tensors_to_wire(limits.transpose_input),
            triangular_input: tensors_to_wire(limits.triangular_input),
            where_condition: tensors_to_wire(limits.where_condition),
            where_value: tensors_to_wire(limits.where_value),
        }
    }

    /// The limits of the mojom `DataTypeLimits`, field by field.
    fn limits_from_wire(limits: &wire::DataTypeLimits) -> DataTypeLimits {
        DataTypeLimits::new(
            tensors_from_wire(&limits.input),
            tensors_from_wire(&limits.constant),
            tensors_from_wire(&limits.arg_min_max_input),
            tensors_from_wire(&limits.arg_min_max_output),
            tensors_from_wire(&limits.batch_normalization_input),
            tensors_from_wire(&limits.batch_normalization_mean),
            tensors_from_wire(&limits.cast_input),
            tensors_from_wire(&limits.clamp_input),
            tensors_from_wire(&limits.concat_inputs),
            tensors_from_wire(&limits.conv2d_input),
            tensors_from_wire(&limits.conv2d_bias),
            tensors_from_wire(&limits.conv_transpose2d_input),
            tensors_from_wire(&limits.conv_transpose2d_bias),
            tensors_from_wire(&limits.cumulative_sum_input),
            tensors_from_wire(&limits.dequantize_linear_input),
            tensors_from_wire(&limits.dequantize_linear_scale),
            tensors_from_wire(&limits.add_input),
            tensors_from_wire(&limits.sub_input),
            tensors_from_wire(&limits.mul_input),
            tensors_from_wire(&limits.div_input),
            tensors_from_wire(&limits.max_input),
            tensors_from_wire(&limits.min_input),
            tensors_from_wire(&limits.pow_input),
            tensors_from_wire(&limits.equal_input),
            tensors_from_wire(&limits.greater_input),
            tensors_from_wire(&limits.greater_or_equal_input),
            tensors_from_wire(&limits.lesser_input),
            tensors_from_wire(&limits.lesser_or_equal_input),
            tensors_from_wire(&limits.not_equal_input),
            tensors_from_wire(&limits.logical_and_input),
            tensors_from_wire(&limits.logical_or_input),
            tensors_from_wire(&limits.logical_xor_input),
            tensors_from_wire(&limits.logical_not_input),
            tensors_from_wire(&limits.is_nan_input),
            tensors_from_wire(&limits.is_infinite_input),
            data_types_from_wire(&limits.logical_output),
            tensors_from_wire(&limits.abs_input),
            tensors_from_wire(&limits.ceil_input),
            tensors_from_wire(&limits.cos_input),
            tensors_from_wire(&limits.erf_input),
            tensors_from_wire(&limits.exp_input),
            tensors_from_wire(&limits.floor_input),
            tensors_from_wire(&limits.identity_input),
            tensors_from_wire(&limits.log_input),
            tensors_from_wire(&limits.neg_input),
            tensors_from_wire(&limits.reciprocal_input),
            tensors_from_wire(&limits.round_even_input),
            tensors_from_wire(&limits.sign_input),
            tensors_from_wire(&limits.sin_input),
            tensors_from_wire(&limits.sqrt_input),
            tensors_from_wire(&limits.tan_input),
            tensors_from_wire(&limits.elu_input),
            tensors_from_wire(&limits.expand_input),
            tensors_from_wire(&limits.gather_input),
            tensors_from_wire(&limits.gather_indices),
            tensors_from_wire(&limits.gather_elements_input),
            tensors_from_wire(&limits.gather_elements_indices),
            tensors_from_wire(&limits.gather_nd_input),
            tensors_from_wire(&limits.gather_nd_indices),
            tensors_from_wire(&limits.gelu_input),
            tensors_from_wire(&limits.gemm_a),
            tensors_from_wire(&limits.gemm_c),
            tensors_from_wire(&limits.gru_input),
            tensors_from_wire(&limits.gru_bias),
            tensors_from_wire(&limits.gru_output_sequence),
            tensors_from_wire(&limits.gru_cell_input),
            tensors_from_wire(&limits.gru_cell_bias),
            tensors_from_wire(&limits.hard_sigmoid_input),
            tensors_from_wire(&limits.hard_swish_input),
            tensors_from_wire(&limits.instance_normalization_input),
            tensors_from_wire(&limits.instance_normalization_scale),
            tensors_from_wire(&limits.layer_normalization_input),
            tensors_from_wire(&limits.leaky_relu_input),
            tensors_from_wire(&limits.linear_input),
            tensors_from_wire(&limits.lstm_input),
            tensors_from_wire(&limits.lstm_bias),
            tensors_from_wire(&limits.lstm_output_sequence),
            tensors_from_wire(&limits.lstm_cell_input),
            tensors_from_wire(&limits.lstm_cell_bias),
            tensors_from_wire(&limits.matmul_input),
            tensors_from_wire(&limits.pad_input),
            tensors_from_wire(&limits.average_pool2d_input),
            tensors_from_wire(&limits.l2_pool2d_input),
            tensors_from_wire(&limits.max_pool2d_input),
            tensors_from_wire(&limits.prelu_input),
            tensors_from_wire(&limits.quantize_linear_input),
            tensors_from_wire(&limits.quantize_linear_zero_point),
            tensors_from_wire(&limits.reduce_l1_input),
            tensors_from_wire(&limits.reduce_l2_input),
            tensors_from_wire(&limits.reduce_log_sum_input),
            tensors_from_wire(&limits.reduce_log_sum_exp_input),
            tensors_from_wire(&limits.reduce_max_input),
            tensors_from_wire(&limits.reduce_mean_input),
            tensors_from_wire(&limits.reduce_min_input),
            tensors_from_wire(&limits.reduce_product_input),
            tensors_from_wire(&limits.reduce_sum_input),
            tensors_from_wire(&limits.reduce_sum_square_input),
            tensors_from_wire(&limits.relu_input),
            tensors_from_wire(&limits.resample2d_input),
            tensors_from_wire(&limits.reshape_input),
            tensors_from_wire(&limits.reverse_input),
            tensors_from_wire(&limits.scatter_elements_input),
            tensors_from_wire(&limits.scatter_elements_indices),
            tensors_from_wire(&limits.scatter_nd_input),
            tensors_from_wire(&limits.scatter_nd_indices),
            tensors_from_wire(&limits.scatter_nd_updates),
            tensors_from_wire(&limits.sigmoid_input),
            tensors_from_wire(&limits.slice_input),
            tensors_from_wire(&limits.softmax_input),
            tensors_from_wire(&limits.softplus_input),
            tensors_from_wire(&limits.softsign_input),
            tensors_from_wire(&limits.split_input),
            tensors_from_wire(&limits.tanh_input),
            tensors_from_wire(&limits.tile_input),
            tensors_from_wire(&limits.transpose_input),
            tensors_from_wire(&limits.triangular_input),
            tensors_from_wire(&limits.where_condition),
            tensors_from_wire(&limits.where_value),
        )
    }

    /// `Basic`: a full table of the properties goes to the mojom struct and back, and
    /// the result equals the input. The C++ test also serializes the message to bytes;
    /// this port checks the struct traits only.
    #[test]
    fn basic() {
        let input = ContextProperties::new(
            InputOperandLayout::Nchw,
            Resample2DAxes::ChannelsFirst,
            BatchNormalizationAxis::ChannelsFirst,
            u64::try_from(i32::MAX).expect("INT_MAX fits in u64"),
            input_limits(),
        );
        let mojom = context_properties_to_mojom(&input, limits_to_wire);
        let decoded = context_properties_from_mojom(mojom);
        let output = ContextProperties::new(
            decoded.input_operand_layout,
            decoded.resample_2d_axes,
            decoded.batch_normalization_axis,
            decoded.tensor_byte_length_limit,
            limits_from_wire(&decoded.data_type_limits),
        );
        assert_eq!(output, input);
    }
}
