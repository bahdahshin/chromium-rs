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
}
