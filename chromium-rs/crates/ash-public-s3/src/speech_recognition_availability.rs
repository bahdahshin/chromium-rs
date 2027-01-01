// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/public/cpp/projector/speech_recognition_availability.h` and `.cc`.

/// Whether on-device speech recognition (SODA) is available.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum OnDeviceRecognitionAvailability {
    /// The device does not support SODA (Speech on Device API).
    SodaNotAvailable = 0,
    /// The language of the user is not supported by SODA.
    UserLanguageNotAvailable = 1,
    /// The SODA binary is not installed yet.
    SodaNotInstalled = 2,
    /// The SODA binary and the language packs are downloading.
    SodaInstalling = 3,
    /// The SODA installation failed.
    SodaInstallationErrorUnspecified = 4,
    /// The SODA installation failed and needs a reboot.
    SodaInstallationErrorNeedsReboot = 5,
    /// SODA can be used.
    Available = 6,
}

/// Whether server based speech recognition is available.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum ServerBasedRecognitionAvailability {
    /// Server based recognition is not available.
    ServerBasedRecognitionNotAvailable = 0,
    /// The language of the user is not supported by server based recognition.
    UserLanguageNotAvailable = 1,
    /// Server based speech recognition is available.
    Available = 2,
}

/// The availability of speech recognition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpeechRecognitionAvailability {
    pub use_on_device: bool,
    pub on_device_availability: OnDeviceRecognitionAvailability,
    pub server_based_availability: ServerBasedRecognitionAvailability,
}

impl SpeechRecognitionAvailability {
    /// Whether the recognition that `use_on_device` selects is available.
    pub fn is_available(&self) -> bool {
        if self.use_on_device {
            self.on_device_availability == OnDeviceRecognitionAvailability::Available
        } else {
            self.server_based_availability == ServerBasedRecognitionAvailability::Available
        }
    }
}
