// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/webnn/ort/ort_data_type.h` and `ort_data_type.cc`: the
//! conversions between WebNN and ONNX Runtime data types, device types and
//! shapes.
//!
//! The ONNX Runtime C API header (`onnxruntime_c_api.h`, from the Windows App
//! SDK) is not in the source tree, so the values of [`OnnxTensorElementDataType`]
//! and [`OrtHardwareDeviceType`] are typed from the ONNX `TensorProto.DataType`
//! and ONNX Runtime enum definitions. They were not compared with the header.
//! Only the names are used by the conversions, so the numbers matter only where
//! they are passed to ONNX Runtime.

use chromium_mojom::services::webnn::public::mojom::webnn_device::Device;
use services_webnn_s2::operand_descriptor::OperandDataType;

/// `ONNXTensorElementDataType`. A newtype over the C enum, so that a value from
/// ONNX Runtime that is not listed here is representable, as it is in C++.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct OnnxTensorElementDataType(pub i32);

impl OnnxTensorElementDataType {
    /// `ONNX_TENSOR_ELEMENT_DATA_TYPE_FLOAT`.
    pub const FLOAT: Self = Self(1);
    /// `ONNX_TENSOR_ELEMENT_DATA_TYPE_UINT8`.
    pub const UINT8: Self = Self(2);
    /// `ONNX_TENSOR_ELEMENT_DATA_TYPE_INT8`.
    pub const INT8: Self = Self(3);
    /// `ONNX_TENSOR_ELEMENT_DATA_TYPE_INT32`.
    pub const INT32: Self = Self(6);
    /// `ONNX_TENSOR_ELEMENT_DATA_TYPE_INT64`.
    pub const INT64: Self = Self(7);
    /// `ONNX_TENSOR_ELEMENT_DATA_TYPE_FLOAT16`.
    pub const FLOAT16: Self = Self(10);
    /// `ONNX_TENSOR_ELEMENT_DATA_TYPE_UINT32`.
    pub const UINT32: Self = Self(12);
    /// `ONNX_TENSOR_ELEMENT_DATA_TYPE_UINT64`.
    pub const UINT64: Self = Self(13);
    /// `ONNX_TENSOR_ELEMENT_DATA_TYPE_UINT4`.
    pub const UINT4: Self = Self(21);
    /// `ONNX_TENSOR_ELEMENT_DATA_TYPE_INT4`.
    pub const INT4: Self = Self(22);
}

/// `OrtHardwareDeviceType`. A newtype over the C enum, as above.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct OrtHardwareDeviceType(pub i32);

impl OrtHardwareDeviceType {
    /// `OrtHardwareDeviceType_CPU`.
    pub const CPU: Self = Self(0);
    /// `OrtHardwareDeviceType_GPU`.
    pub const GPU: Self = Self(1);
    /// `OrtHardwareDeviceType_NPU`.
    pub const NPU: Self = Self(2);
}

/// `WebnnToOnnxDataType`: the ONNX element type of a WebNN operand type.
pub fn webnn_to_onnx_data_type(data_type: OperandDataType) -> OnnxTensorElementDataType {
    match data_type {
        OperandDataType::Float32 => OnnxTensorElementDataType::FLOAT,
        OperandDataType::Float16 => OnnxTensorElementDataType::FLOAT16,
        OperandDataType::Int32 => OnnxTensorElementDataType::INT32,
        OperandDataType::Uint32 => OnnxTensorElementDataType::UINT32,
        OperandDataType::Int64 => OnnxTensorElementDataType::INT64,
        OperandDataType::Uint64 => OnnxTensorElementDataType::UINT64,
        OperandDataType::Int8 => OnnxTensorElementDataType::INT8,
        OperandDataType::Uint8 => OnnxTensorElementDataType::UINT8,
        OperandDataType::Int4 => OnnxTensorElementDataType::INT4,
        OperandDataType::Uint4 => OnnxTensorElementDataType::UINT4,
    }
}

/// `OnnxToWebnnDataType`: the WebNN operand type of an ONNX element type.
/// `None` for an ONNX type that WebNN does not have.
pub fn onnx_to_webnn_data_type(onnx_type: OnnxTensorElementDataType) -> Option<OperandDataType> {
    match onnx_type {
        OnnxTensorElementDataType::FLOAT => Some(OperandDataType::Float32),
        OnnxTensorElementDataType::FLOAT16 => Some(OperandDataType::Float16),
        OnnxTensorElementDataType::INT32 => Some(OperandDataType::Int32),
        OnnxTensorElementDataType::UINT32 => Some(OperandDataType::Uint32),
        OnnxTensorElementDataType::INT64 => Some(OperandDataType::Int64),
        OnnxTensorElementDataType::UINT64 => Some(OperandDataType::Uint64),
        OnnxTensorElementDataType::INT8 => Some(OperandDataType::Int8),
        OnnxTensorElementDataType::UINT8 => Some(OperandDataType::Uint8),
        OnnxTensorElementDataType::INT4 => Some(OperandDataType::Int4),
        OnnxTensorElementDataType::UINT4 => Some(OperandDataType::Uint4),
        _ => None,
    }
}

/// `WebnnToOrtDeviceType`: the ONNX Runtime device type of a WebNN device.
pub fn webnn_to_ort_device_type(device_type: Device) -> OrtHardwareDeviceType {
    match device_type {
        Device::kCpu => OrtHardwareDeviceType::CPU,
        Device::kGpu => OrtHardwareDeviceType::GPU,
        Device::kNpu => OrtHardwareDeviceType::NPU,
    }
}

/// `OrtToWebnnDeviceType`: the WebNN device of an ONNX Runtime device type.
///
/// # Panics
///
/// Panics on a device type that ONNX Runtime does not define, as the C++
/// `NOTREACHED()` does.
pub fn ort_to_webnn_device_type(device_type: OrtHardwareDeviceType) -> Device {
    match device_type {
        OrtHardwareDeviceType::CPU => Device::kCpu,
        OrtHardwareDeviceType::GPU => Device::kGpu,
        OrtHardwareDeviceType::NPU => Device::kNpu,
        other => panic!("NOTREACHED: unknown ONNX Runtime device type {}", other.0),
    }
}

/// `WebnnToOnnxShape`: the dimensions of a WebNN shape, as ONNX dimensions.
pub fn webnn_to_onnx_shape(shape: &[u32]) -> Vec<i64> {
    shape.iter().map(|&dim| i64::from(dim)).collect()
}

/// `OnnxToWebnnShape`: the dimensions of an ONNX shape, as WebNN dimensions.
/// `None` if a dimension does not fit in a `u32`, which includes a negative
/// dimension.
pub fn onnx_to_webnn_shape(shape: &[i64]) -> Option<Vec<u32>> {
    let mut new_shape = Vec::with_capacity(shape.len());
    for &dim in shape {
        new_shape.push(u32::try_from(dim).ok()?);
    }
    Some(new_shape)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_webnn_type_maps_to_an_onnx_type_that_maps_back() {
        let types = [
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
        for data_type in types {
            assert_eq!(
                onnx_to_webnn_data_type(webnn_to_onnx_data_type(data_type)),
                Some(data_type)
            );
        }
    }

    #[test]
    fn unknown_onnx_types_have_no_webnn_type() {
        assert_eq!(onnx_to_webnn_data_type(OnnxTensorElementDataType(0)), None);
        assert_eq!(onnx_to_webnn_data_type(OnnxTensorElementDataType(-1)), None);
    }

    #[test]
    fn devices_map_both_ways() {
        assert_eq!(
            webnn_to_ort_device_type(Device::kCpu),
            OrtHardwareDeviceType::CPU
        );
        assert_eq!(
            webnn_to_ort_device_type(Device::kGpu),
            OrtHardwareDeviceType::GPU
        );
        assert_eq!(
            webnn_to_ort_device_type(Device::kNpu),
            OrtHardwareDeviceType::NPU
        );
        assert_eq!(
            ort_to_webnn_device_type(OrtHardwareDeviceType::CPU),
            Device::kCpu
        );
        assert_eq!(
            ort_to_webnn_device_type(OrtHardwareDeviceType::GPU),
            Device::kGpu
        );
        assert_eq!(
            ort_to_webnn_device_type(OrtHardwareDeviceType::NPU),
            Device::kNpu
        );
    }

    #[test]
    fn shapes_convert_both_ways() {
        assert_eq!(
            webnn_to_onnx_shape(&[2, 3, u32::MAX]),
            vec![2, 3, i64::from(u32::MAX)]
        );
        assert_eq!(
            onnx_to_webnn_shape(&[2, 0, 4_294_967_295]),
            Some(vec![2, 0, u32::MAX])
        );
        assert_eq!(onnx_to_webnn_shape(&[2, 4_294_967_296]), None);
        assert_eq!(onnx_to_webnn_shape(&[-1]), None);
        assert_eq!(onnx_to_webnn_shape(&[]), Some(Vec::new()));
    }
}
