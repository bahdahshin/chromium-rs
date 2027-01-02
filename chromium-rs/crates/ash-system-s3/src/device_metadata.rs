// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/quick_pair/repository/fast_pair/device_metadata.{h,cc}`.
//!
//! The `nearby::fastpair` messages are not in `chromium-proto`, so the
//! response and the device are taken as traits that the caller implements.

use content_common_s1::quick_pair_device::DeviceFastPairVersion;
use ui_gfx_s1::image::Image;

/// The fields of `nearby::fastpair::GetObservedDeviceResponse` that this file
/// reads.
pub trait ObservedDeviceResponse {
    type Device;

    /// `GetObservedDeviceResponse::device()`.
    fn device(&self) -> &Self::Device;
}

/// The fields of `nearby::fastpair::Device` that this file reads.
pub trait FastPairDevice {
    /// `anti_spoofing_key_pair().public_key()`. Empty if it is not set.
    fn anti_spoofing_public_key(&self) -> &[u8];
}

/// Thin wrapper around the decoded metadata of a Fast Pair device.
pub struct DeviceMetadata<R> {
    response: R,
    image: Image,
}

impl<R> DeviceMetadata<R>
where
    R: ObservedDeviceResponse,
    R::Device: FastPairDevice,
{
    pub fn new(response: R, image: Image) -> Self {
        Self { response, image }
    }

    /// The details of the device.
    pub fn get_details(&self) -> &R::Device {
        self.response.device()
    }

    /// Fast Pair v2 introduced anti-spoofing keys, so a device without one is v1.
    pub fn infer_fast_pair_version(&self) -> DeviceFastPairVersion {
        if self.get_details().anti_spoofing_public_key().is_empty() {
            return DeviceFastPairVersion::V1;
        }
        DeviceFastPairVersion::HigherThanV1
    }

    pub fn image(&self) -> &Image {
        &self.image
    }

    pub fn response(&self) -> &R {
        &self.response
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Device {
        anti_spoofing_public_key: Vec<u8>,
    }

    impl FastPairDevice for Device {
        fn anti_spoofing_public_key(&self) -> &[u8] {
            &self.anti_spoofing_public_key
        }
    }

    struct Response {
        device: Device,
    }

    impl ObservedDeviceResponse for Response {
        type Device = Device;

        fn device(&self) -> &Device {
            &self.device
        }
    }

    #[test]
    fn device_without_anti_spoofing_key_is_v1() {
        let metadata = DeviceMetadata::new(
            Response {
                device: Device {
                    anti_spoofing_public_key: Vec::new(),
                },
            },
            Image::default(),
        );
        assert_eq!(
            metadata.infer_fast_pair_version(),
            DeviceFastPairVersion::V1
        );
    }

    #[test]
    fn device_with_anti_spoofing_key_is_higher_than_v1() {
        let metadata = DeviceMetadata::new(
            Response {
                device: Device {
                    anti_spoofing_public_key: vec![1, 2, 3],
                },
            },
            Image::default(),
        );
        assert_eq!(
            metadata.infer_fast_pair_version(),
            DeviceFastPairVersion::HigherThanV1
        );
        assert_eq!(
            metadata.get_details().anti_spoofing_public_key(),
            &[1, 2, 3]
        );
    }
}
