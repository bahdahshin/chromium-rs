// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of chrome/browser/ash/policy/handlers/device_name_policy_handler_name_generator.{h,cc}.

/// The longest hostname that is accepted, in bytes.
const MAX_HOSTNAME_LENGTH: usize = 63;

/// `IsValidHostnameCharacter`: an ASCII letter, digit, `_` or `-`.
fn is_valid_hostname_character(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c == b'-'
}

/// Returns whether `hostname` is a valid hostname: 1 to 63 bytes, ASCII letters,
/// digits, `_` and `-`, and not starting with `-`.
fn is_valid_hostname(hostname: &str) -> bool {
    if hostname.is_empty() || hostname.len() > MAX_HOSTNAME_LENGTH {
        return false;
    }
    if hostname.starts_with('-') {
        return false;
    }
    hostname.bytes().all(is_valid_hostname_character)
}

/// Fills in the placeholders of `name_template` and returns the hostname. The
/// placeholders are replaced in this order: asset id, serial number, MAC
/// address, machine name and location. Each replacement is made in the whole
/// string, so a value that contains a later placeholder is replaced as well, as
/// in the C++. Returns `None` when the result is not a valid hostname (the C++
/// returns an empty string then).
pub fn format_hostname(
    name_template: &str,
    asset_id: &str,
    serial: &str,
    mac: &str,
    machine_name: &str,
    location: &str,
) -> Option<String> {
    let result = name_template
        .replace("${ASSET_ID}", asset_id)
        .replace("${SERIAL_NUM}", serial)
        .replace("${MAC_ADDR}", mac)
        .replace("${MACHINE_NAME}", machine_name)
        .replace("${LOCATION}", location);
    is_valid_hostname(&result).then_some(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn format_and_assert(
        expected: &str,
        name_template: &str,
        asset_id: &str,
        serial: &str,
        mac: &str,
        machine_name: &str,
        location: &str,
    ) {
        let result = format_hostname(name_template, asset_id, serial, mac, machine_name, location)
            .unwrap_or_default();
        assert_eq!(expected, result);
    }

    #[test]
    fn basic() {
        format_and_assert(
            "name",
            "name",
            "asset123",
            "SER1AL123",
            "0000deadbeef",
            "chrome_machine",
            "loc123",
        );
    }

    #[test]
    fn substitute_valid_asset_id() {
        format_and_assert(
            "chromebook-asset123",
            "chromebook-${ASSET_ID}",
            "asset123",
            "SER1AL123",
            "0000deadbeef",
            "chrome_machine",
            "loc123",
        );
    }

    #[test]
    fn substitute_valid_serial() {
        format_and_assert(
            "chromebook-SER1AL123",
            "chromebook-${SERIAL_NUM}",
            "asset123",
            "SER1AL123",
            "0000deadbeef",
            "chrome_machine",
            "loc123",
        );
    }

    #[test]
    fn substitute_valid_mac() {
        format_and_assert(
            "chromebook-0000deadbeef",
            "chromebook-${MAC_ADDR}",
            "asset123",
            "SER1AL123",
            "0000deadbeef",
            "chrome_machine",
            "loc123",
        );
    }

    #[test]
    fn substitute_machine_name() {
        format_and_assert(
            "chromebook-chrome_machine",
            "chromebook-${MACHINE_NAME}",
            "asset123",
            "SER1AL123",
            "0000deadbeef",
            "chrome_machine",
            "loc123",
        );
    }

    #[test]
    fn substitute_location() {
        format_and_assert(
            "chromebook-loc123",
            "chromebook-${LOCATION}",
            "asset123",
            "SER1AL123",
            "0000deadbeef",
            "chrome_machine",
            "loc123",
        );
    }

    #[test]
    fn mixed_substitution() {
        format_and_assert(
            "chromebook-deadbeef-SER1AL123-asset123-chrome_machine-loc123",
            "chromebook-${MAC_ADDR}-${SERIAL_NUM}-${ASSET_ID}-${MACHINE_NAME}-${LOCATION}",
            "asset123",
            "SER1AL123",
            "deadbeef",
            "chrome_machine",
            "loc123",
        );
    }

    #[test]
    fn substitute_invalid_serial() {
        assert_eq!(
            None,
            format_hostname(
                "chromebook-${SERIAL_NUM}",
                "asset123",
                "Serial number",
                "0000deadbeef",
                "chrome_machine",
                "loc123"
            )
        );
    }

    #[test]
    fn incorrect_template_variable() {
        assert_eq!(
            None,
            format_hostname(
                "chromebook-${SERIAL_NUMBER}",
                "asset123",
                "SERIAL123",
                "0000deadbeef",
                "chrome_machine",
                "loc123"
            )
        );
    }

    #[test]
    fn invalid_first_character() {
        assert_eq!(
            None,
            format_hostname(
                "-somename",
                "asset123",
                "Serial number",
                "0000deadbeef",
                "chrome_machine",
                "loc123"
            )
        );
    }

    #[test]
    fn hostname_too_long() {
        assert_eq!(
            None,
            format_hostname(
                "${ASSET_ID}${ASSET_ID}${ASSET_ID}",
                "1234567890123456789012345678901",
                "serial",
                "0000deadbeef",
                "chrome_machine",
                "loc123"
            )
        );
    }

    #[test]
    fn hostname_exactly_63_chars() {
        format_and_assert(
            "1234567890123456789012345678901-1234567890123456789012345678901",
            "${ASSET_ID}-${ASSET_ID}",
            "1234567890123456789012345678901",
            "serial",
            "0000deadbeef",
            "chrome_machine",
            "loc123",
        );
    }

    #[test]
    fn empty_hostname_is_invalid() {
        assert_eq!(None, format_hostname("", "a", "b", "c", "d", "e"));
    }
}
