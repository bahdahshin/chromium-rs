// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/bluetooth/web_bluetooth_device_id.h`,
//! with `third_party/blink/common/bluetooth/web_bluetooth_device_id.cc`.
//!
//! The C++ `CHECK`s are `assert!`s with a `# Panics` note. `Create` takes the
//! random source as a parameter: it reads two `u64` values from [`Random`] and
//! stores them little-endian, where C++ calls `crypto::RandBytes`.

use chromium_base::strings::{base64_decode, base64_encode};
use chromium_base::token::Random;
use std::cmp::Ordering;
use std::fmt;
use std::hash::{Hash, Hasher};

/// `WebBluetoothDeviceIdKey`: 128 bits.
pub type WebBluetoothDeviceIdKey = [u8; 16];

/// `blink::WebBluetoothDeviceId`. The default value is invalid.
#[derive(Clone, Copy, Debug, Default)]
pub struct WebBluetoothDeviceId {
    device_id: WebBluetoothDeviceIdKey,
    is_initialized: bool,
}

impl WebBluetoothDeviceId {
    /// `WebBluetoothDeviceId(const WebBluetoothDeviceIdKey&)`.
    pub fn new(device_id: WebBluetoothDeviceIdKey) -> Self {
        Self {
            device_id,
            is_initialized: true,
        }
    }

    /// `explicit WebBluetoothDeviceId(const std::string&)`.
    ///
    /// # Panics
    ///
    /// If `encoded_device_id` is not a base64 string of 16 bytes.
    pub fn from_encoded(encoded_device_id: &str) -> Self {
        let decoded = base64_decode(encoded_device_id);
        assert!(decoded.is_some(), "WebBluetoothDeviceId: not base64");
        let decoded = decoded.unwrap_or_default();
        assert!(
            decoded.len() == std::mem::size_of::<WebBluetoothDeviceIdKey>(),
            "WebBluetoothDeviceId: wrong length"
        );
        let mut device_id = [0u8; 16];
        device_id.copy_from_slice(&decoded);
        Self::new(device_id)
    }

    /// `DeviceIdInBase64()`.
    ///
    /// # Panics
    ///
    /// If the id is not valid.
    pub fn device_id_in_base64(&self) -> String {
        assert!(self.is_valid(), "WebBluetoothDeviceId is not initialized");
        base64_encode(&self.device_id)
    }

    /// `str()`: the serialization, the base64 of the id.
    pub fn str(&self) -> String {
        self.device_id_in_base64()
    }

    /// `DeviceId()`: the getter of the key.
    ///
    /// # Panics
    ///
    /// If the id is not valid.
    pub fn device_id(&self) -> &WebBluetoothDeviceIdKey {
        assert!(self.is_valid(), "WebBluetoothDeviceId is not initialized");
        &self.device_id
    }

    /// `Create()`: a random id, from two values of `random`.
    pub fn create(random: &dyn Random) -> Self {
        let mut bytes = [0u8; 16];
        bytes[..8].copy_from_slice(&random.next_u64().to_le_bytes());
        bytes[8..].copy_from_slice(&random.next_u64().to_le_bytes());
        Self::new(bytes)
    }

    /// `static IsValid(const std::string&)`: whether the text is a base64 string
    /// of 16 bytes.
    pub fn is_valid_encoded(encoded_device_id: &str) -> bool {
        match base64_decode(encoded_device_id) {
            Some(decoded) => decoded.len() == std::mem::size_of::<WebBluetoothDeviceIdKey>(),
            None => false,
        }
    }

    /// `IsValid()`: whether the id was initialized.
    pub fn is_valid(&self) -> bool {
        self.is_initialized
    }
}

impl PartialEq for WebBluetoothDeviceId {
    /// `operator==`, which compares the keys and so requires valid ids.
    fn eq(&self, other: &Self) -> bool {
        self.device_id() == other.device_id()
    }
}

impl Eq for WebBluetoothDeviceId {}

impl PartialOrd for WebBluetoothDeviceId {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for WebBluetoothDeviceId {
    /// `operator<`: compares the base64 strings.
    fn cmp(&self, other: &Self) -> Ordering {
        self.str().cmp(&other.str())
    }
}

impl Hash for WebBluetoothDeviceId {
    /// Hashes the serialization, as `WebBluetoothDeviceIdHash` does.
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.str().hash(state);
    }
}

impl fmt::Display for WebBluetoothDeviceId {
    /// `operator<<(std::ostream&, ...)`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    const ENCODED: &str = "AAECAwQFBgcICQoLDA0ODw==";

    struct CountingRandom(Cell<u64>);

    impl Random for CountingRandom {
        fn next_u64(&self) -> u64 {
            let v = self.0.get();
            self.0.set(v + 1);
            v
        }
    }

    fn key() -> WebBluetoothDeviceIdKey {
        let mut key = [0u8; 16];
        for (i, b) in key.iter_mut().enumerate() {
            *b = i as u8;
        }
        key
    }

    #[test]
    fn encodes_the_key() {
        let id = WebBluetoothDeviceId::new(key());
        assert_eq!(id.str(), ENCODED);
        assert_eq!(id.device_id_in_base64(), ENCODED);
        assert_eq!(id.to_string(), ENCODED);
    }

    #[test]
    fn decodes_the_key() {
        let id = WebBluetoothDeviceId::from_encoded(ENCODED);
        assert_eq!(id.device_id(), &key());
        assert!(id.is_valid());
    }

    #[test]
    fn default_is_invalid() {
        assert!(!WebBluetoothDeviceId::default().is_valid());
    }

    #[test]
    fn is_valid_encoded_checks_the_length() {
        assert!(WebBluetoothDeviceId::is_valid_encoded(ENCODED));
        // 15 bytes, encoded.
        assert!(!WebBluetoothDeviceId::is_valid_encoded(
            "AAECAwQFBgcICQoLDA0O"
        ));
        assert!(!WebBluetoothDeviceId::is_valid_encoded("not base64!"));
        assert!(!WebBluetoothDeviceId::is_valid_encoded(""));
    }

    #[test]
    fn create_uses_two_random_values() {
        let random = CountingRandom(Cell::new(1));
        let id = WebBluetoothDeviceId::create(&random);
        let mut expected = [0u8; 16];
        expected[..8].copy_from_slice(&1u64.to_le_bytes());
        expected[8..].copy_from_slice(&2u64.to_le_bytes());
        assert_eq!(id.device_id(), &expected);
    }

    #[test]
    fn equality_and_order_use_the_key_and_the_text() {
        let a = WebBluetoothDeviceId::new(key());
        let b = WebBluetoothDeviceId::from_encoded(ENCODED);
        let mut other_key = key();
        other_key[15] = 0xff;
        let c = WebBluetoothDeviceId::new(other_key);
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert_eq!(a.cmp(&c), a.str().cmp(&c.str()));
    }

    #[test]
    #[should_panic(expected = "not initialized")]
    fn device_id_of_default_panics() {
        let _ = WebBluetoothDeviceId::default().device_id();
    }

    // Port of web_bluetooth_device_id_unittest.cc, with the same inputs and
    // expected values. The C++ `EXPECT_DEATH_IF_SUPPORTED` checks are
    // `catch_unwind` checks here: a CHECK of the C++ is a panic of the port.

    /// `true` when `f` panics, as a C++ death test expects.
    fn dies<R>(f: impl FnOnce() -> R + std::panic::UnwindSafe) -> bool {
        std::panic::catch_unwind(f).is_err()
    }

    const VALID_DEVICE_ID1: &str = "123456789012345678901A==";
    const VALID_DEVICE_ID2: &str = "AbCdEfGhIjKlMnOpQrS+/Q==";
    const INVALID_LONG_DEVICE_ID: &str = "12345678901234567890123=";
    const INVALID_SHORT_DEVICE_ID: &str = "12345678901234567890";
    const INVALID_CHARACTER_DEVICE_ID: &str = "123456789012345678901*==";
    const INVALID_LENGTH_DEVICE_ID: &str = "123456789012345678901";

    const VALID_ARR_DEVICE_ID1: WebBluetoothDeviceIdKey =
        [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];
    const VALID_ARR_DEVICE_ID2: WebBluetoothDeviceIdKey = [
        11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26,
    ];

    #[test]
    fn default_constructor() {
        let default_id1 = WebBluetoothDeviceId::default();
        let default_id2 = WebBluetoothDeviceId::default();
        let valid_id = WebBluetoothDeviceId::from_encoded(VALID_DEVICE_ID1);

        assert!(dies(|| default_id1.str()));
        assert!(dies(|| default_id2.str()));
        assert!(WebBluetoothDeviceId::is_valid_encoded(&valid_id.str()));

        assert!(dies(|| default_id1 == default_id2));
        assert!(dies(|| default_id1 != default_id2));

        assert!(dies(|| default_id1 == valid_id));
        assert!(dies(|| valid_id == default_id1));

        assert!(dies(|| default_id1 != valid_id));
        assert!(dies(|| valid_id != default_id1));
    }

    #[test]
    fn str_constructor() {
        let valid1 = WebBluetoothDeviceId::from_encoded(VALID_DEVICE_ID1);
        let valid2 = WebBluetoothDeviceId::from_encoded(VALID_DEVICE_ID2);

        assert!(valid1 == valid1);
        assert!(valid2 == valid2);

        assert!(valid1 != valid2);

        assert!(dies(|| WebBluetoothDeviceId::from_encoded("")));
        assert!(dies(|| WebBluetoothDeviceId::from_encoded(
            INVALID_LONG_DEVICE_ID
        )));
        assert!(dies(|| WebBluetoothDeviceId::from_encoded(
            INVALID_SHORT_DEVICE_ID
        )));
        assert!(dies(|| WebBluetoothDeviceId::from_encoded(
            INVALID_CHARACTER_DEVICE_ID
        )));
        assert!(dies(|| WebBluetoothDeviceId::from_encoded(
            INVALID_LENGTH_DEVICE_ID
        )));
    }

    #[test]
    fn arr_constructor() {
        let valid1 = WebBluetoothDeviceId::new(VALID_ARR_DEVICE_ID1);
        let valid2 = WebBluetoothDeviceId::new(VALID_ARR_DEVICE_ID2);

        assert!(valid1 == valid1);
        assert!(valid2 == valid2);
        assert!(valid1 != valid2);
    }

    #[test]
    fn is_valid_valid() {
        assert!(WebBluetoothDeviceId::is_valid_encoded(VALID_DEVICE_ID1));
        assert!(WebBluetoothDeviceId::is_valid_encoded(VALID_DEVICE_ID2));
    }

    #[test]
    fn is_valid_invalid() {
        assert!(!WebBluetoothDeviceId::is_valid_encoded(""));
        assert!(!WebBluetoothDeviceId::is_valid_encoded(
            INVALID_LONG_DEVICE_ID
        ));
        assert!(!WebBluetoothDeviceId::is_valid_encoded(
            INVALID_SHORT_DEVICE_ID
        ));
        assert!(!WebBluetoothDeviceId::is_valid_encoded(
            INVALID_CHARACTER_DEVICE_ID
        ));
        assert!(!WebBluetoothDeviceId::is_valid_encoded(
            INVALID_LENGTH_DEVICE_ID
        ));
    }

    #[test]
    fn create_generates_a_valid_device_id() {
        // Tests that Create generates a valid Device Id.
        let id = WebBluetoothDeviceId::create(&chromium_base::token::SystemRandom);
        assert!(WebBluetoothDeviceId::is_valid_encoded(&id.str()));
    }
}
