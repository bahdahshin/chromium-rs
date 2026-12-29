// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/webnn/public/cpp/webnn_device_util.cc`.

use chromium_mojom::services::webnn::public::mojom::webnn_device::Device;

const DEVICE_TYPE_CPU: &str = "CPU";
const DEVICE_TYPE_GPU: &str = "GPU";
const DEVICE_TYPE_NPU: &str = "NPU";

/// Returns a human-readable name ("CPU", "GPU" or "NPU") for `device_type`.
pub fn device_type_to_string(device_type: Device) -> &'static str {
    match device_type {
        Device::kCpu => DEVICE_TYPE_CPU,
        Device::kGpu => DEVICE_TYPE_GPU,
        Device::kNpu => DEVICE_TYPE_NPU,
    }
}

/// Inverse of [`device_type_to_string`]. Returns `None` if `value` does not
/// match a known device type.
pub fn device_type_from_string(value: &str) -> Option<Device> {
    if value == DEVICE_TYPE_CPU {
        return Some(Device::kCpu);
    }
    if value == DEVICE_TYPE_GPU {
        return Some(Device::kGpu);
    }
    if value == DEVICE_TYPE_NPU {
        return Some(Device::kNpu);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_type_round_trip() {
        for device in Device::ALL {
            assert_eq!(
                device_type_from_string(device_type_to_string(*device)),
                Some(*device)
            );
        }
        assert_eq!(device_type_from_string("cpu"), None);
        assert_eq!(device_type_from_string(""), None);
    }
}
