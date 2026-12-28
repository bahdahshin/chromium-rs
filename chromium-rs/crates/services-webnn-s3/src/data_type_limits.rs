// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/webnn/public/cpp/data_type_limits.{h,cc}`.
//!
//! The C++ X-macro `WEBNN_DATA_TYPE_LIMITS_FIELDS` is kept as the macro
//! [`data_type_limits_fields!`]. It calls another macro with the list of
//! `(type, name)` pairs, in declaration order. The struct, the constructor, the
//! removal of a data type and the mojo traits are generated from that one list.

use services_webnn_s2::operand_descriptor::OperandDataType;
use services_webnn_s2::supported_data_types::SupportedDataTypes;
use services_webnn_s2::supported_tensors::SupportedTensors;

/// Calls `$callback!` with every `(type, name)` field of `DataTypeLimits`, in
/// declaration order. This is `WEBNN_DATA_TYPE_LIMITS_FIELDS`.
macro_rules! data_type_limits_fields {
    ($callback:ident) => {
        $callback! {
            (SupportedTensors, input),
            (SupportedTensors, constant),
            (SupportedTensors, arg_min_max_input),
            (SupportedTensors, arg_min_max_output),
            (SupportedTensors, batch_normalization_input),
            (SupportedTensors, batch_normalization_mean),
            (SupportedTensors, cast_input),
            (SupportedTensors, clamp_input),
            (SupportedTensors, concat_inputs),
            (SupportedTensors, conv2d_input),
            (SupportedTensors, conv2d_bias),
            (SupportedTensors, conv_transpose2d_input),
            (SupportedTensors, conv_transpose2d_bias),
            (SupportedTensors, cumulative_sum_input),
            (SupportedTensors, dequantize_linear_input),
            (SupportedTensors, dequantize_linear_scale),
            (SupportedTensors, add_input),
            (SupportedTensors, sub_input),
            (SupportedTensors, mul_input),
            (SupportedTensors, div_input),
            (SupportedTensors, max_input),
            (SupportedTensors, min_input),
            (SupportedTensors, pow_input),
            (SupportedTensors, equal_input),
            (SupportedTensors, greater_input),
            (SupportedTensors, greater_or_equal_input),
            (SupportedTensors, lesser_input),
            (SupportedTensors, lesser_or_equal_input),
            (SupportedTensors, not_equal_input),
            (SupportedTensors, logical_and_input),
            (SupportedTensors, logical_or_input),
            (SupportedTensors, logical_xor_input),
            (SupportedTensors, logical_not_input),
            (SupportedTensors, is_nan_input),
            (SupportedTensors, is_infinite_input),
            (SupportedDataTypes, logical_output),
            (SupportedTensors, abs_input),
            (SupportedTensors, ceil_input),
            (SupportedTensors, cos_input),
            (SupportedTensors, erf_input),
            (SupportedTensors, exp_input),
            (SupportedTensors, floor_input),
            (SupportedTensors, identity_input),
            (SupportedTensors, log_input),
            (SupportedTensors, neg_input),
            (SupportedTensors, reciprocal_input),
            (SupportedTensors, round_even_input),
            (SupportedTensors, sign_input),
            (SupportedTensors, sin_input),
            (SupportedTensors, sqrt_input),
            (SupportedTensors, tan_input),
            (SupportedTensors, elu_input),
            (SupportedTensors, expand_input),
            (SupportedTensors, gather_input),
            (SupportedTensors, gather_indices),
            (SupportedTensors, gather_elements_input),
            (SupportedTensors, gather_elements_indices),
            (SupportedTensors, gather_nd_input),
            (SupportedTensors, gather_nd_indices),
            (SupportedTensors, gelu_input),
            (SupportedTensors, gemm_a),
            (SupportedTensors, gemm_c),
            (SupportedTensors, gru_input),
            (SupportedTensors, gru_bias),
            (SupportedTensors, gru_output_sequence),
            (SupportedTensors, gru_cell_input),
            (SupportedTensors, gru_cell_bias),
            (SupportedTensors, hard_sigmoid_input),
            (SupportedTensors, hard_swish_input),
            (SupportedTensors, instance_normalization_input),
            (SupportedTensors, instance_normalization_scale),
            (SupportedTensors, layer_normalization_input),
            (SupportedTensors, leaky_relu_input),
            (SupportedTensors, linear_input),
            (SupportedTensors, lstm_input),
            (SupportedTensors, lstm_bias),
            (SupportedTensors, lstm_output_sequence),
            (SupportedTensors, lstm_cell_input),
            (SupportedTensors, lstm_cell_bias),
            (SupportedTensors, matmul_input),
            (SupportedTensors, pad_input),
            (SupportedTensors, average_pool2d_input),
            (SupportedTensors, l2_pool2d_input),
            (SupportedTensors, max_pool2d_input),
            (SupportedTensors, prelu_input),
            (SupportedTensors, quantize_linear_input),
            (SupportedTensors, quantize_linear_zero_point),
            (SupportedTensors, reduce_l1_input),
            (SupportedTensors, reduce_l2_input),
            (SupportedTensors, reduce_log_sum_input),
            (SupportedTensors, reduce_log_sum_exp_input),
            (SupportedTensors, reduce_max_input),
            (SupportedTensors, reduce_mean_input),
            (SupportedTensors, reduce_min_input),
            (SupportedTensors, reduce_product_input),
            (SupportedTensors, reduce_sum_input),
            (SupportedTensors, reduce_sum_square_input),
            (SupportedTensors, relu_input),
            (SupportedTensors, resample2d_input),
            (SupportedTensors, reshape_input),
            (SupportedTensors, reverse_input),
            (SupportedTensors, scatter_elements_input),
            (SupportedTensors, scatter_elements_indices),
            (SupportedTensors, scatter_nd_input),
            (SupportedTensors, scatter_nd_indices),
            (SupportedTensors, scatter_nd_updates),
            (SupportedTensors, sigmoid_input),
            (SupportedTensors, slice_input),
            (SupportedTensors, softmax_input),
            (SupportedTensors, softplus_input),
            (SupportedTensors, softsign_input),
            (SupportedTensors, split_input),
            (SupportedTensors, tanh_input),
            (SupportedTensors, tile_input),
            (SupportedTensors, transpose_input),
            (SupportedTensors, triangular_input),
            (SupportedTensors, where_condition),
            (SupportedTensors, where_value),
        }
    };
}
pub(crate) use data_type_limits_fields;

/// Every operand data type, in the order of the C++ enum. Used to iterate over
/// a `SupportedDataTypes` set in the same order as `base::EnumSet`.
pub const ALL_OPERAND_DATA_TYPES: [OperandDataType; 10] = [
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

/// `SupportedDataTypes::Remove`. The set type of `services-webnn-s2` has no
/// removal, so the types that stay are intersected in.
pub fn remove_data_type_from_set(set: &mut SupportedDataTypes, data_type: OperandDataType) {
    let kept: Vec<OperandDataType> = ALL_OPERAND_DATA_TYPES
        .iter()
        .copied()
        .filter(|candidate| *candidate != data_type)
        .collect();
    set.retain_all(SupportedDataTypes::from_types(&kept));
}

/// The per-field overloads of `RemoveDataTypeFromField` in the C++ `.cc`.
pub trait RemoveDataTypeFromField {
    /// Removes `data_type` from this field.
    fn remove_data_type_from_field(&mut self, data_type: OperandDataType);
}

impl RemoveDataTypeFromField for SupportedTensors {
    fn remove_data_type_from_field(&mut self, data_type: OperandDataType) {
        remove_data_type_from_set(&mut self.data_types, data_type);
    }
}

impl RemoveDataTypeFromField for SupportedDataTypes {
    fn remove_data_type_from_field(&mut self, data_type: OperandDataType) {
        remove_data_type_from_set(self, data_type);
    }
}

macro_rules! define_struct {
    ($(($ty:ident, $name:ident)),* $(,)?) => {
        /// `webnn::DataTypeLimits`: the supported data types and ranks of each
        /// operand of each operator.
        #[derive(Clone, Debug, Default, PartialEq, Eq)]
        pub struct DataTypeLimits {
            $(
                #[doc = concat!("The limits of `", stringify!($name), "`.")]
                pub $name: $ty,
            )*
        }
    };
}
data_type_limits_fields!(define_struct);

macro_rules! define_new {
    ($(($ty:ident, $name:ident)),* $(,)?) => {
        /// Constructs limits from one value per field, in the order of
        /// [`data_type_limits_fields!`]. This is the C++ parameter constructor.
        #[allow(clippy::too_many_arguments)]
        pub fn new($($name: $ty),*) -> Self {
            Self { $($name),* }
        }
    };
}

macro_rules! define_remove_data_type {
    ($(($ty:ident, $name:ident)),* $(,)?) => {
        /// `RemoveDataType`: removes `data_type` from every operand's supported
        /// data type set. Used by backends whose delegate cannot handle a given
        /// data type.
        pub fn remove_data_type(&mut self, data_type: OperandDataType) {
            $(
                RemoveDataTypeFromField::remove_data_type_from_field(
                    &mut self.$name,
                    data_type,
                );
            )*
        }
    };
}

impl DataTypeLimits {
    data_type_limits_fields!(define_new);

    /// `output()`: the output supported data types are the same as the inputs.
    pub fn output(&self) -> SupportedTensors {
        self.input
    }

    data_type_limits_fields!(define_remove_data_type);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tensors(types: &[OperandDataType]) -> SupportedTensors {
        SupportedTensors {
            data_types: SupportedDataTypes::from_types(types),
            ..SupportedTensors::default()
        }
    }

    #[test]
    fn default_has_no_types() {
        let limits = DataTypeLimits::default();
        assert_eq!(limits.input, SupportedTensors::default());
        assert_eq!(limits.logical_output, SupportedDataTypes::default());
    }

    #[test]
    fn output_is_input() {
        let limits = DataTypeLimits {
            input: tensors(&[OperandDataType::Float32]),
            ..DataTypeLimits::default()
        };
        assert_eq!(limits.output(), limits.input);
    }

    #[test]
    fn remove_data_type_removes_from_every_field() {
        let mut limits = DataTypeLimits {
            input: tensors(&[OperandDataType::Float32, OperandDataType::Int64]),
            logical_output: SupportedDataTypes::from_types(&[
                OperandDataType::Uint8,
                OperandDataType::Int64,
            ]),
            ..DataTypeLimits::default()
        };
        limits.remove_data_type(OperandDataType::Int64);
        assert!(limits.input.data_types.has(OperandDataType::Float32));
        assert!(!limits.input.data_types.has(OperandDataType::Int64));
        assert!(limits.logical_output.has(OperandDataType::Uint8));
        assert!(!limits.logical_output.has(OperandDataType::Int64));
    }
}
