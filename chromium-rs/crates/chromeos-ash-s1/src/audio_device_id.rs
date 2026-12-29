// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/audio/audio_device_id.h` and `.cc`.

use std::collections::BTreeSet;

use crate::audio_device::{AudioDevice, AudioDeviceList};

/// `kAudioDeviceListIdSeparator`.
const AUDIO_DEVICE_LIST_ID_SEPARATOR: &str = ",";
/// `kDeviceVersionSeparator`. As in C++, the separator is a set of characters
/// for `base::SplitString`, so a split happens at each space and each colon.
const DEVICE_VERSION_SEPARATOR: &str = " : ";

/// `AudioDeviceIdListToString`. The ids are already sorted and unique.
fn audio_device_id_list_to_string(ids: &BTreeSet<String>) -> String {
    let mut result = String::new();
    let mut sep = "";
    for id in ids {
        result.push_str(sep);
        result.push_str(id);
        sep = AUDIO_DEVICE_LIST_ID_SEPARATOR;
    }
    result
}

/// `GetVersionedDeviceIdString`.
///
/// Panics if the device's stable id version is lower than `version`, as the C++
/// CHECK does.
pub fn get_versioned_device_id_string(device: &AudioDevice, version: i32) -> String {
    assert!(
        device.stable_device_id_version >= version,
        "stable device id version is lower than the requested version"
    );
    debug_assert!(device.stable_device_id_version >= 1);
    debug_assert!(device.stable_device_id_version <= 2);
    let use_deprecated_id = version == 1 && device.stable_device_id_version == 2;
    let stable_device_id = if use_deprecated_id {
        device.deprecated_stable_device_id
    } else {
        device.stable_device_id
    };
    let version_prefix = if version == 2 {
        format!("2{DEVICE_VERSION_SEPARATOR}")
    } else {
        String::new()
    };
    // Only the low 32 bits are used.
    let low_bits = stable_device_id & 0xffff_ffff;
    let device_id_string = format!(
        "{}{}{}{}",
        version_prefix,
        low_bits,
        DEVICE_VERSION_SEPARATOR,
        if device.is_input { "1" } else { "0" }
    );
    // Replace any periods from the device id string with a space, since setting
    // names cannot contain periods.
    device_id_string.replace('.', " ")
}

/// `GetDeviceIdString`.
pub fn get_device_id_string(device: &AudioDevice) -> String {
    get_versioned_device_id_string(device, device.stable_device_id_version)
}

/// `ParseDeviceId`. Returns `None` for an empty string, a string with no parts,
/// or a part that is not an integer. A negative number is returned as its
/// two's complement, as the C++ converts the signed result to `uint64_t`.
pub fn parse_device_id(id_string: &str) -> Option<u64> {
    if id_string.is_empty() {
        return None;
    }
    let parts = split_device_id_parts(id_string);
    // If the device version is 2, the id string will be in part[1] otherwise
    // part[0].
    let first = parts.first()?;
    let id_str = if first == "2" && parts.len() > 1 {
        parts.get(1)?
    } else {
        first
    };
    let id: i64 = parse_i64(id_str)?;
    Some(id as u64)
}

/// Splits like `base::SplitString(id, " : ", TRIM_WHITESPACE, SPLIT_WANT_NONEMPTY)`.
/// Each space and each colon separates pieces. Each piece is trimmed of ASCII
/// whitespace, and pieces that are then empty are dropped.
fn split_device_id_parts(id_string: &str) -> Vec<String> {
    let is_separator = |c: char| DEVICE_VERSION_SEPARATOR.contains(c);
    id_string
        .split(is_separator)
        .map(|piece| {
            piece
                .trim_matches(|c: char| matches!(c, ' ' | '\t' | '\n' | '\u{0b}' | '\u{0c}' | '\r'))
        })
        .filter(|piece| !piece.is_empty())
        .map(str::to_string)
        .collect()
}

/// `base::StringToInt64`: one leading `+` or `-` is accepted, and whitespace or
/// an overflow gives `None`.
fn parse_i64(text: &str) -> Option<i64> {
    chromium_base::strings::string_to_int::<i64>(text)
}

/// `GetDeviceSetIdString`. The ids are sorted and joined with commas.
pub fn get_device_set_id_string(devices: &AudioDeviceList) -> String {
    let mut ids: BTreeSet<String> = BTreeSet::new();
    for device in devices {
        ids.insert(get_device_id_string(device));
    }
    audio_device_id_list_to_string(&ids)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio_node::AudioNode;

    const K_INPUT_MAX_SUPPORTED_CHANNELS: u32 = 1;
    const K_OUTPUT_MAX_SUPPORTED_CHANNELS: u32 = 2;
    const K_INPUT_AUDIO_EFFECT: u32 = 1;
    const K_OUTPUT_AUDIO_EFFECT: u32 = 0;
    const K_INPUT_NUMBER_OF_VOLUME_STEPS: i32 = 0;
    const K_OUTPUT_NUMBER_OF_VOLUME_STEPS: i32 = 25;

    struct AudioNodeInfo {
        is_input: bool,
        id: u64,
        device_name: &'static str,
        node_type: &'static str,
        name: &'static str,
    }

    const K_INTERNAL_MIC: AudioNodeInfo = AudioNodeInfo {
        is_input: true,
        id: 10003,
        device_name: "Fake Mic",
        node_type: "INTERNAL_MIC",
        name: "Internal Mic",
    };
    const K_HEADPHONE: AudioNodeInfo = AudioNodeInfo {
        is_input: false,
        id: 10002,
        device_name: "Fake Headphone",
        node_type: "HEADPHONE",
        name: "Headphone",
    };
    const K_USB_MIC: AudioNodeInfo = AudioNodeInfo {
        is_input: true,
        id: 10005,
        device_name: "Fake USB Mic",
        node_type: "USB",
        name: "USB Microphone",
    };

    fn create_audio_device(info: &AudioNodeInfo, version: i32) -> AudioDevice {
        AudioDevice::from_node(&AudioNode::new(
            info.is_input,
            info.id,
            version == 2,
            info.id,
            if version == 1 { 0 } else { info.id ^ 0xFF },
            info.device_name.to_string(),
            info.node_type.to_string(),
            info.name.to_string(),
            false,
            0,
            if info.is_input {
                K_INPUT_MAX_SUPPORTED_CHANNELS
            } else {
                K_OUTPUT_MAX_SUPPORTED_CHANNELS
            },
            if info.is_input {
                K_INPUT_AUDIO_EFFECT
            } else {
                K_OUTPUT_AUDIO_EFFECT
            },
            if info.is_input {
                K_INPUT_NUMBER_OF_VOLUME_STEPS
            } else {
                K_OUTPUT_NUMBER_OF_VOLUME_STEPS
            },
        ))
    }

    #[test]
    fn device_id_string_matches() {
        let items: [(&AudioNodeInfo, i32, &str); 6] = [
            (&K_INTERNAL_MIC, 1, "10003 : 1"),
            (&K_INTERNAL_MIC, 2, "2 : 10220 : 1"),
            (&K_HEADPHONE, 1, "10002 : 0"),
            (&K_HEADPHONE, 2, "2 : 10221 : 0"),
            (&K_USB_MIC, 1, "10005 : 1"),
            (&K_USB_MIC, 2, "2 : 10218 : 1"),
        ];
        for (info, version, expected_id) in items {
            assert_eq!(
                get_device_id_string(&create_audio_device(info, version)),
                expected_id
            );
        }
    }

    #[test]
    fn device_set_id_string_matches() {
        let mic = || create_audio_device(&K_INTERNAL_MIC, 1);
        let headphone = || create_audio_device(&K_HEADPHONE, 1);
        let usb = || create_audio_device(&K_USB_MIC, 1);
        let cases: Vec<(AudioDeviceList, &str)> = vec![
            (vec![], ""),
            (vec![mic()], "10003 : 1"),
            (vec![mic(), mic()], "10003 : 1"),
            (vec![mic(), headphone()], "10002 : 0,10003 : 1"),
            (
                vec![mic(), headphone(), usb()],
                "10002 : 0,10003 : 1,10005 : 1",
            ),
            (
                vec![headphone(), mic(), usb()],
                "10002 : 0,10003 : 1,10005 : 1",
            ),
            (
                vec![usb(), headphone(), mic()],
                "10002 : 0,10003 : 1,10005 : 1",
            ),
        ];
        for (devices, expected_id) in cases {
            assert_eq!(get_device_set_id_string(&devices), expected_id);
        }
    }

    #[test]
    fn parse_device_id_cases() {
        let items: [(&str, Option<u64>); 7] = [
            ("", None),
            ("2", Some(2)),
            ("10003 : 1", Some(10003)),
            ("2 : 10220 : 1", Some(10220)),
            ("10220", Some(10220)),
            ("a120000", None),
            ("2 : a120000", None),
        ];
        for (id_string, expected_id) in items {
            assert_eq!(parse_device_id(id_string), expected_id);
        }
    }

    #[test]
    fn parse_device_id_signed_and_blank_parts() {
        // A negative number is converted to uint64_t, as the C++ does.
        assert_eq!(parse_device_id("-1"), Some(u64::MAX));
        assert_eq!(parse_device_id("+7"), Some(7));
        // Pieces that are blank after trimming are dropped, so this is no part.
        assert_eq!(parse_device_id(" : "), None);
        assert_eq!(parse_device_id("\t5\t"), Some(5));
    }
}
