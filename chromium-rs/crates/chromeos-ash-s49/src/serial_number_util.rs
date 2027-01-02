// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chromeos/ash/experiences/arc/session/serial_number_util.h` and `.cc`.
//!
//! The Local State preference is taken through [`LocalStatePrefs`]. The
//! `PrefService` of `components-prefs-s2` implements it, and the tests use an
//! in-memory fake.

use std::path::Path;

use chromeos_ash_s38::arc_prefs::ARC_SERIAL_NUMBER_SALT;
use chromium_base::strings::{hex_decode, hex_encode};
use components_prefs_s2::pref_service::PrefService;
use crypto_s1::hash::sha256;
use crypto_s1::primitives::Primitives;
use crypto_s1::random::rand_bytes;
use third_party_api::crypto::SecureRandom;

/// The size of the salt in bytes (`kArcSaltFileSize`).
const ARC_SALT_FILE_SIZE: usize = 16;

/// The length of a serial number (`kMaxHardwareIdLen`).
const MAX_HARDWARE_ID_LEN: usize = 20;

/// The string preferences that the serial number code reads and writes.
pub trait LocalStatePrefs {
    /// `PrefService::GetString`. An unknown or cleared preference is "".
    fn get_string(&self, name: &str) -> String;
    /// `PrefService::SetString`.
    fn set_string(&self, name: &str, value: &str);
    /// `PrefService::ClearPref`.
    fn clear_pref(&self, name: &str);
}

impl LocalStatePrefs for PrefService {
    fn get_string(&self, name: &str) -> String {
        PrefService::get_string(self, name)
    }

    fn set_string(&self, name: &str, value: &str) {
        PrefService::set_string(self, name, value);
    }

    fn clear_pref(&self, name: &str) {
        PrefService::clear_pref(self, name);
    }
}

/// Returns true if `hex_salt` decodes to a salt of `ARC_SALT_FILE_SIZE` bytes,
/// and returns the decoded salt (`IsValidHexSalt`).
fn decode_valid_hex_salt(hex_salt: &str) -> Option<Vec<u8>> {
    let salt = hex_decode(hex_salt)?;
    (salt.len() == ARC_SALT_FILE_SIZE).then_some(salt)
}

/// Generates a unique, 20-character hex string from `chromeos_user` and `salt`
/// which can be used as Android's ro.boot.serialno and ro.serialno properties
/// (`GenerateFakeSerialNumber`).
///
/// The salt is bytes: it may contain NUL and bytes that are not UTF-8.
pub fn generate_fake_serial_number(
    primitives: &dyn Primitives,
    chromeos_user: &str,
    salt: &[u8],
) -> String {
    let mut input = Vec::with_capacity(chromeos_user.len() + salt.len());
    input.extend_from_slice(chromeos_user.as_bytes());
    input.extend_from_slice(salt);
    let hash = sha256(primitives, &input);
    let mut hex = hex_encode(&hash);
    hex.truncate(MAX_HARDWARE_ID_LEN);
    hex
}

/// Generates and returns a serial number from the salt in `local_state` and
/// `chromeos_user` (`GetOrCreateSerialNumber`).
///
/// When `local_state` does not have a valid salt, this creates one. It is
/// random, or a copy of `arc_salt_on_disk` when that is not empty. The salt
/// is stored hex-encoded in `local_state`.
pub fn get_or_create_serial_number(
    primitives: &dyn Primitives,
    rng: &dyn SecureRandom,
    local_state: &dyn LocalStatePrefs,
    chromeos_user: &str,
    arc_salt_on_disk: &[u8],
) -> String {
    debug_assert!(!chromeos_user.is_empty());
    let hex_salt = local_state.get_string(ARC_SERIAL_NUMBER_SALT);
    // The salt is used decoded, to be compatible with the arc-setup code for P.
    let decoded_salt = match decode_valid_hex_salt(&hex_salt) {
        Some(salt) => salt,
        None => {
            // This path is taken 1) on the very first ARC boot, 2) on the first
            // boot after powerwash, 3) on the first boot after upgrading to
            // ARCVM, or 4) when the salt in local state is corrupted.
            let salt = if arc_salt_on_disk.is_empty() {
                // The device doesn't have the salt file for ARC container.
                // Create it from scratch in the same way as ARC container.
                let mut rand_value = [0u8; ARC_SALT_FILE_SIZE];
                rand_bytes(rng, &mut rand_value);
                rand_value.to_vec()
            } else {
                // The device has the one for container. Reuse it for ARCVM.
                debug_assert_eq!(ARC_SALT_FILE_SIZE, arc_salt_on_disk.len());
                arc_salt_on_disk.to_vec()
            };
            local_state.set_string(ARC_SERIAL_NUMBER_SALT, &hex_encode(&salt));
            salt
        }
    };
    generate_fake_serial_number(primitives, chromeos_user, &decoded_salt)
}

/// Reads a salt from `salt_path` and returns it (`ReadSaltOnDisk`).
///
/// Returns `Some` with an empty value when the file does not exist, and when
/// its size is not `ARC_SALT_FILE_SIZE`. Returns `None` when the file exists
/// but cannot be read.
///
/// `on_ui_thread` says whether the caller is on the UI thread. In debug builds
/// (where DCHECKs are on) the function then returns an empty value without
/// reading the file.
pub fn read_salt_on_disk(salt_path: &Path, on_ui_thread: bool) -> Option<Vec<u8>> {
    if on_ui_thread && cfg!(debug_assertions) {
        return Some(Vec::new());
    }
    if std::fs::metadata(salt_path).is_err() {
        return Some(Vec::new());
    }
    let mut salt = match std::fs::read(salt_path) {
        Ok(salt) => salt,
        Err(_) => return None,
    };
    if salt.len() != ARC_SALT_FILE_SIZE {
        salt.clear();
    }
    Some(salt)
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::collections::HashMap;

    use crypto_s1::reference::ReferencePrimitives;

    use super::*;

    /// An in-memory stand-in for the Local State `PrefService`.
    #[derive(Default)]
    struct FakeLocalState {
        strings: RefCell<HashMap<String, String>>,
    }

    impl LocalStatePrefs for FakeLocalState {
        fn get_string(&self, name: &str) -> String {
            self.strings.borrow().get(name).cloned().unwrap_or_default()
        }

        fn set_string(&self, name: &str, value: &str) {
            self.strings
                .borrow_mut()
                .insert(name.to_string(), value.to_string());
        }

        fn clear_pref(&self, name: &str) {
            self.strings.borrow_mut().remove(name);
        }
    }

    /// A deterministic generator that gives different bytes on each call.
    struct CountingRng {
        counter: Cell<u64>,
    }

    impl CountingRng {
        fn new() -> Self {
            Self {
                counter: Cell::new(1),
            }
        }
    }

    impl SecureRandom for CountingRng {
        fn fill(&self, out: &mut [u8]) {
            for byte in out.iter_mut() {
                let mut x = self.counter.get();
                x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
                self.counter.set(x);
                let mut z = x;
                z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
                z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
                *byte = (z ^ (z >> 31)) as u8;
            }
        }
    }

    const PRIMITIVES: ReferencePrimitives = ReferencePrimitives;

    #[test]
    fn generate_fake_serial_number_test() {
        // Check that the function always returns 20-character string.
        assert_eq!(
            20,
            generate_fake_serial_number(&PRIMITIVES, "mytestaccount@gmail.com", b"001122aabbcc")
                .len()
        );
        assert_eq!(20, generate_fake_serial_number(&PRIMITIVES, "", b"").len());
        assert_eq!(
            20,
            generate_fake_serial_number(&PRIMITIVES, "a", b"b").len()
        );

        // Check that the function always returns the same ID for the same
        // account and hwid_raw.
        let id_1 =
            generate_fake_serial_number(&PRIMITIVES, "mytestaccount@gmail.com", b"001122aabbcc");
        let id_2 =
            generate_fake_serial_number(&PRIMITIVES, "mytestaccount@gmail.com", b"001122aabbcc");
        assert_eq!(id_1, id_2);

        // Generate an ID for a different account but for the same machine.
        let id_3 =
            generate_fake_serial_number(&PRIMITIVES, "mytestaccount2@gmail.com", b"001122aabbcc");
        assert_ne!(id_1, id_3);

        // Generate an ID for a different machine but for the same account.
        let id_4 =
            generate_fake_serial_number(&PRIMITIVES, "mytestaccount@gmail.com", b"001122aaddcc");
        assert_ne!(id_1, id_4);

        // Check that the function treats '\0' in |salt| properly.
        let id_5 = generate_fake_serial_number(&PRIMITIVES, "mytestaccount@gmail.com", b"a\0b");
        let id_6 = generate_fake_serial_number(&PRIMITIVES, "mytestaccount@gmail.com", b"a\0c");
        assert_ne!(id_5, id_6);
    }

    #[test]
    fn get_or_create_serial_number_test() {
        const SERIAL_NUMBER_LEN: usize = 20;
        const HEX_SALT_LEN: usize = 32;
        let rng = CountingRng::new();
        let local_state = FakeLocalState::default();
        let chromeos_user = "user@gmail.com";
        let chromeos_user2 = "user2@gmail.com";

        assert!(local_state.get_string(ARC_SERIAL_NUMBER_SALT).is_empty());

        // When neither the pref nor the salt file exists, a random salt is
        // stored in the local state, and a serial number based on the salt is
        // returned.
        let serialno_1 =
            get_or_create_serial_number(&PRIMITIVES, &rng, &local_state, chromeos_user, b"");
        assert!(!serialno_1.is_empty());
        assert_eq!(SERIAL_NUMBER_LEN, serialno_1.len());
        let salt_1 = local_state.get_string(ARC_SERIAL_NUMBER_SALT);
        assert!(!salt_1.is_empty());
        assert_eq!(HEX_SALT_LEN, salt_1.len());

        // Calling the function again returns the same serial/salt.
        assert_eq!(
            serialno_1,
            get_or_create_serial_number(&PRIMITIVES, &rng, &local_state, chromeos_user, b"")
        );
        assert_eq!(salt_1, local_state.get_string(ARC_SERIAL_NUMBER_SALT));

        // A different user gets a different serial number, but the salt stays
        // the same.
        let serialno_2 =
            get_or_create_serial_number(&PRIMITIVES, &rng, &local_state, chromeos_user2, b"");
        assert!(!serialno_2.is_empty());
        assert_eq!(SERIAL_NUMBER_LEN, serialno_2.len());
        assert_ne!(serialno_1, serialno_2);
        assert_eq!(salt_1, local_state.get_string(ARC_SERIAL_NUMBER_SALT));

        // Delete the salt in local state (which is what Chrome OS PowerWash
        // does.)
        local_state.clear_pref(ARC_SERIAL_NUMBER_SALT);
        assert!(local_state.get_string(ARC_SERIAL_NUMBER_SALT).is_empty());

        // Generate the salt and serial for |chromeos_user| again. Verify both
        // are different than the previous ones.
        let serialno_3 =
            get_or_create_serial_number(&PRIMITIVES, &rng, &local_state, chromeos_user, b"");
        assert!(!serialno_3.is_empty());
        assert_eq!(SERIAL_NUMBER_LEN, serialno_3.len());
        assert_ne!(serialno_1, serialno_3);
        let salt_2 = local_state.get_string(ARC_SERIAL_NUMBER_SALT);
        assert!(!salt_2.is_empty());
        assert_eq!(HEX_SALT_LEN, salt_2.len());
        assert_ne!(salt_1, salt_2);

        // Delete the salt in local state again.
        local_state.clear_pref(ARC_SERIAL_NUMBER_SALT);
        assert!(local_state.get_string(ARC_SERIAL_NUMBER_SALT).is_empty());

        // Pass |salt_on_disk| and verify hex-encoded version of the salt is
        // stored in local state.
        let salt_on_disk = b"BAADDECAFC0\0FFEE";
        let salt_on_disk_hex = hex_encode(salt_on_disk);
        let serialno_4 = get_or_create_serial_number(
            &PRIMITIVES,
            &rng,
            &local_state,
            chromeos_user,
            salt_on_disk,
        );
        assert!(!serialno_4.is_empty());
        assert_eq!(SERIAL_NUMBER_LEN, serialno_4.len());
        assert_ne!(serialno_1, serialno_4);
        let salt_3 = local_state.get_string(ARC_SERIAL_NUMBER_SALT);
        assert_eq!(salt_on_disk_hex, salt_3);

        // A different user gets a different serial number, but the salt stays
        // the same. This time, pass a different salt on disk to verify it's
        // ignored when a salt already exists in local state.
        let reversed: Vec<u8> = salt_on_disk.iter().rev().copied().collect();
        let serialno_5 =
            get_or_create_serial_number(&PRIMITIVES, &rng, &local_state, chromeos_user2, &reversed);
        assert!(!serialno_5.is_empty());
        assert_eq!(SERIAL_NUMBER_LEN, serialno_5.len());
        assert_ne!(serialno_4, serialno_5);

        // Local state still has the non-reversed one.
        assert_eq!(
            salt_on_disk_hex,
            local_state.get_string(ARC_SERIAL_NUMBER_SALT)
        );
    }

    // Recovers the state when local state has an invalid hex salt.
    #[test]
    fn get_or_create_serial_number_invalid_local_state_test() {
        const SALT_LEN: usize = 16;
        let rng = CountingRng::new();
        let local_state = FakeLocalState::default();
        let chromeos_user = "user@gmail.com";

        // Manually set an invalid hex salt in local state, then call
        // get_or_create_serial_number. Verify the local state is overwritten by
        // a valid one.
        let invalid_hex_salt_1 = "THIS_IS_NOT_A_HEX_STRING";
        local_state.set_string(ARC_SERIAL_NUMBER_SALT, invalid_hex_salt_1);
        assert!(
            !get_or_create_serial_number(&PRIMITIVES, &rng, &local_state, chromeos_user, b"")
                .is_empty()
        );
        let mut salt = local_state.get_string(ARC_SERIAL_NUMBER_SALT);
        assert!(!salt.is_empty());
        assert_ne!(invalid_hex_salt_1, salt);

        // Do the same with a too short hex salt.
        let buf = [b'x'; SALT_LEN + 1];
        let invalid_hex_salt_2 = hex_encode(&buf[..SALT_LEN - 1]);
        local_state.set_string(ARC_SERIAL_NUMBER_SALT, &invalid_hex_salt_2);
        assert!(
            !get_or_create_serial_number(&PRIMITIVES, &rng, &local_state, chromeos_user, b"")
                .is_empty()
        );
        salt = local_state.get_string(ARC_SERIAL_NUMBER_SALT);
        assert!(!salt.is_empty());
        assert_ne!(invalid_hex_salt_2, salt);

        // Do the same with a too long one.
        let invalid_hex_salt_3 = hex_encode(&buf[..SALT_LEN + 1]);
        local_state.set_string(ARC_SERIAL_NUMBER_SALT, &invalid_hex_salt_3);
        assert!(
            !get_or_create_serial_number(&PRIMITIVES, &rng, &local_state, chromeos_user, b"")
                .is_empty()
        );
        salt = local_state.get_string(ARC_SERIAL_NUMBER_SALT);
        assert!(!salt.is_empty());
        assert_ne!(invalid_hex_salt_3, salt);

        // Test the valid case too.
        let valid_hex_salt = hex_encode(&buf[..SALT_LEN]);
        local_state.set_string(ARC_SERIAL_NUMBER_SALT, &valid_hex_salt);
        assert!(
            !get_or_create_serial_number(&PRIMITIVES, &rng, &local_state, chromeos_user, b"")
                .is_empty()
        );
        salt = local_state.get_string(ARC_SERIAL_NUMBER_SALT);
        assert!(!salt.is_empty());
        assert_eq!(valid_hex_salt, salt);
    }

    // Verifies that the serial number uses the decoded salt.
    #[test]
    fn get_or_create_serial_number_serial_number_computation_test() {
        const SALT_LEN: usize = 16;
        let rng = CountingRng::new();
        let local_state = FakeLocalState::default();
        let chromeos_user = "user@gmail.com";

        // Set the |hex_salt| in local state.
        let hex_salt = hex_encode(&[b'x'; SALT_LEN]);
        local_state.set_string(ARC_SERIAL_NUMBER_SALT, &hex_salt);

        // Get a serial number based on the hex salt.
        let serial_number =
            get_or_create_serial_number(&PRIMITIVES, &rng, &local_state, chromeos_user, b"");
        assert!(!serial_number.is_empty());

        // Computing the serial number with the *hex* salt is not what
        // get_or_create_serial_number does.
        assert_ne!(
            generate_fake_serial_number(&PRIMITIVES, chromeos_user, hex_salt.as_bytes()),
            serial_number
        );
    }

    // Tests that read_salt_on_disk can read a non-ASCII salt.
    #[test]
    fn read_salt_on_disk_test() {
        const SALT_LEN: usize = 16;
        // The file does not exist: the result is a value, and it is empty.
        assert_eq!(
            Some(Vec::new()),
            read_salt_on_disk(Path::new("/nonexistent/path"), false)
        );

        let dir =
            std::env::temp_dir().join(format!("serial_number_util_test_{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        let arc_salt_path = dir.join("arc_salt");
        let expected_salt_value = b"BAADDECAFC0\0FFEE";
        std::fs::write(&arc_salt_path, expected_salt_value).expect("write salt");

        // The function reads the salt file even when it contains '\0'.
        assert_eq!(
            Some(expected_salt_value.to_vec()),
            read_salt_on_disk(&arc_salt_path, false)
        );

        // A path that exists but cannot be read as a file gives no value. A
        // directory is used, because root can read a file whatever its mode.
        let unreadable = dir.join("unreadable");
        std::fs::create_dir_all(&unreadable).expect("create directory");
        assert_eq!(None, read_salt_on_disk(&unreadable, false));

        // A file with corrupted data gives a value that is empty.
        let short = dir.join("arc_salt2");
        std::fs::write(&short, vec![b'x'; SALT_LEN - 1]).expect("write salt");
        assert_eq!(Some(Vec::new()), read_salt_on_disk(&short, false));
        let long = dir.join("arc_salt3");
        std::fs::write(&long, vec![b'x'; SALT_LEN + 1]).expect("write salt");
        assert_eq!(Some(Vec::new()), read_salt_on_disk(&long, false));

        let _ = std::fs::remove_dir_all(&dir);
    }

    // The C++ test runs on the UI thread, and expects an empty value in DCHECK
    // builds. Here the same branch is taken by passing `on_ui_thread`.
    #[test]
    fn read_salt_on_disk_on_ui_thread_test() {
        let dir =
            std::env::temp_dir().join(format!("serial_number_util_ui_test_{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        let arc_salt_path = dir.join("arc_salt");
        let expected_salt_value = b"BAADDECAFC0\0FFEE";
        std::fs::write(&arc_salt_path, expected_salt_value).expect("write salt");

        let salt = read_salt_on_disk(&arc_salt_path, true);
        if cfg!(debug_assertions) {
            assert_eq!(Some(Vec::new()), salt);
        } else {
            assert_eq!(Some(expected_salt_value.to_vec()), salt);
        }

        let _ = std::fs::remove_dir_all(&dir);
    }
}
