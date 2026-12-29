// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/webnn/public/cpp/ep_device_info.cc` and `.h`.

use chromium_mojom::services::webnn::public::mojom::webnn_device::Device;

use crate::webnn_device_util::{device_type_from_string, device_type_to_string};

/// Whether `value` is safe to carry as a target architecture: it is opaque to
/// WebNN and originates from an execution provider library, but it is placed on
/// a command line, so its character set is limited to keep the switch parseable.
/// An empty value is not valid; an empty `EpDeviceInfo::target_architecture`
/// means the execution provider published none.
pub fn is_valid_ep_target_architecture(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-' || c == b'.')
}

/// Identifies an execution provider device by EP name, device type, hardware
/// device ID and vendor ID. This is the Rust counterpart of
/// `webnn.mojom.EpDeviceInfo`.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EpDeviceInfo {
    pub ep_name: String,
    pub device_type: Device,
    pub device_id: u32,
    pub vendor_id: u32,
    /// The name the execution provider gave to this device's compute
    /// architecture, if it published one during device enumeration. Empty when
    /// unavailable.
    pub target_architecture: String,
}

impl EpDeviceInfo {
    /// Serializes this info into a string. The format is
    /// `<ep_name>,<device_type>,<device_id>,<vendor_id>` followed by
    /// `,<target_architecture>` when one is present.
    ///
    /// # Panics
    ///
    /// Panics if `target_architecture` is not valid for
    /// [`is_valid_ep_target_architecture`], as the C++ `CHECK` does.
    pub fn to_switch_value(&self) -> String {
        let mut value = format!(
            "{},{},{:04x},{:04x}",
            self.ep_name,
            device_type_to_string(self.device_type),
            self.device_id,
            self.vendor_id
        );
        if !self.target_architecture.is_empty() {
            assert!(
                is_valid_ep_target_architecture(&self.target_architecture),
                "invalid target architecture: {}",
                self.target_architecture
            );
            value.push(',');
            value.push_str(&self.target_architecture);
        }
        value
    }

    /// Parses a value produced by [`EpDeviceInfo::to_switch_value`].
    ///
    /// The C++ version CHECKs on a malformed value, because the browser process
    /// wrote the switch. This port does the same.
    ///
    /// # Panics
    ///
    /// Panics on a malformed `value`, with the field that went wrong in the
    /// message.
    pub fn from_switch_value(value: &str) -> EpDeviceInfo {
        // Pieces are trimmed, and whitespace-only pieces are dropped, as
        // base::SplitStringPiece does with TRIM_WHITESPACE and SPLIT_WANT_NONEMPTY.
        let parts: Vec<&str> = value
            .split(',')
            .map(|part| part.trim_matches(is_ascii_whitespace))
            .filter(|part| !part.is_empty())
            .collect();
        // The target architecture is optional and therefore may be absent.
        assert!(
            parts.len() == 4 || parts.len() == 5,
            "malformed value: {value}"
        );
        let [ep_name, device_type, device_id, vendor_id, rest @ ..] = parts.as_slice() else {
            panic!("malformed value: {value}");
        };
        let device_type = device_type_from_string(device_type)
            .unwrap_or_else(|| panic!("bad device type: {device_type}"));
        let device_id =
            hex_string_to_uint(device_id).unwrap_or_else(|| panic!("bad device id: {device_id}"));
        let vendor_id =
            hex_string_to_uint(vendor_id).unwrap_or_else(|| panic!("bad vendor id: {vendor_id}"));
        let target_architecture = match rest {
            [architecture] => {
                assert!(
                    is_valid_ep_target_architecture(architecture),
                    "bad target architecture: {architecture}"
                );
                architecture.to_string()
            }
            _ => String::new(),
        };
        EpDeviceInfo {
            ep_name: ep_name.to_string(),
            device_type,
            device_id,
            vendor_id,
            target_architecture,
        }
    }
}

/// `base::kWhitespaceASCII`: space, tab, line feed, vertical tab, form feed and
/// carriage return.
fn is_ascii_whitespace(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\x0B' | '\x0C' | '\r')
}

/// `base::HexStringToUInt`: one optional leading `+` and an optional `0x`
/// prefix (when more than two characters follow it). Leading whitespace and `-`
/// are errors. Overflow is an error.
fn hex_string_to_uint(input: &str) -> Option<u32> {
    let bytes = input.as_bytes();
    if bytes.first().is_some_and(|c| c.is_ascii_whitespace()) {
        return None;
    }
    let mut digits = bytes;
    if digits.first() == Some(&b'+') {
        digits = digits.get(1..)?;
    }
    if digits.len() > 2
        && digits.first() == Some(&b'0')
        && matches!(digits.get(1), Some(b'x' | b'X'))
    {
        digits = digits.get(2..)?;
    }
    if digits.is_empty() {
        return None;
    }
    let mut value: u32 = 0;
    for &c in digits {
        let digit = char::from(c).to_digit(16)?;
        value = value.checked_mul(16)?.checked_add(digit)?;
    }
    Some(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_architecture_validation() {
        assert!(is_valid_ep_target_architecture("sm_86.a-b"));
        assert!(!is_valid_ep_target_architecture(""));
        assert!(!is_valid_ep_target_architecture("a b"));
        assert!(!is_valid_ep_target_architecture("a,b"));
    }

    #[test]
    fn switch_value_round_trip() {
        let info = EpDeviceInfo {
            ep_name: "OpenVINOExecutionProvider".to_string(),
            device_type: Device::kNpu,
            device_id: 0x643E,
            vendor_id: 0x8086,
            target_architecture: String::new(),
        };
        let value = info.to_switch_value();
        assert_eq!(value, "OpenVINOExecutionProvider,NPU,643e,8086");
        assert_eq!(EpDeviceInfo::from_switch_value(&value), info);

        let with_arch = EpDeviceInfo {
            target_architecture: "sm_86".to_string(),
            ..info
        };
        let value = with_arch.to_switch_value();
        assert_eq!(value, "OpenVINOExecutionProvider,NPU,643e,8086,sm_86");
        assert_eq!(EpDeviceInfo::from_switch_value(&value), with_arch);
    }

    #[test]
    fn from_switch_value_trims_whitespace() {
        let info = EpDeviceInfo::from_switch_value(" ep , GPU , 0x10DE ,+10de ");
        assert_eq!(info.ep_name, "ep");
        assert_eq!(info.device_type, Device::kGpu);
        assert_eq!(info.device_id, 0x10de);
        assert_eq!(info.vendor_id, 0x10de);
    }

    #[test]
    fn hex_parsing_rules() {
        assert_eq!(hex_string_to_uint("ffffffff"), Some(u32::MAX));
        assert_eq!(hex_string_to_uint("100000000"), None);
        assert_eq!(hex_string_to_uint("0x"), None);
        assert_eq!(hex_string_to_uint("-1"), None);
        assert_eq!(hex_string_to_uint(" 1"), None);
        assert_eq!(hex_string_to_uint("+"), None);
    }

    #[test]
    #[should_panic(expected = "bad device type")]
    fn bad_device_type_panics() {
        EpDeviceInfo::from_switch_value("ep,TPU,1,2");
    }
}
