// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `printing/client_info_helpers.h` and `.cc`.

use chromium_mojom::printing::mojom::print::{IppClientInfo, IppClientInfo_ClientType};

/// Maximum length limits for 'client-info' member attributes.
pub const CLIENT_INFO_MAX_NAME_LENGTH: usize = 127;
pub const CLIENT_INFO_MAX_PATCHES_LENGTH: usize = 255;
pub const CLIENT_INFO_MAX_STRING_VERSION_LENGTH: usize = 127;
pub const CLIENT_INFO_MAX_VERSION_LENGTH: usize = 64;

/// `ValidateClientType`: the type is one of the enum values of the
/// `client-type` IPP attribute.
fn validate_client_type(client_type: IppClientInfo_ClientType) -> bool {
    let value = client_type as i32;
    value >= IppClientInfo_ClientType::kApplication as i32
        && value <= IppClientInfo_ClientType::kOther as i32
}

/// `IsValidChar`: ASCII letters and digits, `_`, `.` and `-`.
fn is_valid_char(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c == b'.' || c == b'-'
}

/// `ValidateStringMember`: an absent value is valid. A present value must
/// not be longer than `max_length` and must have only valid characters.
fn validate_string_member(value: Option<&[u8]>, max_length: usize) -> bool {
    match value {
        None => true,
        Some(value) => value.len() <= max_length && value.iter().all(|&c| is_valid_char(c)),
    }
}

/// Returns true if all members of `client_info` are valid.
///
/// String members are considered valid if they match the regex `[a-zA-Z0-9_.-]*`
/// and do not exceed the maximum length specified for the respective IPP member
/// attribute. The `client_type` member is valid if it is equal to one of the
/// enum values defined for the `client-type` IPP attribute.
pub fn validate_client_info_item(client_info: &IppClientInfo) -> bool {
    validate_client_type(client_info.client_type)
        && validate_string_member(
            Some(client_info.client_name.as_bytes()),
            CLIENT_INFO_MAX_NAME_LENGTH,
        )
        && validate_string_member(
            Some(client_info.client_string_version.as_bytes()),
            CLIENT_INFO_MAX_STRING_VERSION_LENGTH,
        )
        && validate_string_member(
            client_info.client_patches.as_deref().map(str::as_bytes),
            CLIENT_INFO_MAX_PATCHES_LENGTH,
        )
        && validate_string_member(
            client_info.client_version.as_deref().map(str::as_bytes),
            CLIENT_INFO_MAX_VERSION_LENGTH,
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::printing::mojom::print::IppClientInfo_ClientType as ClientType;

    fn info(
        client_type: ClientType,
        name: &str,
        patches: Option<&str>,
        string_version: &str,
        version: Option<&str>,
    ) -> IppClientInfo {
        IppClientInfo {
            client_type,
            client_name: name.to_owned(),
            client_patches: patches.map(str::to_owned),
            client_string_version: string_version.to_owned(),
            client_version: version.map(str::to_owned),
        }
    }

    #[test]
    fn valid_with_all_fields() {
        let client_info = info(
            ClientType::kOperatingSystem,
            "a-",
            Some("a.1-B_"),
            "B_",
            Some("1."),
        );
        assert!(validate_client_info_item(&client_info));
    }

    #[test]
    fn valid_with_missing_fields() {
        let client_info = info(ClientType::kApplication, "a-", None, "1.", None);
        assert!(validate_client_info_item(&client_info));
    }

    #[test]
    fn valid_with_empty_fields() {
        let client_info = info(ClientType::kOther, "", Some(""), "", Some(""));
        assert!(validate_client_info_item(&client_info));
    }

    #[test]
    fn valid_boundary_chars() {
        let client_info = info(
            ClientType::kOther,
            "09AZaz_.-",
            Some(&"z".repeat(CLIENT_INFO_MAX_PATCHES_LENGTH)),
            &"9".repeat(CLIENT_INFO_MAX_STRING_VERSION_LENGTH),
            Some(&"A".repeat(CLIENT_INFO_MAX_VERSION_LENGTH)),
        );
        assert!(validate_client_info_item(&client_info));
    }

    #[test]
    fn invalid_chars() {
        let valid = info(ClientType::kOther, "name", Some("patch"), "version", None);

        let mut client_info = valid.clone();
        client_info.client_name = " ".to_owned();
        assert!(!validate_client_info_item(&client_info));

        let mut client_info = valid.clone();
        client_info.client_patches = Some(";".to_owned());
        assert!(!validate_client_info_item(&client_info));

        let mut client_info = valid.clone();
        client_info.client_version = Some("\\".to_owned());
        assert!(!validate_client_info_item(&client_info));

        let mut client_info = valid.clone();
        client_info.client_string_version = "{".to_owned();
        assert!(!validate_client_info_item(&client_info));

        let invalid_values: [&[u8]; 9] = [
            b"/",
            b":",
            b"@",
            b"[",
            b"`",
            b"a\nb",
            b"a\0b",
            b"\x80",
            b"\xC3\xA9",
        ];
        for invalid_value in invalid_values {
            // Values are bytes in C++ std::string. Only ASCII is valid here.
            let text = String::from_utf8_lossy(invalid_value).into_owned();
            let mut client_info = valid.clone();
            client_info.client_name = text;
            assert!(
                !validate_client_info_item(&client_info),
                "{invalid_value:?}"
            );
        }
    }

    #[test]
    fn invalid_range() {
        let valid = info(ClientType::kOther, "name", Some("patch"), "version", None);

        let mut client_info = valid.clone();
        client_info.client_name = "A".repeat(CLIENT_INFO_MAX_NAME_LENGTH + 1);
        assert!(!validate_client_info_item(&client_info));

        let mut client_info = valid.clone();
        client_info.client_patches = Some("A".repeat(CLIENT_INFO_MAX_PATCHES_LENGTH + 1));
        assert!(!validate_client_info_item(&client_info));

        let mut client_info = valid.clone();
        client_info.client_version = Some("A".repeat(CLIENT_INFO_MAX_VERSION_LENGTH + 1));
        assert!(!validate_client_info_item(&client_info));

        let mut client_info = valid.clone();
        client_info.client_string_version = "A".repeat(CLIENT_INFO_MAX_STRING_VERSION_LENGTH + 1);
        assert!(!validate_client_info_item(&client_info));

        // The C++ test also sets `client_type` to values outside the enum. A Rust
        // enum cannot hold those values, so that part is not ported.
    }
}
