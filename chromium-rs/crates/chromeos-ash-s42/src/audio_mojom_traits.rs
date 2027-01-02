// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/experiences/arc/audio/audio_mojom_traits.{h,cc}`.
//!
//! `arc::mojom::AudioDeviceType` of `chromeos/ash/experiences/arc/mojom/audio.mojom`
//! is not generated in this tree, so [`mojom::AudioDeviceType`] mirrors its
//! values and names.

use chromeos_ash_s1::audio_device::AudioDeviceType;

/// The mirrored `arc::mojom` audio types.
pub mod mojom {
    /// `arc::mojom::AudioDeviceType`. The mojom enum is `[Extensible]` with
    /// `[Default] OTHER`.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum AudioDeviceType {
        Headphone,
        Mic,
        Usb,
        Bluetooth,
        BluetoothNbMic,
        Hdmi,
        InternalSpeaker,
        InternalMic,
        FrontMic,
        RearMic,
        KeyboardMic,
        Hotword,
        Lineout,
        PostMixLoopback,
        PostDspLoopback,
        AlsaLoopback,
        #[default]
        Other,
    }
}

/// `EnumTraits<arc::mojom::AudioDeviceType, ash::AudioDeviceType>::ToMojom`.
pub fn audio_device_type_to_mojom(audio_device_type: AudioDeviceType) -> mojom::AudioDeviceType {
    match audio_device_type {
        AudioDeviceType::Headphone => mojom::AudioDeviceType::Headphone,
        AudioDeviceType::Mic => mojom::AudioDeviceType::Mic,
        AudioDeviceType::Usb => mojom::AudioDeviceType::Usb,
        AudioDeviceType::Bluetooth => mojom::AudioDeviceType::Bluetooth,
        AudioDeviceType::BluetoothNbMic => mojom::AudioDeviceType::BluetoothNbMic,
        AudioDeviceType::Hdmi => mojom::AudioDeviceType::Hdmi,
        AudioDeviceType::InternalSpeaker => mojom::AudioDeviceType::InternalSpeaker,
        AudioDeviceType::InternalMic => mojom::AudioDeviceType::InternalMic,
        AudioDeviceType::FrontMic => mojom::AudioDeviceType::FrontMic,
        AudioDeviceType::RearMic => mojom::AudioDeviceType::RearMic,
        AudioDeviceType::KeyboardMic => mojom::AudioDeviceType::KeyboardMic,
        AudioDeviceType::Hotword => mojom::AudioDeviceType::Hotword,
        AudioDeviceType::Lineout => mojom::AudioDeviceType::Lineout,
        AudioDeviceType::PostMixLoopback => mojom::AudioDeviceType::PostMixLoopback,
        AudioDeviceType::PostDspLoopback => mojom::AudioDeviceType::PostDspLoopback,
        AudioDeviceType::AlsaLoopback => mojom::AudioDeviceType::AlsaLoopback,
        AudioDeviceType::Other => mojom::AudioDeviceType::Other,
    }
}

/// `EnumTraits<arc::mojom::AudioDeviceType, ash::AudioDeviceType>::FromMojom`.
pub fn audio_device_type_from_mojom(input: mojom::AudioDeviceType) -> AudioDeviceType {
    match input {
        mojom::AudioDeviceType::Headphone => AudioDeviceType::Headphone,
        mojom::AudioDeviceType::Mic => AudioDeviceType::Mic,
        mojom::AudioDeviceType::Usb => AudioDeviceType::Usb,
        mojom::AudioDeviceType::Bluetooth => AudioDeviceType::Bluetooth,
        mojom::AudioDeviceType::BluetoothNbMic => AudioDeviceType::BluetoothNbMic,
        mojom::AudioDeviceType::Hdmi => AudioDeviceType::Hdmi,
        mojom::AudioDeviceType::InternalSpeaker => AudioDeviceType::InternalSpeaker,
        mojom::AudioDeviceType::InternalMic => AudioDeviceType::InternalMic,
        mojom::AudioDeviceType::FrontMic => AudioDeviceType::FrontMic,
        mojom::AudioDeviceType::RearMic => AudioDeviceType::RearMic,
        mojom::AudioDeviceType::KeyboardMic => AudioDeviceType::KeyboardMic,
        mojom::AudioDeviceType::Hotword => AudioDeviceType::Hotword,
        mojom::AudioDeviceType::Lineout => AudioDeviceType::Lineout,
        mojom::AudioDeviceType::PostMixLoopback => AudioDeviceType::PostMixLoopback,
        mojom::AudioDeviceType::PostDspLoopback => AudioDeviceType::PostDspLoopback,
        mojom::AudioDeviceType::AlsaLoopback => AudioDeviceType::AlsaLoopback,
        mojom::AudioDeviceType::Other => AudioDeviceType::Other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL_ASH: [AudioDeviceType; 17] = [
        AudioDeviceType::Headphone,
        AudioDeviceType::Mic,
        AudioDeviceType::Usb,
        AudioDeviceType::Bluetooth,
        AudioDeviceType::BluetoothNbMic,
        AudioDeviceType::Hdmi,
        AudioDeviceType::InternalSpeaker,
        AudioDeviceType::InternalMic,
        AudioDeviceType::FrontMic,
        AudioDeviceType::RearMic,
        AudioDeviceType::KeyboardMic,
        AudioDeviceType::Hotword,
        AudioDeviceType::Lineout,
        AudioDeviceType::PostMixLoopback,
        AudioDeviceType::PostDspLoopback,
        AudioDeviceType::AlsaLoopback,
        AudioDeviceType::Other,
    ];

    #[test]
    fn round_trip_every_device_type() {
        for device_type in ALL_ASH {
            assert_eq!(
                audio_device_type_from_mojom(audio_device_type_to_mojom(device_type)),
                device_type
            );
        }
    }

    #[test]
    fn mojom_default_is_other() {
        assert_eq!(
            mojom::AudioDeviceType::default(),
            mojom::AudioDeviceType::Other
        );
    }
}
