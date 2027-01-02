// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gpu/vulkan/vulkan_crash_keys.h` and `.cc`.
//!
//! The crash keys that hold the Vulkan API version and the device details.

use components_crash_s1::crash_key::CrashKeyString;

/// `VK_MAX_PHYSICAL_DEVICE_NAME_SIZE` from the Vulkan headers.
pub const VK_MAX_PHYSICAL_DEVICE_NAME_SIZE: usize = 256;

/// `gpu::crash_keys::vulkan_api_version`.
pub static VULKAN_API_VERSION: CrashKeyString<16> = CrashKeyString::new("vulkan-api-version");
/// `gpu::crash_keys::vulkan_device_api_version`.
pub static VULKAN_DEVICE_API_VERSION: CrashKeyString<16> =
    CrashKeyString::new("vulkan-device-api-version");
/// `gpu::crash_keys::vulkan_device_driver_version`.
pub static VULKAN_DEVICE_DRIVER_VERSION: CrashKeyString<16> =
    CrashKeyString::new("vulkan-device-driver-version");
/// `gpu::crash_keys::vulkan_device_vendor_id`.
pub static VULKAN_DEVICE_VENDOR_ID: CrashKeyString<16> =
    CrashKeyString::new("vulkan-device-vendor-id");
/// `gpu::crash_keys::vulkan_device_id`.
pub static VULKAN_DEVICE_ID: CrashKeyString<16> = CrashKeyString::new("vulkan-device-id");
/// `gpu::crash_keys::vulkan_device_type`.
pub static VULKAN_DEVICE_TYPE: CrashKeyString<16> = CrashKeyString::new("vulkan-device-type");
/// `gpu::crash_keys::vulkan_device_name`.
pub static VULKAN_DEVICE_NAME: CrashKeyString<VK_MAX_PHYSICAL_DEVICE_NAME_SIZE> =
    CrashKeyString::new("vulkan-device-name");

#[cfg(test)]
mod tests {
    use super::*;
    use components_crash_s1::crash_key::Annotation;

    #[test]
    fn names_match_the_cpp_keys() {
        assert_eq!(VULKAN_API_VERSION.name(), "vulkan-api-version");
        assert_eq!(
            VULKAN_DEVICE_API_VERSION.name(),
            "vulkan-device-api-version"
        );
        assert_eq!(
            VULKAN_DEVICE_DRIVER_VERSION.name(),
            "vulkan-device-driver-version"
        );
        assert_eq!(VULKAN_DEVICE_VENDOR_ID.name(), "vulkan-device-vendor-id");
        assert_eq!(VULKAN_DEVICE_ID.name(), "vulkan-device-id");
        assert_eq!(VULKAN_DEVICE_TYPE.name(), "vulkan-device-type");
        assert_eq!(VULKAN_DEVICE_NAME.name(), "vulkan-device-name");
    }
}
