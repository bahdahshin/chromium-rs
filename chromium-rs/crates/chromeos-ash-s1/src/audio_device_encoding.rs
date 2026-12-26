// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/audio/audio_device_encoding.h` and `.cc`.

use crate::audio_device::{AudioDevice, AudioDeviceList, AudioDeviceType};

/// Number of bits used to encode one device set.
const SINGLE_DEVICE_SET_BIT_SIZE: u32 = 14;

/// `GetBitPositionFromDeviceType`. Every position is even.
fn get_bit_position_from_device_type(device_type: AudioDeviceType) -> u32 {
    match device_type {
        AudioDeviceType::InternalMic
        | AudioDeviceType::FrontMic
        | AudioDeviceType::RearMic
        | AudioDeviceType::InternalSpeaker => 0,
        AudioDeviceType::Mic | AudioDeviceType::Headphone | AudioDeviceType::Lineout => 2,
        AudioDeviceType::Usb => 4,
        AudioDeviceType::Bluetooth | AudioDeviceType::BluetoothNbMic => 6,
        AudioDeviceType::Hdmi => 8,
        // All other types.
        _ => 10,
    }
}

/// `CountDevice`. Counts one device in the 14-bit value `val`. If the bit of the
/// device's pair is off, it is turned on. If it is on and the next bit is off,
/// both bits are flipped.
fn count_device(val: &mut u32, device: &AudioDevice) {
    let pos = get_bit_position_from_device_type(device.r#type);
    // The position for each device type should be an even number.
    assert!(pos.is_multiple_of(2), "device bit position must be even");
    if (*val >> pos) & 1 == 0 {
        *val |= 1 << pos;
    } else if (*val >> (pos + 1)) & 1 == 0 {
        *val ^= 1 << pos;
        *val ^= 1 << (pos + 1);
    }
}

/// `EncodeAudioDeviceSet`.
pub fn encode_audio_device_set(devices: &AudioDeviceList) -> u32 {
    let mut number: u32 = 0;
    for device in devices {
        count_device(&mut number, device);
    }
    // The value always fits in SINGLE_DEVICE_SET_BIT_SIZE bits.
    number & ((1 << SINGLE_DEVICE_SET_BIT_SIZE) - 1)
}

/// `EncodeBeforeAndAfterAudioDeviceSets`. The set before is in the high bits.
pub fn encode_before_and_after_audio_device_sets(
    device_set_before: &AudioDeviceList,
    device_set_after: &AudioDeviceList,
) -> u32 {
    let number_before = encode_audio_device_set(device_set_before);
    let number_after = encode_audio_device_set(device_set_after);
    (number_before << SINGLE_DEVICE_SET_BIT_SIZE) | number_after
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::NodeFactory;

    /// Makes `AudioDevice(node)` for each node name, using one factory.
    fn input_devices(factory: &mut NodeFactory, types: &[&str]) -> AudioDeviceList {
        types
            .iter()
            .map(|t| AudioDevice::from_node(&factory.new_input_node(t)))
            .collect()
    }

    #[test]
    fn encode_set_cases() {
        let mut f = NodeFactory::default();
        assert_eq!(encode_audio_device_set(&Vec::new()), 0b0);
        let speaker = vec![AudioDevice::from_node(
            &f.new_output_node("INTERNAL_SPEAKER"),
        )];
        assert_eq!(encode_audio_device_set(&speaker), 1);
        let cases: Vec<(Vec<&str>, u32)> = vec![
            (vec!["INTERNAL_MIC"], 0b1),
            (vec!["INTERNAL_MIC", "FRONT_MIC"], 0b10),
            (vec!["INTERNAL_MIC", "FRONT_MIC", "REAR_MIC"], 0b11),
            (vec!["INTERNAL_MIC", "MIC"], 0b101),
            (vec!["INTERNAL_MIC", "USB"], 0b10001),
            (vec!["INTERNAL_MIC", "USB", "USB"], 0b100001),
            (vec!["INTERNAL_MIC", "USB", "USB", "USB"], 0b110001),
            (vec!["INTERNAL_MIC", "MIC", "USB"], 0b10101),
            (vec!["INTERNAL_MIC", "BLUETOOTH"], 0b1000001),
            (vec!["INTERNAL_MIC", "MIC", "USB", "BLUETOOTH"], 0b1010101),
            (vec!["INTERNAL_MIC", "HDMI"], 0b100000001),
            (vec!["INTERNAL_MIC", "MIC", "USB", "HDMI"], 0b100010101),
            (
                vec!["INTERNAL_MIC", "MIC", "USB", "BLUETOOTH", "HDMI"],
                0b101010101,
            ),
        ];
        for (types, expected) in cases {
            let devices = input_devices(&mut f, &types);
            assert_eq!(encode_audio_device_set(&devices), expected);
        }
    }

    #[test]
    fn encode_before_and_after_cases() {
        let mut f = NodeFactory::default();
        assert_eq!(
            encode_before_and_after_audio_device_sets(&Vec::new(), &Vec::new()),
            0
        );
        let cases: Vec<(Vec<&str>, Vec<&str>, u32)> = vec![
            (
                vec!["INTERNAL_MIC"],
                vec!["INTERNAL_MIC", "MIC"],
                0b100000000000101,
            ),
            (
                vec!["INTERNAL_MIC", "REAR_MIC"],
                vec!["INTERNAL_MIC", "REAR_MIC", "MIC"],
                0b1000000000000110,
            ),
            (
                vec!["INTERNAL_MIC", "MIC"],
                vec!["INTERNAL_MIC", "MIC", "USB"],
                0b10100000000010101,
            ),
            (
                vec!["INTERNAL_MIC", "USB"],
                vec!["INTERNAL_MIC", "USB", "BLUETOOTH"],
                0b1000100000001010001,
            ),
            (
                vec!["INTERNAL_MIC", "MIC", "USB"],
                vec!["INTERNAL_MIC", "MIC", "USB", "BLUETOOTH"],
                0b1010100000001010101,
            ),
            (
                vec!["INTERNAL_MIC", "BLUETOOTH", "USB"],
                vec!["INTERNAL_MIC", "USB"],
                0b101000100000000010001,
            ),
            (
                vec!["INTERNAL_MIC", "BLUETOOTH"],
                vec!["INTERNAL_MIC"],
                0b100000100000000000001,
            ),
            (
                vec!["INTERNAL_MIC", "MIC", "USB", "BLUETOOTH"],
                vec!["INTERNAL_MIC", "MIC", "USB", "BLUETOOTH", "HDMI"],
                0b101010100000101010101,
            ),
            (
                vec!["INTERNAL_MIC", "HDMI"],
                vec!["INTERNAL_MIC"],
                0b10000000100000000000001,
            ),
            (
                vec!["INTERNAL_MIC", "MIC", "USB", "HDMI"],
                vec!["INTERNAL_MIC", "MIC", "USB"],
                0b10001010100000000010101,
            ),
            (
                vec!["INTERNAL_MIC", "MIC", "USB", "BLUETOOTH", "HDMI"],
                vec!["INTERNAL_MIC", "MIC", "USB", "HDMI"],
                0b10101010100000100010101,
            ),
        ];
        for (before, after, expected) in cases {
            let before = input_devices(&mut f, &before);
            let after = input_devices(&mut f, &after);
            assert_eq!(
                encode_before_and_after_audio_device_sets(&before, &after),
                expected
            );
        }
    }
}
