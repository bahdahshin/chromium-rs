// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/output_device_info.h` and `output_device_info.cc`: the
//! status and the parameters of an audio output device.

use media_base_s1::audio_parameters::AudioParameters;

/// `OutputDeviceStatus`. The values are reported to UMA, so they do not change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputDeviceStatus {
    /// The device is OK.
    Ok = 0,
    /// The device was not found.
    ErrorNotFound = 1,
    /// The device is not authorized.
    ErrorNotAuthorized = 2,
    /// The request for the device timed out.
    ErrorTimedOut = 3,
    /// An internal error.
    ErrorInternal = 4,
}

/// `OUTPUT_DEVICE_STATUS_MAX`.
pub const OUTPUT_DEVICE_STATUS_MAX: OutputDeviceStatus = OutputDeviceStatus::ErrorInternal;

/// `OutputDeviceStatusCB`.
pub type OutputDeviceStatusCb = Box<dyn FnOnce(OutputDeviceStatus)>;

/// `media::OutputDeviceInfo`.
#[derive(Debug, Clone)]
pub struct OutputDeviceInfo {
    /// The device ID. The device list of the system gives it as text.
    device_id: String,
    device_status: OutputDeviceStatus,
    output_params: AudioParameters,
}

impl Default for OutputDeviceInfo {
    /// `OutputDeviceInfo()`: "no info available", which is an internal error.
    fn default() -> Self {
        Self::from_status(OutputDeviceStatus::ErrorInternal)
    }
}

impl OutputDeviceInfo {
    /// `OutputDeviceInfo(device_status)`: an error status, with no device ID
    /// and unavailable parameters.
    pub fn from_status(device_status: OutputDeviceStatus) -> Self {
        Self::new(
            String::new(),
            device_status,
            AudioParameters::unavailable_device_params(),
        )
    }

    /// `OutputDeviceInfo(device_id, device_status, output_params)`.
    pub fn new(
        device_id: String,
        device_status: OutputDeviceStatus,
        output_params: AudioParameters,
    ) -> Self {
        Self {
            device_id,
            device_status,
            output_params,
        }
    }

    /// `OutputDeviceInfo::device_id`.
    pub fn device_id(&self) -> &str {
        &self.device_id
    }

    /// `OutputDeviceInfo::device_status`.
    pub fn device_status(&self) -> OutputDeviceStatus {
        self.device_status
    }

    /// `OutputDeviceInfo::output_params`. Its value is not defined if the
    /// status is not [`OutputDeviceStatus::Ok`].
    pub fn output_params(&self) -> &AudioParameters {
        &self.output_params
    }

    /// `OutputDeviceInfo::AsHumanReadableString`: for debugging and tests. The
    /// status is shown as its number, as the C++ stream shows an enum.
    pub fn as_human_readable_string(&self) -> String {
        format!(
            "device_id: {} device_status: {} output_params: [ {} ]",
            self.device_id(),
            self.device_status as i32,
            self.output_params().as_human_readable_string()
        )
    }
}
