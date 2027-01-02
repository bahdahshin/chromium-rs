// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/smb_client/smb_file_system_id.{h,cc}`.
//!
//! File system ids are byte strings: the share path is kept as its encoded
//! bytes, so paths that are not UTF-8 survive a round trip.

use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use chromium_base::token::Random;

const DELIMITER: &[u8] = b"@@";
const KERBEROS_SYMBOL: &[u8] = b"kerberos_chromad";
const USER_PREFIX: &[u8] = b"user=";
const RANDOM_ID_BYTES: usize = 8;

/// `base::TRIM_WHITESPACE` on a `std::string`: the six ASCII whitespace
/// characters, as `chromium_base::strings::trim_ascii_whitespace` does.
fn trim_ascii_whitespace_bytes(mut text: &[u8]) -> &[u8] {
    while let [first, rest @ ..] = text {
        if matches!(*first, b' ' | b'\t' | b'\n' | b'\r' | 0x0B | 0x0C) {
            text = rest;
        } else {
            break;
        }
    }
    while let [rest @ .., last] = text {
        if matches!(*last, b' ' | b'\t' | b'\n' | b'\r' | 0x0B | 0x0C) {
            text = rest;
        } else {
            break;
        }
    }
    text
}

/// `SplitStringUsingSubstr(input, delimiter, TRIM_WHITESPACE, SPLIT_WANT_ALL)`:
/// splits at each occurrence of `delimiter`, trims each part, and keeps the
/// empty parts.
fn split_using_substr_trimmed(input: &[u8], delimiter: &[u8]) -> Vec<Vec<u8>> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut i = 0;
    while i + delimiter.len() <= input.len() {
        let is_delimiter = match input.get(i..i + delimiter.len()) {
            Some(candidate) => candidate == delimiter,
            None => false,
        };
        if is_delimiter {
            if let Some(part) = input.get(start..i) {
                parts.push(trim_ascii_whitespace_bytes(part).to_vec());
            }
            i += delimiter.len();
            start = i;
        } else {
            i += 1;
        }
    }
    if let Some(part) = input.get(start..) {
        parts.push(trim_ascii_whitespace_bytes(part).to_vec());
    }
    parts
}

/// `GetComponents`. Panics when the id does not have 2 or 3 components, as the
/// `CHECK`s of the C++ do.
fn get_components(file_system_id: &[u8]) -> Vec<Vec<u8>> {
    let components = split_using_substr_trimmed(file_system_id, DELIMITER);

    assert!(
        components.len() >= 2,
        "CHECK_GE(components.size(), 2u) failed"
    );
    assert!(
        components.len() <= 3,
        "CHECK_LE(components.size(), 3u) failed"
    );

    components
}

/// `GenerateRandomId`: 8 random bytes in hex, so that the id has no '@'.
fn generate_random_id(random: &dyn Random) -> Vec<u8> {
    let mut rand_bytes = [0u8; RANDOM_ID_BYTES];
    let mut filled = 0;
    while filled < RANDOM_ID_BYTES {
        for byte in random.next_u64().to_le_bytes() {
            if filled < RANDOM_ID_BYTES {
                if let Some(slot) = rand_bytes.get_mut(filled) {
                    *slot = byte;
                }
                filled += 1;
            }
        }
    }
    chromium_base::strings::hex_encode(&rand_bytes).into_bytes()
}

/// `base::StrCat({GenerateRandomId(), kDelimiter, share_path.value()})`.
fn base_file_system_id(share_path: &Path, random: &dyn Random) -> Vec<u8> {
    let mut id = generate_random_id(random);
    id.extend_from_slice(DELIMITER);
    id.extend_from_slice(share_path.as_os_str().as_bytes());
    id
}

/// `CreateFileSystemId`.
pub fn create_file_system_id(
    share_path: &Path,
    is_kerberos_chromad: bool,
    random: &dyn Random,
) -> Vec<u8> {
    let mut file_system_id = base_file_system_id(share_path, random);
    if is_kerberos_chromad {
        file_system_id.extend_from_slice(DELIMITER);
        file_system_id.extend_from_slice(KERBEROS_SYMBOL);
    }
    file_system_id
}

/// `CreateFileSystemIdForUser`. Panics when `username` contains a backslash,
/// which the C++ rejects with a `CHECK`.
pub fn create_file_system_id_for_user(
    share_path: &Path,
    username: &[u8],
    random: &dyn Random,
) -> Vec<u8> {
    // Disallow down-level logon names.
    assert!(
        !username.contains(&b'\\'),
        "CHECK_EQ(username.find('\\\\'), npos) failed"
    );
    let mut id = base_file_system_id(share_path, random);
    if username.is_empty() {
        return id;
    }
    id.extend_from_slice(DELIMITER);
    id.extend_from_slice(USER_PREFIX);
    id.extend_from_slice(username);
    id
}

/// `GetSharePathFromFileSystemId`. Panics when the id is malformed, as
/// `GetComponents` does.
pub fn get_share_path_from_file_system_id(file_system_id: &[u8]) -> PathBuf {
    let components = get_components(file_system_id);
    // `GetComponents` guarantees at least two components.
    let share = components.get(1).map(Vec::as_slice).unwrap_or_default();
    PathBuf::from(OsStr::from_bytes(share))
}

/// `IsKerberosChromadFileSystemId`.
pub fn is_kerberos_chromad_file_system_id(file_system_id: &[u8]) -> bool {
    let components = get_components(file_system_id);
    components.len() >= 3 && components.get(2).map(Vec::as_slice) == Some(KERBEROS_SYMBOL)
}

/// `GetUserFromFileSystemId`. Returns the user name in bytes, or `None` if the
/// id has no `user=` component.
pub fn get_user_from_file_system_id(file_system_id: &[u8]) -> Option<Vec<u8>> {
    let components = get_components(file_system_id);
    if components.len() < 3 {
        return None;
    }
    let component = components.get(2)?;
    let remainder = component.strip_prefix(USER_PREFIX)?;
    Some(remainder.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::token::TestRandom;
    use std::cell::Cell;

    fn random() -> TestRandom {
        TestRandom(Cell::new(7))
    }

    #[test]
    fn create_file_system_id_has_random_hex_prefix_and_share() {
        let id = create_file_system_id(Path::new("smb://server/share"), false, &random());
        let text = String::from_utf8_lossy(&id).into_owned();
        let (hex, rest) = text.split_once("@@").unwrap_or_default();
        assert_eq!(hex.len(), 16);
        assert!(hex.bytes().all(|b| b.is_ascii_hexdigit()));
        assert_eq!(rest, "smb://server/share");
        assert!(!is_kerberos_chromad_file_system_id(&id));
        assert_eq!(get_user_from_file_system_id(&id), None);
    }

    #[test]
    fn create_kerberos_id_adds_symbol() {
        let id = create_file_system_id(Path::new("/share"), true, &random());
        assert!(is_kerberos_chromad_file_system_id(&id));
        assert_eq!(
            get_share_path_from_file_system_id(&id),
            PathBuf::from("/share")
        );
    }

    #[test]
    fn create_for_user_round_trips_user() {
        let id = create_file_system_id_for_user(Path::new("/share"), b"alice", &random());
        assert_eq!(get_user_from_file_system_id(&id), Some(b"alice".to_vec()));
        assert!(!is_kerberos_chromad_file_system_id(&id));
        assert_eq!(
            get_share_path_from_file_system_id(&id),
            PathBuf::from("/share")
        );
    }

    #[test]
    fn create_for_empty_user_has_no_user_component() {
        let id = create_file_system_id_for_user(Path::new("/share"), b"", &random());
        assert_eq!(id.windows(2).filter(|w| *w == b"@@").count(), 1);
        assert_eq!(get_user_from_file_system_id(&id), None);
    }

    #[test]
    #[should_panic(expected = "CHECK_EQ")]
    fn create_for_user_rejects_down_level_name() {
        let _ = create_file_system_id_for_user(Path::new("/share"), b"DOMAIN\\alice", &random());
    }

    #[test]
    fn parses_trimmed_components_and_keeps_bytes() {
        let id = b"0123456789abcdef  @@ /share/\xff  @@ user=bob ";
        assert_eq!(
            get_share_path_from_file_system_id(id),
            PathBuf::from(OsStr::from_bytes(b"/share/\xff"))
        );
        assert_eq!(get_user_from_file_system_id(id), Some(b"bob".to_vec()));
    }

    #[test]
    fn user_prefix_is_case_sensitive() {
        let id = b"0123@@/share@@User=bob";
        assert_eq!(get_user_from_file_system_id(id), None);
    }

    #[test]
    #[should_panic(expected = "CHECK_GE")]
    fn id_without_delimiter_panics() {
        let _ = get_share_path_from_file_system_id(b"no-delimiter");
    }

    #[test]
    #[should_panic(expected = "CHECK_LE")]
    fn id_with_four_components_panics() {
        let _ = is_kerberos_chromad_file_system_id(b"a@@b@@c@@d");
    }

    /// The random part of an id is 16 word characters, as `kRandomIdRegex` checks.
    fn has_random_prefix(id: &[u8], suffix: &str) -> bool {
        let Some(rest) = id.strip_suffix(suffix.as_bytes()) else {
            return false;
        };
        rest.len() == 16 + "@@smb://192.168.0.0/test".len()
            && rest
                .get(..16)
                .is_some_and(|hex| hex.iter().all(u8::is_ascii_hexdigit))
            && rest
                .get(16..)
                .is_some_and(|tail| tail.starts_with(b"@@smb://192.168.0.0/test"))
    }

    #[test]
    fn should_create_file_system_id_correctly() {
        let share_path = Path::new("smb://192.168.0.0/test");
        let id = create_file_system_id(share_path, false, &random());
        assert!(has_random_prefix(&id, ""));
        assert_eq!(id.len(), 16 + "@@smb://192.168.0.0/test".len());

        let kerberos_id = create_file_system_id(share_path, true, &random());
        assert!(has_random_prefix(&kerberos_id, "@@kerberos_chromad"));
    }

    #[test]
    fn create_file_system_id_for_user_matches() {
        let share_path = Path::new("smb://192.168.0.0/test");
        let id = create_file_system_id_for_user(share_path, b"foobar", &random());
        assert!(id.ends_with(b"@@smb://192.168.0.0/test@@user=foobar"));
        assert!(has_random_prefix(&id, "@@user=foobar"));

        let user_workgroup = b"foobar@accounts.baz.com";
        let id = create_file_system_id_for_user(share_path, user_workgroup, &random());
        assert!(id.ends_with(b"@@smb://192.168.0.0/test@@user=foobar@accounts.baz.com"));
    }

    #[test]
    fn should_parse_share_path_correctly() {
        // Existing users might have saved shares with these ids.
        assert_eq!(
            get_share_path_from_file_system_id(b"12@@smb://192.168.0.0/test"),
            PathBuf::from("smb://192.168.0.0/test")
        );
        assert_eq!(
            get_share_path_from_file_system_id(b"13@@smb://192.168.0.1/test@@kerberos_chromad"),
            PathBuf::from("smb://192.168.0.1/test")
        );
        assert_eq!(
            get_share_path_from_file_system_id(
                b"EFAFF3864D0FE389@@smb://192.168.0.1/test@@kerberos_chromad"
            ),
            PathBuf::from("smb://192.168.0.1/test")
        );
    }

    #[test]
    fn is_kerberos_chromad_returns_correctly() {
        assert!(is_kerberos_chromad_file_system_id(
            b"13@@smb://192.168.0.1/test@@kerberos_chromad"
        ));
        assert!(!is_kerberos_chromad_file_system_id(
            b"12@@smb://192.168.0.0/test"
        ));
    }

    #[test]
    fn get_user_from_file_system_id_returns_user_and_workgroup() {
        assert_eq!(
            get_user_from_file_system_id(b"EFAFF3864D0FE389@@smb://192.168.0.1/test@@user=foobar"),
            Some(b"foobar".to_vec())
        );
        assert_eq!(
            get_user_from_file_system_id(
                b"EFAFF3864D0FE389@@smb://192.168.0.1/test@@user=foobar@accounts.baz.com"
            ),
            Some(b"foobar@accounts.baz.com".to_vec())
        );
    }

    #[test]
    fn get_user_from_file_system_id_no_user() {
        assert_eq!(
            get_user_from_file_system_id(b"EFAFF3864D0FE389@@smb://192.168.0.1/test"),
            None
        );
        assert_eq!(
            get_user_from_file_system_id(
                b"EFAFF3864D0FE389@@smb://192.168.0.1/test@@kerberos_chromad"
            ),
            None
        );
        assert_eq!(
            get_user_from_file_system_id(
                b"EFAFF3864D0FE389@@smb://192.168.0.1/test@@unrecognised_field"
            ),
            None
        );
    }
}
