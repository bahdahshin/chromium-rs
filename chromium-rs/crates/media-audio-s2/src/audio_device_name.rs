// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/audio/audio_device_name.h` and `.cc`.

use net_url_request_s2::audio_device_description::{COMMUNICATIONS_DEVICE_ID, DEFAULT_DEVICE_ID};

/// A device name and its unique id. The C++ `AudioDeviceName`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AudioDeviceName {
    /// Friendly name of the device.
    pub device_name: String,
    /// Unique identifier for the device.
    pub unique_id: String,
}

impl AudioDeviceName {
    /// The C++ constructor with two strings.
    pub fn new(device_name: String, unique_id: String) -> Self {
        Self {
            device_name,
            unique_id,
        }
    }

    /// Creates default device representation.
    /// Shouldn't be used in the audio service, since the audio service doesn't
    /// have access to localized device names.
    pub fn create_default() -> Self {
        Self::new(String::new(), DEFAULT_DEVICE_ID.to_owned())
    }

    /// Creates communications device representation.
    /// Shouldn't be used in the audio service, since the audio service doesn't
    /// have access to localized device names.
    pub fn create_communications() -> Self {
        Self::new(String::new(), COMMUNICATIONS_DEVICE_ID.to_owned())
    }
}

/// The C++ `AudioDeviceNames`, a `std::list`. A `Vec` keeps the same order.
pub type AudioDeviceNames = Vec<AudioDeviceName>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_and_communications_ids() {
        let default = AudioDeviceName::create_default();
        assert_eq!(default.device_name, "");
        assert_eq!(default.unique_id, DEFAULT_DEVICE_ID);

        let comms = AudioDeviceName::create_communications();
        assert_eq!(comms.device_name, "");
        assert_eq!(comms.unique_id, COMMUNICATIONS_DEVICE_ID);
    }

    #[test]
    fn new_keeps_strings() {
        let name = AudioDeviceName::new("Speakers".to_owned(), "id-1".to_owned());
        assert_eq!(name.device_name, "Speakers");
        assert_eq!(name.unique_id, "id-1");
        assert_eq!(AudioDeviceName::default().unique_id, "");
    }
}
