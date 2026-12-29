// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/webnn/public/mojom/data_type_limits_mojom_traits.h`.
//!
//! The C++ `StructTraits<DataTypeLimitsDataView, DataTypeLimits>` has one
//! getter per field (for serialization) and one `Read` (for deserialization).
//! The generated `DataTypeLimitsDataView` of the mojom is not in this crate, so
//! it is the trait [`DataTypeLimitsDataView`]: the caller implements the reads
//! of the two field types, by the field name. The getters are the associated
//! functions of [`DataTypeLimitsTraits`], generated from the same field list as
//! the struct.

use services_webnn_s2::supported_data_types::SupportedDataTypes;
use services_webnn_s2::supported_tensors::SupportedTensors;

use crate::data_type_limits::{data_type_limits_fields, DataTypeLimits};

/// The reads of `DataTypeLimitsDataView` that the C++ `Read` calls.
///
/// Each method reads the field called `field` (the snake-case name of the C++
/// member). It returns `None` when the mojo message cannot be converted. C++
/// `Read` then returns false, which closes the pipe. Reads do not go on with an
/// empty value.
pub trait DataTypeLimitsDataView {
    /// Reads a `SupportedTensors` field, such as `ReadInput`.
    fn read_supported_tensors(&self, field: &str) -> Option<SupportedTensors>;
    /// Reads a `SupportedDataTypes` field, such as `ReadLogicalOutput`.
    fn read_supported_data_types(&self, field: &str) -> Option<SupportedDataTypes>;
}

/// Reads one field type from a [`DataTypeLimitsDataView`].
pub trait ReadField: Sized {
    /// Reads the field called `field`.
    fn read_field(data: &dyn DataTypeLimitsDataView, field: &str) -> Option<Self>;
}

impl ReadField for SupportedTensors {
    fn read_field(data: &dyn DataTypeLimitsDataView, field: &str) -> Option<Self> {
        data.read_supported_tensors(field)
    }
}

impl ReadField for SupportedDataTypes {
    fn read_field(data: &dyn DataTypeLimitsDataView, field: &str) -> Option<Self> {
        data.read_supported_data_types(field)
    }
}

/// `StructTraits<webnn::mojom::DataTypeLimitsDataView, webnn::DataTypeLimits>`.
pub struct DataTypeLimitsTraits;

impl DataTypeLimitsTraits {
    /// The getter of `input`.
    pub fn input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.input
    }

    /// The getter of `constant`.
    pub fn constant(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.constant
    }

    /// The getter of `arg_min_max_input`.
    pub fn arg_min_max_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.arg_min_max_input
    }

    /// The getter of `arg_min_max_output`.
    pub fn arg_min_max_output(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.arg_min_max_output
    }

    /// The getter of `batch_normalization_input`.
    pub fn batch_normalization_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.batch_normalization_input
    }

    /// The getter of `batch_normalization_mean`.
    pub fn batch_normalization_mean(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.batch_normalization_mean
    }

    /// The getter of `cast_input`.
    pub fn cast_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.cast_input
    }

    /// The getter of `clamp_input`.
    pub fn clamp_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.clamp_input
    }

    /// The getter of `concat_inputs`.
    pub fn concat_inputs(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.concat_inputs
    }

    /// The getter of `conv2d_input`.
    pub fn conv2d_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.conv2d_input
    }

    /// The getter of `conv2d_bias`.
    pub fn conv2d_bias(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.conv2d_bias
    }

    /// The getter of `conv_transpose2d_input`.
    pub fn conv_transpose2d_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.conv_transpose2d_input
    }

    /// The getter of `conv_transpose2d_bias`.
    pub fn conv_transpose2d_bias(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.conv_transpose2d_bias
    }

    /// The getter of `cumulative_sum_input`.
    pub fn cumulative_sum_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.cumulative_sum_input
    }

    /// The getter of `dequantize_linear_input`.
    pub fn dequantize_linear_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.dequantize_linear_input
    }

    /// The getter of `dequantize_linear_scale`.
    pub fn dequantize_linear_scale(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.dequantize_linear_scale
    }

    /// The getter of `add_input`.
    pub fn add_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.add_input
    }

    /// The getter of `sub_input`.
    pub fn sub_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.sub_input
    }

    /// The getter of `mul_input`.
    pub fn mul_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.mul_input
    }

    /// The getter of `div_input`.
    pub fn div_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.div_input
    }

    /// The getter of `max_input`.
    pub fn max_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.max_input
    }

    /// The getter of `min_input`.
    pub fn min_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.min_input
    }

    /// The getter of `pow_input`.
    pub fn pow_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.pow_input
    }

    /// The getter of `equal_input`.
    pub fn equal_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.equal_input
    }

    /// The getter of `greater_input`.
    pub fn greater_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.greater_input
    }

    /// The getter of `greater_or_equal_input`.
    pub fn greater_or_equal_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.greater_or_equal_input
    }

    /// The getter of `lesser_input`.
    pub fn lesser_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.lesser_input
    }

    /// The getter of `lesser_or_equal_input`.
    pub fn lesser_or_equal_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.lesser_or_equal_input
    }

    /// The getter of `not_equal_input`.
    pub fn not_equal_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.not_equal_input
    }

    /// The getter of `logical_and_input`.
    pub fn logical_and_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.logical_and_input
    }

    /// The getter of `logical_or_input`.
    pub fn logical_or_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.logical_or_input
    }

    /// The getter of `logical_xor_input`.
    pub fn logical_xor_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.logical_xor_input
    }

    /// The getter of `logical_not_input`.
    pub fn logical_not_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.logical_not_input
    }

    /// The getter of `is_nan_input`.
    pub fn is_nan_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.is_nan_input
    }

    /// The getter of `is_infinite_input`.
    pub fn is_infinite_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.is_infinite_input
    }

    /// The getter of `logical_output`.
    pub fn logical_output(data_type_limits: &DataTypeLimits) -> SupportedDataTypes {
        data_type_limits.logical_output
    }

    /// The getter of `abs_input`.
    pub fn abs_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.abs_input
    }

    /// The getter of `ceil_input`.
    pub fn ceil_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.ceil_input
    }

    /// The getter of `cos_input`.
    pub fn cos_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.cos_input
    }

    /// The getter of `erf_input`.
    pub fn erf_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.erf_input
    }

    /// The getter of `exp_input`.
    pub fn exp_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.exp_input
    }

    /// The getter of `floor_input`.
    pub fn floor_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.floor_input
    }

    /// The getter of `identity_input`.
    pub fn identity_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.identity_input
    }

    /// The getter of `log_input`.
    pub fn log_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.log_input
    }

    /// The getter of `neg_input`.
    pub fn neg_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.neg_input
    }

    /// The getter of `reciprocal_input`.
    pub fn reciprocal_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.reciprocal_input
    }

    /// The getter of `round_even_input`.
    pub fn round_even_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.round_even_input
    }

    /// The getter of `sign_input`.
    pub fn sign_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.sign_input
    }

    /// The getter of `sin_input`.
    pub fn sin_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.sin_input
    }

    /// The getter of `sqrt_input`.
    pub fn sqrt_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.sqrt_input
    }

    /// The getter of `tan_input`.
    pub fn tan_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.tan_input
    }

    /// The getter of `elu_input`.
    pub fn elu_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.elu_input
    }

    /// The getter of `expand_input`.
    pub fn expand_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.expand_input
    }

    /// The getter of `gather_input`.
    pub fn gather_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.gather_input
    }

    /// The getter of `gather_indices`.
    pub fn gather_indices(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.gather_indices
    }

    /// The getter of `gather_elements_input`.
    pub fn gather_elements_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.gather_elements_input
    }

    /// The getter of `gather_elements_indices`.
    pub fn gather_elements_indices(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.gather_elements_indices
    }

    /// The getter of `gather_nd_input`.
    pub fn gather_nd_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.gather_nd_input
    }

    /// The getter of `gather_nd_indices`.
    pub fn gather_nd_indices(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.gather_nd_indices
    }

    /// The getter of `gelu_input`.
    pub fn gelu_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.gelu_input
    }

    /// The getter of `gemm_a`.
    pub fn gemm_a(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.gemm_a
    }

    /// The getter of `gemm_c`.
    pub fn gemm_c(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.gemm_c
    }

    /// The getter of `gru_input`.
    pub fn gru_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.gru_input
    }

    /// The getter of `gru_bias`.
    pub fn gru_bias(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.gru_bias
    }

    /// The getter of `gru_output_sequence`.
    pub fn gru_output_sequence(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.gru_output_sequence
    }

    /// The getter of `gru_cell_input`.
    pub fn gru_cell_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.gru_cell_input
    }

    /// The getter of `gru_cell_bias`.
    pub fn gru_cell_bias(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.gru_cell_bias
    }

    /// The getter of `hard_sigmoid_input`.
    pub fn hard_sigmoid_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.hard_sigmoid_input
    }

    /// The getter of `hard_swish_input`.
    pub fn hard_swish_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.hard_swish_input
    }

    /// The getter of `instance_normalization_input`.
    pub fn instance_normalization_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.instance_normalization_input
    }

    /// The getter of `instance_normalization_scale`.
    pub fn instance_normalization_scale(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.instance_normalization_scale
    }

    /// The getter of `layer_normalization_input`.
    pub fn layer_normalization_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.layer_normalization_input
    }

    /// The getter of `leaky_relu_input`.
    pub fn leaky_relu_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.leaky_relu_input
    }

    /// The getter of `linear_input`.
    pub fn linear_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.linear_input
    }

    /// The getter of `lstm_input`.
    pub fn lstm_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.lstm_input
    }

    /// The getter of `lstm_bias`.
    pub fn lstm_bias(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.lstm_bias
    }

    /// The getter of `lstm_output_sequence`.
    pub fn lstm_output_sequence(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.lstm_output_sequence
    }

    /// The getter of `lstm_cell_input`.
    pub fn lstm_cell_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.lstm_cell_input
    }

    /// The getter of `lstm_cell_bias`.
    pub fn lstm_cell_bias(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.lstm_cell_bias
    }

    /// The getter of `matmul_input`.
    pub fn matmul_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.matmul_input
    }

    /// The getter of `pad_input`.
    pub fn pad_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.pad_input
    }

    /// The getter of `average_pool2d_input`.
    pub fn average_pool2d_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.average_pool2d_input
    }

    /// The getter of `l2_pool2d_input`.
    pub fn l2_pool2d_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.l2_pool2d_input
    }

    /// The getter of `max_pool2d_input`.
    pub fn max_pool2d_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.max_pool2d_input
    }

    /// The getter of `prelu_input`.
    pub fn prelu_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.prelu_input
    }

    /// The getter of `quantize_linear_input`.
    pub fn quantize_linear_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.quantize_linear_input
    }

    /// The getter of `quantize_linear_zero_point`.
    pub fn quantize_linear_zero_point(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.quantize_linear_zero_point
    }

    /// The getter of `reduce_l1_input`.
    pub fn reduce_l1_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.reduce_l1_input
    }

    /// The getter of `reduce_l2_input`.
    pub fn reduce_l2_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.reduce_l2_input
    }

    /// The getter of `reduce_log_sum_input`.
    pub fn reduce_log_sum_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.reduce_log_sum_input
    }

    /// The getter of `reduce_log_sum_exp_input`.
    pub fn reduce_log_sum_exp_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.reduce_log_sum_exp_input
    }

    /// The getter of `reduce_max_input`.
    pub fn reduce_max_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.reduce_max_input
    }

    /// The getter of `reduce_mean_input`.
    pub fn reduce_mean_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.reduce_mean_input
    }

    /// The getter of `reduce_min_input`.
    pub fn reduce_min_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.reduce_min_input
    }

    /// The getter of `reduce_product_input`.
    pub fn reduce_product_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.reduce_product_input
    }

    /// The getter of `reduce_sum_input`.
    pub fn reduce_sum_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.reduce_sum_input
    }

    /// The getter of `reduce_sum_square_input`.
    pub fn reduce_sum_square_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.reduce_sum_square_input
    }

    /// The getter of `relu_input`.
    pub fn relu_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.relu_input
    }

    /// The getter of `resample2d_input`.
    pub fn resample2d_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.resample2d_input
    }

    /// The getter of `reshape_input`.
    pub fn reshape_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.reshape_input
    }

    /// The getter of `reverse_input`.
    pub fn reverse_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.reverse_input
    }

    /// The getter of `scatter_elements_input`.
    pub fn scatter_elements_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.scatter_elements_input
    }

    /// The getter of `scatter_elements_indices`.
    pub fn scatter_elements_indices(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.scatter_elements_indices
    }

    /// The getter of `scatter_nd_input`.
    pub fn scatter_nd_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.scatter_nd_input
    }

    /// The getter of `scatter_nd_indices`.
    pub fn scatter_nd_indices(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.scatter_nd_indices
    }

    /// The getter of `scatter_nd_updates`.
    pub fn scatter_nd_updates(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.scatter_nd_updates
    }

    /// The getter of `sigmoid_input`.
    pub fn sigmoid_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.sigmoid_input
    }

    /// The getter of `slice_input`.
    pub fn slice_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.slice_input
    }

    /// The getter of `softmax_input`.
    pub fn softmax_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.softmax_input
    }

    /// The getter of `softplus_input`.
    pub fn softplus_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.softplus_input
    }

    /// The getter of `softsign_input`.
    pub fn softsign_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.softsign_input
    }

    /// The getter of `split_input`.
    pub fn split_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.split_input
    }

    /// The getter of `tanh_input`.
    pub fn tanh_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.tanh_input
    }

    /// The getter of `tile_input`.
    pub fn tile_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.tile_input
    }

    /// The getter of `transpose_input`.
    pub fn transpose_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.transpose_input
    }

    /// The getter of `triangular_input`.
    pub fn triangular_input(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.triangular_input
    }

    /// The getter of `where_condition`.
    pub fn where_condition(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.where_condition
    }

    /// The getter of `where_value`.
    pub fn where_value(data_type_limits: &DataTypeLimits) -> SupportedTensors {
        data_type_limits.where_value
    }
}

macro_rules! define_read {
    ($(($ty:ident, $name:ident)),* $(,)?) => {
        /// `StructTraits::Read`. Reads every field in the order of the C++ code.
        /// The first field that cannot be read makes the whole read fail, and
        /// no partial value is returned.
        pub fn read_data_type_limits(data: &dyn DataTypeLimitsDataView) -> Option<DataTypeLimits> {
            // Struct fields are initialized in the order they are written,
            // which is the order of the C++ `&&` chain.
            Some(DataTypeLimits {
                $(
                    $name: <$ty as ReadField>::read_field(data, stringify!($name))?,
                )*
            })
        }
    };
}

data_type_limits_fields!(define_read);

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use services_webnn_s2::operand_descriptor::OperandDataType;

    use super::*;

    /// A DataView that holds the fields by name. A missing name stands for a
    /// message that cannot be converted.
    #[derive(Default)]
    struct FakeView {
        tensors: HashMap<String, SupportedTensors>,
        data_types: HashMap<String, SupportedDataTypes>,
    }

    impl DataTypeLimitsDataView for FakeView {
        fn read_supported_tensors(&self, field: &str) -> Option<SupportedTensors> {
            self.tensors.get(field).copied()
        }

        fn read_supported_data_types(&self, field: &str) -> Option<SupportedDataTypes> {
            self.data_types.get(field).copied()
        }
    }

    fn full_view() -> FakeView {
        let mut view = FakeView::default();
        let tensors = SupportedTensors {
            data_types: SupportedDataTypes::from_types(&[OperandDataType::Float32]),
            ..SupportedTensors::default()
        };
        let names = [
            "input",
            "constant",
            "arg_min_max_input",
            "arg_min_max_output",
            "batch_normalization_input",
            "batch_normalization_mean",
            "cast_input",
            "clamp_input",
            "concat_inputs",
            "conv2d_input",
            "conv2d_bias",
            "conv_transpose2d_input",
            "conv_transpose2d_bias",
            "cumulative_sum_input",
            "dequantize_linear_input",
            "dequantize_linear_scale",
            "add_input",
            "sub_input",
            "mul_input",
            "div_input",
            "max_input",
            "min_input",
            "pow_input",
            "equal_input",
            "greater_input",
            "greater_or_equal_input",
            "lesser_input",
            "lesser_or_equal_input",
            "not_equal_input",
            "logical_and_input",
            "logical_or_input",
            "logical_xor_input",
            "logical_not_input",
            "is_nan_input",
            "is_infinite_input",
            "abs_input",
            "ceil_input",
            "cos_input",
            "erf_input",
            "exp_input",
            "floor_input",
            "identity_input",
            "log_input",
            "neg_input",
            "reciprocal_input",
            "round_even_input",
            "sign_input",
            "sin_input",
            "sqrt_input",
            "tan_input",
            "elu_input",
            "expand_input",
            "gather_input",
            "gather_indices",
            "gather_elements_input",
            "gather_elements_indices",
            "gather_nd_input",
            "gather_nd_indices",
            "gelu_input",
            "gemm_a",
            "gemm_c",
            "gru_input",
            "gru_bias",
            "gru_output_sequence",
            "gru_cell_input",
            "gru_cell_bias",
            "hard_sigmoid_input",
            "hard_swish_input",
            "instance_normalization_input",
            "instance_normalization_scale",
            "layer_normalization_input",
            "leaky_relu_input",
            "linear_input",
            "lstm_input",
            "lstm_bias",
            "lstm_output_sequence",
            "lstm_cell_input",
            "lstm_cell_bias",
            "matmul_input",
            "pad_input",
            "average_pool2d_input",
            "l2_pool2d_input",
            "max_pool2d_input",
            "prelu_input",
            "quantize_linear_input",
            "quantize_linear_zero_point",
            "reduce_l1_input",
            "reduce_l2_input",
            "reduce_log_sum_input",
            "reduce_log_sum_exp_input",
            "reduce_max_input",
            "reduce_mean_input",
            "reduce_min_input",
            "reduce_product_input",
            "reduce_sum_input",
            "reduce_sum_square_input",
            "relu_input",
            "resample2d_input",
            "reshape_input",
            "reverse_input",
            "scatter_elements_input",
            "scatter_elements_indices",
            "scatter_nd_input",
            "scatter_nd_indices",
            "scatter_nd_updates",
            "sigmoid_input",
            "slice_input",
            "softmax_input",
            "softplus_input",
            "softsign_input",
            "split_input",
            "tanh_input",
            "tile_input",
            "transpose_input",
            "triangular_input",
            "where_condition",
            "where_value",
        ];
        for name in names {
            view.tensors.insert(name.to_string(), tensors);
        }
        view.data_types.insert(
            "logical_output".to_string(),
            SupportedDataTypes::from_types(&[OperandDataType::Uint8]),
        );
        view
    }

    #[test]
    fn read_reads_every_field() {
        let view = full_view();
        let limits = read_data_type_limits(&view).expect("all fields are present");
        assert!(limits.input.data_types.has(OperandDataType::Float32));
        assert!(limits.logical_output.has(OperandDataType::Uint8));
        assert_eq!(
            DataTypeLimitsTraits::logical_output(&limits),
            limits.logical_output
        );
        assert_eq!(DataTypeLimitsTraits::input(&limits), limits.input);
    }

    #[test]
    fn read_fails_when_one_field_is_missing() {
        let mut view = full_view();
        view.tensors.remove("where_value");
        assert_eq!(read_data_type_limits(&view), None);
    }

    #[test]
    fn read_fails_when_logical_output_is_missing() {
        let mut view = full_view();
        view.data_types.clear();
        assert_eq!(read_data_type_limits(&view), None);
    }
}
