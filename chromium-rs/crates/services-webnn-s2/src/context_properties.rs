// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/webnn/public/cpp/context_properties.{h,cc}`.
//!
//! The C++ `DataTypeLimits` is a type parameter `L` here. The caller passes the
//! type that it uses for it (the mojom `DataTypeLimits` of `chromium-mojom`).
//! The C++ copy and move operations are the derived `Clone`.

/// `webnn::InputOperandLayout`. The layout of the input tensor: N is the batch,
/// C the channels, H the height and W the width.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum InputOperandLayout {
    /// `kNchw`.
    #[default]
    Nchw,
    /// `kNhwc`.
    Nhwc,
}

/// `webnn::Resample2DAxes`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Resample2DAxes {
    /// `kAny`.
    #[default]
    Any,
    /// `kChannelsFirst`.
    ChannelsFirst,
    /// `kChannelsLast`.
    ChannelsLast,
}

/// `webnn::BatchNormalizationAxis`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BatchNormalizationAxis {
    /// `kAny`.
    #[default]
    Any,
    /// `kChannelsFirst`.
    ChannelsFirst,
}

/// `webnn::ContextProperties`: what a context can do.
#[derive(Clone, Debug)]
pub struct ContextProperties<L> {
    pub input_operand_layout: InputOperandLayout,
    pub resample_2d_axes: Resample2DAxes,
    pub batch_normalization_axis: BatchNormalizationAxis,
    pub tensor_byte_length_limit: u64,
    pub data_type_limits: L,
}

impl<L> ContextProperties<L> {
    /// `ContextProperties(input_operand_layout, resample_2d_axes,
    /// batch_normalization_axis, tensor_byte_length_limit, data_type_limits)`.
    pub fn new(
        input_operand_layout: InputOperandLayout,
        resample_2d_axes: Resample2DAxes,
        batch_normalization_axis: BatchNormalizationAxis,
        tensor_byte_length_limit: u64,
        data_type_limits: L,
    ) -> Self {
        Self {
            input_operand_layout,
            resample_2d_axes,
            batch_normalization_axis,
            tensor_byte_length_limit,
            data_type_limits,
        }
    }

    /// `ContextProperties(mojo::DefaultConstruct::Tag)`. Only `data_type_limits`
    /// is given. The C++ leaves the other fields uninitialized; here they are the
    /// first enumerator of each enum, and a limit of zero.
    pub fn default_construct(data_type_limits: L) -> Self {
        Self {
            input_operand_layout: InputOperandLayout::default(),
            resample_2d_axes: Resample2DAxes::default(),
            batch_normalization_axis: BatchNormalizationAxis::default(),
            tensor_byte_length_limit: 0,
            data_type_limits,
        }
    }
}

/// `operator==(const ContextProperties&, const ContextProperties&)`.
///
/// As in the C++, `batch_normalization_axis` is not compared.
impl<L: PartialEq> PartialEq for ContextProperties<L> {
    fn eq(&self, other: &Self) -> bool {
        self.input_operand_layout == other.input_operand_layout
            && self.resample_2d_axes == other.resample_2d_axes
            && self.tensor_byte_length_limit == other.tensor_byte_length_limit
            && self.data_type_limits == other.data_type_limits
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equality_ignores_batch_normalization_axis() {
        let a = ContextProperties::new(
            InputOperandLayout::Nhwc,
            Resample2DAxes::ChannelsLast,
            BatchNormalizationAxis::Any,
            1024,
            7u8,
        );
        let mut b = a.clone();
        b.batch_normalization_axis = BatchNormalizationAxis::ChannelsFirst;
        assert_eq!(a, b);
        b.tensor_byte_length_limit = 1025;
        assert_ne!(a, b);
    }

    #[test]
    fn equality_compares_layout_axes_limit_and_limits() {
        let a = ContextProperties::new(
            InputOperandLayout::Nchw,
            Resample2DAxes::Any,
            BatchNormalizationAxis::Any,
            16,
            3u8,
        );
        let mut b = a.clone();
        b.input_operand_layout = InputOperandLayout::Nhwc;
        assert_ne!(a, b);
        let mut c = a.clone();
        c.resample_2d_axes = Resample2DAxes::ChannelsFirst;
        assert_ne!(a, c);
        let mut d = a.clone();
        d.data_type_limits = 4;
        assert_ne!(a, d);
    }

    #[test]
    fn default_construct_keeps_only_the_limits() {
        let props = ContextProperties::default_construct(9u8);
        assert_eq!(props.input_operand_layout, InputOperandLayout::Nchw);
        assert_eq!(props.resample_2d_axes, Resample2DAxes::Any);
        assert_eq!(props.batch_normalization_axis, BatchNormalizationAxis::Any);
        assert_eq!(props.tensor_byte_length_limit, 0);
        assert_eq!(props.data_type_limits, 9);
    }
}
