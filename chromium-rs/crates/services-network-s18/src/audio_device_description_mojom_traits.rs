// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/audio/public/cpp/audio_device_description_mojom_traits.h`
//! and `.cc`: the struct traits of `media::AudioDeviceDescription`.

use chromium_mojom::services::audio::public::mojom::audio_device_description as wire;
use net_url_request_s2::audio_device_description::AudioDeviceDescription;

/// `StructTraits<AudioDeviceDescriptionDataView, media::AudioDeviceDescription>`:
/// the getters, as a wire struct.
pub fn to_mojom(input: &AudioDeviceDescription) -> wire::AudioDeviceDescription {
    wire::AudioDeviceDescription {
        device_name: input.device_name.clone(),
        unique_id: input.unique_id.clone(),
        group_id: input.group_id.clone(),
        is_system_default: input.is_system_default,
        is_communications_device: input.is_communications_device,
    }
}

/// `StructTraits<AudioDeviceDescriptionDataView, media::AudioDeviceDescription>::Read`.
pub fn from_mojom(input: &wire::AudioDeviceDescription) -> AudioDeviceDescription {
    AudioDeviceDescription {
        device_name: input.device_name.clone(),
        unique_id: input.unique_id.clone(),
        group_id: input.group_id.clone(),
        is_system_default: input.is_system_default,
        is_communications_device: input.is_communications_device,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_every_field() {
        let input = AudioDeviceDescription {
            device_name: "Speakers".to_owned(),
            unique_id: "id-1".to_owned(),
            group_id: "group-1".to_owned(),
            is_system_default: true,
            is_communications_device: true,
        };
        let output = from_mojom(&to_mojom(&input));
        assert_eq!(output.device_name, input.device_name);
        assert_eq!(output.unique_id, input.unique_id);
        assert_eq!(output.group_id, input.group_id);
        assert!(output.is_system_default);
        assert!(output.is_communications_device);
    }
}
