// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/webauthn/gpm_pin_crypto.h` and `gpm_pin_crypto.cc`.
//!
//! The PIN is stored as a scrypt hash, and the wrapped PIN is encrypted to the
//! security domain secret.
//!
//! The generated class `webauthn_pb::EnclaveLocalState_WrappedPIN` is not in
//! `chromium-proto`. [`WrappedPin`] holds the same fields, with the field
//! numbers and enum values of `chrome/browser/webauthn/proto/enclave_local_state.proto`,
//! and [`WrappedPin::serialize_as_string`] writes the proto3 wire format.
//!
//! The cryptography is taken as the [`PinCrypto`] trait: random bytes, scrypt,
//! HKDF-SHA256 and AES-256-GCM. The C++ `SubtlePassKey` is passed to the scrypt
//! call, as in C++.

use chrome_installer_s1::device::fido::enclave::types::ClaimedPin;
use components_cbor_s1::values::{MapValue, Value};
use components_cbor_s1::writer::Writer as CborWriter;
use crypto_s1::subtle_passkey::SubtlePassKey;

/// `crypto::SubtlePassKey` for the scrypt call (`webauthn::MakeCryptoPassKey`).
pub fn make_crypto_pass_key() -> SubtlePassKey {
    SubtlePassKey::new()
}

/// The cryptography that the PIN code uses.
pub trait PinCrypto {
    /// `crypto::RandBytes`.
    fn rand_bytes(&self, out: &mut [u8]);

    /// `crypto::kdf::Scrypt` with the parameters `cost`, `block_size` and
    /// `parallelization`, and `max_memory_bytes` (0 for the library default).
    /// It fills `out`.
    #[allow(clippy::too_many_arguments)]
    fn scrypt(
        &self,
        cost: u64,
        block_size: u64,
        parallelization: u64,
        max_memory_bytes: u64,
        password: &[u8],
        salt: &[u8],
        out: &mut [u8],
        passkey: SubtlePassKey,
    );

    /// `crypto::kdf::Hkdf<32>` with SHA-256.
    fn hkdf_sha256_32(&self, secret: &[u8], salt: &[u8], info: &[u8]) -> [u8; 32];

    /// `crypto::Aead` with `AES_256_GCM`, sealing `plaintext`. The result is
    /// the ciphertext followed by the tag. Returns `None` if the key is not 32
    /// bytes.
    fn aes_256_gcm_seal(
        &self,
        key: &[u8],
        nonce: &[u8; 12],
        additional_data: &[u8],
        plaintext: &[u8],
    ) -> Option<Vec<u8>>;
}

/// `webauthn_pb::EnclaveLocalState_WrappedPIN::Form`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Form {
    /// Never used. Only for detecting when the form is missing.
    #[default]
    Unspecified = 0,
    /// The GPM PIN is six digits.
    SixDigits = 1,
    /// The GPM PIN is an arbitrary, alphanumeric string.
    Arbitrary = 2,
}

/// `webauthn_pb::EnclaveLocalState_WrappedPIN::Hash`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Hash {
    #[default]
    Unspecified = 0,
    Scrypt = 1,
}

/// `webauthn_pb::EnclaveLocalState_WrappedPIN`: the PIN, as stored locally.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WrappedPin {
    /// Field 1: the PIN, encrypted to the security domain secret.
    pub wrapped_pin: Vec<u8>,
    /// Field 2: a key that encrypts claimed PIN hashes.
    pub claim_key: Vec<u8>,
    /// Field 4.
    pub form: Form,
    /// Field 5.
    pub hash: Hash,
    /// Field 6: the scrypt `N` parameter.
    pub hash_difficulty: i32,
    /// Field 7: the scrypt salt.
    pub hash_salt: Vec<u8>,
}

impl WrappedPin {
    /// `SerializeAsString`: the proto3 wire format. Fields are written in
    /// order, and fields with their default value are left out.
    pub fn serialize_as_string(&self) -> Vec<u8> {
        let mut out = Vec::new();
        put_bytes_field(&mut out, 1, &self.wrapped_pin);
        put_bytes_field(&mut out, 2, &self.claim_key);
        put_varint_field(&mut out, 4, self.form as u64);
        put_varint_field(&mut out, 5, self.hash as u64);
        // An int32 is sign-extended to 64 bits for the varint.
        put_varint_field(&mut out, 6, i64::from(self.hash_difficulty) as u64);
        put_bytes_field(&mut out, 7, &self.hash_salt);
        out
    }
}

/// Appends a varint.
fn put_varint(out: &mut Vec<u8>, mut value: u64) {
    loop {
        let byte = (value & 0x7f) as u8;
        value >>= 7;
        if value == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}

/// Appends a varint field, unless its value is zero.
fn put_varint_field(out: &mut Vec<u8>, field: u64, value: u64) {
    if value != 0 {
        put_varint(out, field << 3);
        put_varint(out, value);
    }
}

/// Appends a length-delimited field, unless it is empty.
fn put_bytes_field(out: &mut Vec<u8>, field: u64, value: &[u8]) {
    if !value.is_empty() {
        put_varint(out, (field << 3) | 2);
        put_varint(out, value.len() as u64);
        out.extend_from_slice(value);
    }
}

/// `PinMetadata`: public metadata about a PIN, which is recorded in the vault
/// metadata so that the UI can show the right input.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PinMetadata {
    /// The scrypt `N` parameter.
    pub n: i32,
    pub is_six_digits: bool,
    pub salt: [u8; 16],
}

impl PinMetadata {
    /// `PinMetadata::FromProto`.
    ///
    /// # Panics
    ///
    /// Panics if the salt is not 16 bytes, as the C++ `CHECK_EQ` does.
    pub fn from_proto(pin: &WrappedPin) -> Self {
        assert_eq!(pin.hash_salt.len(), 16);
        let mut salt = [0u8; 16];
        salt.copy_from_slice(&pin.hash_salt);
        Self {
            n: pin.hash_difficulty,
            is_six_digits: pin.form == Form::SixDigits,
            salt,
        }
    }
}

/// `HashedPIN`: a PIN that was hashed with scrypt. Its hash is cleared when it
/// is dropped.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HashedPin {
    pub metadata: PinMetadata,
    pub hashed: [u8; 32],
}

impl Drop for HashedPin {
    fn drop(&mut self) {
        self.hashed.fill(0);
    }
}

impl HashedPin {
    /// `HashedPIN::ToWrappedPIN`: copies the values into a `WrappedPIN` with a
    /// random claim key. The `wrapped_pin` field is left empty, for the caller
    /// to fill in.
    pub fn to_wrapped_pin(&self, crypto: &dyn PinCrypto) -> WrappedPin {
        let mut claim_key = [0u8; 32];
        crypto.rand_bytes(&mut claim_key);
        WrappedPin {
            claim_key: claim_key.to_vec(),
            form: if self.metadata.is_six_digits {
                Form::SixDigits
            } else {
                Form::Arbitrary
            },
            hash: Hash::Scrypt,
            hash_difficulty: self.metadata.n,
            hash_salt: self.metadata.salt.to_vec(),
            ..Default::default()
        }
    }
}

/// `CheckPINInvariants`: returns `None` when the stored PIN is well formed.
/// Otherwise it returns the line of this file where the check failed, which
/// is what `__LINE__` gives in C++.
pub fn check_pin_invariants(wrapped_pin: &WrappedPin) -> Option<u32> {
    // The nonce is 12 bytes, and the tag is 16 bytes, so this establishes a
    // lower bound of one byte of plaintext.
    if wrapped_pin.wrapped_pin.len() < 12 + 1 + 16 {
        return Some(line!());
    }
    if wrapped_pin.claim_key.len() != 32 {
        return Some(line!());
    }
    if wrapped_pin.form == Form::Unspecified {
        return Some(line!());
    }
    if wrapped_pin.hash == Hash::Unspecified {
        return Some(line!());
    }
    if wrapped_pin.hash_difficulty <= 0 {
        return Some(line!());
    }
    if wrapped_pin.hash_salt.is_empty() {
        return Some(line!());
    }
    None
}

/// `HashPINSlowly`: hashes `pin` with a new random salt and the scrypt cost of
/// the original recommended parameters.
pub fn hash_pin_slowly(crypto: &dyn PinCrypto, pin: &[u8]) -> Box<HashedPin> {
    let mut hashed = Box::new(HashedPin::default());
    crypto.rand_bytes(&mut hashed.metadata.salt);
    // This is the primary work factor in scrypt. It matches the original
    // recommended parameters. Since this work factor falls on the server when
    // MagicArch is used, the norm is kept.
    hashed.metadata.n = 16384;
    hashed.metadata.is_six_digits = pin.len() == 6 && pin.iter().all(u8::is_ascii_digit);
    crypto.scrypt(
        16384,
        8,
        1,
        0,
        pin,
        &hashed.metadata.salt,
        &mut hashed.hashed,
        make_crypto_pass_key(),
    );
    hashed
}

/// `MakeClaimedPINSlowly`: computes the PIN claim for `pin` and `wrapped_pin`,
/// to be submitted to the enclave.
///
/// # Panics
///
/// Panics if the claim key is not 32 bytes, which the AES-256 key needs.
pub fn make_claimed_pin_slowly(
    crypto: &dyn PinCrypto,
    pin: &[u8],
    wrapped_pin: &WrappedPin,
) -> Box<ClaimedPin> {
    let mut hashed = [0u8; 32];
    crypto.scrypt(
        wrapped_pin.hash_difficulty as u64,
        8,
        1,
        1u64 << 28,
        pin,
        &wrapped_pin.hash_salt,
        &mut hashed,
        make_crypto_pass_key(),
    );
    const AAD: &[u8] = b"PIN claim";
    let mut nonce = [0u8; 12];
    crypto.rand_bytes(&mut nonce);
    let Some(sealed) = crypto.aes_256_gcm_seal(&wrapped_pin.claim_key, &nonce, AAD, &hashed) else {
        panic!("the claim key must be a 32-byte AES-256 key");
    };
    let mut ciphertext = nonce.to_vec();
    ciphertext.extend_from_slice(&sealed);
    Box::new(ClaimedPin::new(ciphertext, wrapped_pin.wrapped_pin.clone()))
}

/// `EncryptWrappedPIN`: encrypts `cbor_bytes`, the inner CBOR map of a wrapped
/// PIN, with a key derived from `security_domain_secret`.
///
/// # Panics
///
/// Panics if the derived key is not 32 bytes, which cannot happen.
pub fn encrypt_wrapped_pin(
    crypto: &dyn PinCrypto,
    security_domain_secret: &[u8],
    cbor_bytes: &[u8],
) -> Vec<u8> {
    // This is "KeychainApplicationKey:chrome:GPM PIN data wrapping key".
    const KEY_PURPOSE_PIN_DATA_KEY: &[u8] = &[
        0x4b, 0x65, 0x79, 0x63, 0x68, 0x61, 0x69, 0x6e, 0x41, 0x70, 0x70, 0x6c, 0x69, 0x63, 0x61,
        0x74, 0x69, 0x6f, 0x6e, 0x4b, 0x65, 0x79, 0x3a, 0x63, 0x68, 0x72, 0x6f, 0x6d, 0x65, 0x3a,
        0x47, 0x50, 0x4d, 0x20, 0x50, 0x49, 0x4e, 0x20, 0x64, 0x61, 0x74, 0x61, 0x20, 0x77, 0x72,
        0x61, 0x70, 0x70, 0x69, 0x6e, 0x67, 0x20, 0x6b, 0x65, 0x79,
    ];
    let derived_key = crypto.hkdf_sha256_32(security_domain_secret, &[], KEY_PURPOSE_PIN_DATA_KEY);
    let mut nonce = [0u8; 12];
    crypto.rand_bytes(&mut nonce);
    let Some(sealed) = crypto.aes_256_gcm_seal(&derived_key, &nonce, &[], cbor_bytes) else {
        panic!("the derived key must be a 32-byte AES-256 key");
    };
    let mut wrapped = nonce.to_vec();
    wrapped.extend_from_slice(&sealed);
    wrapped
}

/// `MakeWrappedPINForTesting`: a serialized `WrappedPIN` for a simulated
/// security domain member.
///
/// # Panics
///
/// Panics if the CBOR writer fails, as the C++ `.value()` does.
pub fn make_wrapped_pin_for_testing(
    crypto: &dyn PinCrypto,
    security_domain_secret: &[u8],
    pin: &[u8],
) -> Vec<u8> {
    let hashed = hash_pin_slowly(crypto, pin);
    let mut wrapped_pin = hashed.to_wrapped_pin(crypto);
    const FAKE_COUNTER_ID: [u8; 8] = [0; 8];
    const FAKE_VAULT_HANDLE: [u8; 16] = [0; 16];
    const FAKE_COHORT_PUBLIC_KEY: [u8; 16] = [0; 16];
    const FAKE_SERIAL_NUMBER: i64 = 1;
    assert_eq!(wrapped_pin.claim_key.len(), 32);

    let mut map = MapValue::new();
    map.insert(Value::Integer(1), Value::ByteString(hashed.hashed.to_vec()));
    // 2 used to correspond to the generation.
    map.insert(
        Value::Integer(3),
        Value::ByteString(wrapped_pin.claim_key.clone()),
    );
    map.insert(
        Value::Integer(4),
        Value::ByteString(FAKE_COUNTER_ID.to_vec()),
    );
    map.insert(
        Value::Integer(5),
        Value::ByteString(FAKE_VAULT_HANDLE.to_vec()),
    );
    map.insert(
        Value::Integer(6),
        Value::ByteString(FAKE_COHORT_PUBLIC_KEY.to_vec()),
    );
    map.insert(Value::Integer(7), Value::Integer(FAKE_SERIAL_NUMBER));
    let cbor_bytes = encode_cbor(&Value::Map(map));
    let encrypted = encrypt_wrapped_pin(crypto, security_domain_secret, &cbor_bytes);
    wrapped_pin.wrapped_pin = encrypted;
    wrapped_pin.serialize_as_string()
}

/// `cbor::Writer::Write(value).value()`.
fn encode_cbor(value: &Value) -> Vec<u8> {
    let Some(bytes) = CborWriter::write(value.into(), 16) else {
        panic!("the CBOR writer failed");
    };
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crypto_s1::hash::{sha256, HashKind};
    use crypto_s1::kdf::ScryptParams;
    use crypto_s1::primitives::Primitives;
    use crypto_s1::reference::ReferencePrimitives;
    use std::cell::Cell;

    /// Test cryptography. Random bytes count up, scrypt and HKDF are the
    /// reference primitives, and the AEAD is a stand-in that depends on every
    /// input. It is not AES-GCM, and it is used only so that the tests can
    /// check lengths and the inputs that reach it.
    struct TestCrypto {
        next_random: Cell<u8>,
        seal_inputs: Cell<usize>,
    }

    impl TestCrypto {
        fn new() -> Self {
            Self {
                next_random: Cell::new(1),
                seal_inputs: Cell::new(0),
            }
        }

        /// A keystream that depends on the key, the nonce and the block index.
        fn keystream(key: &[u8], nonce: &[u8; 12], index: usize) -> [u8; 32] {
            let mut seed = key.to_vec();
            seed.extend_from_slice(nonce);
            seed.extend_from_slice(&(index as u64).to_be_bytes());
            sha256(&ReferencePrimitives, &seed)
        }
    }

    impl PinCrypto for TestCrypto {
        fn rand_bytes(&self, out: &mut [u8]) {
            for byte in out {
                let value = self.next_random.get();
                self.next_random.set(value.wrapping_add(1));
                *byte = value;
            }
        }

        fn scrypt(
            &self,
            cost: u64,
            block_size: u64,
            parallelization: u64,
            max_memory_bytes: u64,
            password: &[u8],
            salt: &[u8],
            out: &mut [u8],
            _passkey: SubtlePassKey,
        ) {
            let params = ScryptParams {
                cost,
                block_size,
                parallelization,
                max_memory_bytes,
            };
            assert!(ReferencePrimitives.scrypt(password, salt, &params, out));
        }

        fn hkdf_sha256_32(&self, secret: &[u8], salt: &[u8], info: &[u8]) -> [u8; 32] {
            let mut out = [0u8; 32];
            assert!(ReferencePrimitives.hkdf(HashKind::Sha256, secret, salt, info, &mut out));
            out
        }

        fn aes_256_gcm_seal(
            &self,
            key: &[u8],
            nonce: &[u8; 12],
            additional_data: &[u8],
            plaintext: &[u8],
        ) -> Option<Vec<u8>> {
            self.seal_inputs.set(self.seal_inputs.get() + 1);
            if key.len() != 32 {
                return None;
            }
            let mut ciphertext: Vec<u8> = plaintext
                .iter()
                .enumerate()
                .map(|(i, byte)| byte ^ Self::keystream(key, nonce, i / 32)[i % 32])
                .collect();
            let mut tag_input = ciphertext.clone();
            tag_input.extend_from_slice(additional_data);
            tag_input.extend_from_slice(key);
            tag_input.extend_from_slice(nonce);
            ciphertext.extend_from_slice(&sha256(&ReferencePrimitives, &tag_input)[..16]);
            Some(ciphertext)
        }
    }

    fn sample_wrapped_pin() -> WrappedPin {
        WrappedPin {
            wrapped_pin: vec![7; 40],
            claim_key: vec![3; 32],
            form: Form::SixDigits,
            hash: Hash::Scrypt,
            hash_difficulty: 16,
            hash_salt: vec![5; 16],
        }
    }

    #[test]
    fn serialize_writes_fields_in_order_and_skips_defaults() {
        let pin = WrappedPin {
            wrapped_pin: vec![1, 2],
            form: Form::SixDigits,
            hash: Hash::Scrypt,
            hash_difficulty: 16384,
            hash_salt: vec![0; 16],
            ..Default::default()
        };
        let mut expected = vec![
            0x0a, 0x02, 1, 2, 0x20, 0x01, 0x28, 0x01, 0x30, 0x80, 0x80, 0x01,
        ];
        expected.extend_from_slice(&[0x3a, 0x10]);
        expected.extend_from_slice(&[0; 16]);
        assert_eq!(pin.serialize_as_string(), expected);
        assert!(WrappedPin::default().serialize_as_string().is_empty());
    }

    #[test]
    fn from_proto_copies_the_metadata() {
        let pin = sample_wrapped_pin();
        let metadata = PinMetadata::from_proto(&pin);
        assert_eq!(metadata.n, 16);
        assert!(metadata.is_six_digits);
        assert_eq!(metadata.salt, [5; 16]);
        let arbitrary = WrappedPin {
            form: Form::Arbitrary,
            ..pin
        };
        assert!(!PinMetadata::from_proto(&arbitrary).is_six_digits);
    }

    #[test]
    #[should_panic]
    fn from_proto_checks_the_salt_length() {
        let pin = WrappedPin {
            hash_salt: vec![0; 15],
            ..sample_wrapped_pin()
        };
        let _ = PinMetadata::from_proto(&pin);
    }

    #[test]
    fn check_pin_invariants_accepts_a_well_formed_pin() {
        assert_eq!(check_pin_invariants(&sample_wrapped_pin()), None);
    }

    #[test]
    fn check_pin_invariants_rejects_each_bad_field() {
        let good = sample_wrapped_pin();
        let bad = [
            WrappedPin {
                wrapped_pin: vec![0; 28],
                ..good.clone()
            },
            WrappedPin {
                claim_key: vec![0; 31],
                ..good.clone()
            },
            WrappedPin {
                form: Form::Unspecified,
                ..good.clone()
            },
            WrappedPin {
                hash: Hash::Unspecified,
                ..good.clone()
            },
            WrappedPin {
                hash_difficulty: 0,
                ..good.clone()
            },
            WrappedPin {
                hash_salt: Vec::new(),
                ..good.clone()
            },
        ];
        for pin in &bad {
            assert!(check_pin_invariants(pin).is_some());
        }
        let wrapped_pin_ok = WrappedPin {
            wrapped_pin: vec![0; 29],
            ..good
        };
        assert_eq!(check_pin_invariants(&wrapped_pin_ok), None);
    }

    #[test]
    fn hash_pin_slowly_records_the_form_and_the_difficulty() {
        let crypto = TestCrypto::new();
        let hashed = hash_pin_slowly(&crypto, b"123456");
        assert!(hashed.metadata.is_six_digits);
        assert_eq!(hashed.metadata.n, 16384);
        assert_ne!(hashed.hashed, [0; 32]);
        let wrapped = hashed.to_wrapped_pin(&crypto);
        assert_eq!(wrapped.form, Form::SixDigits);
        assert_eq!(wrapped.hash, Hash::Scrypt);
        assert_eq!(wrapped.hash_difficulty, 16384);
        assert_eq!(wrapped.hash_salt, hashed.metadata.salt.to_vec());
        assert_eq!(wrapped.claim_key.len(), 32);
        assert!(wrapped.wrapped_pin.is_empty());
    }

    #[test]
    fn hash_pin_slowly_rejects_non_digit_pins_for_six_digits() {
        let crypto = TestCrypto::new();
        assert!(!hash_pin_slowly(&crypto, b"12a456").metadata.is_six_digits);
        assert!(!hash_pin_slowly(&crypto, b"12345").metadata.is_six_digits);
    }

    #[test]
    fn make_claimed_pin_has_nonce_and_tag_and_copies_the_wrapped_pin() {
        let crypto = TestCrypto::new();
        let wrapped = WrappedPin {
            hash_difficulty: 2,
            ..sample_wrapped_pin()
        };
        let claimed = make_claimed_pin_slowly(&crypto, b"123456", &wrapped);
        // The nonce, the 32-byte hash and the 16-byte tag.
        assert_eq!(claimed.pin_claim.len(), 12 + 32 + 16);
        assert_eq!(claimed.wrapped_pin, wrapped.wrapped_pin);
        assert_eq!(crypto.seal_inputs.get(), 1);
    }

    #[test]
    #[should_panic(expected = "32-byte AES-256 key")]
    fn make_claimed_pin_needs_a_256_bit_claim_key() {
        let crypto = TestCrypto::new();
        let wrapped = WrappedPin {
            hash_difficulty: 2,
            claim_key: vec![0; 16],
            ..sample_wrapped_pin()
        };
        let _ = make_claimed_pin_slowly(&crypto, b"123456", &wrapped);
    }

    #[test]
    fn encrypt_wrapped_pin_prepends_the_nonce_and_appends_the_tag() {
        let crypto = TestCrypto::new();
        let cbor = [0xa1, 0x01, 0x02];
        let wrapped = encrypt_wrapped_pin(&crypto, b"secret", &cbor);
        assert_eq!(wrapped.len(), 12 + cbor.len() + 16);
        // The key is derived from the secret, so another secret gives another
        // result, even with the same CBOR bytes.
        let other = encrypt_wrapped_pin(&crypto, b"other", &cbor);
        assert_ne!(wrapped, other);
    }

    #[test]
    fn make_wrapped_pin_for_testing_serializes_the_fields() {
        let crypto = TestCrypto::new();
        let bytes = make_wrapped_pin_for_testing(&crypto, b"domain secret", b"654321");
        // Field 1, the wrapped PIN, comes first.
        assert_eq!(bytes.first(), Some(&0x0a));
        let contains = |needle: &[u8]| bytes.windows(needle.len()).any(|window| window == needle);
        // Field 4: six digits. Field 5: scrypt. Field 6: N = 16384.
        assert!(contains(&[0x20, 0x01]));
        assert!(contains(&[0x28, 0x01]));
        assert!(contains(&[0x30, 0x80, 0x80, 0x01]));
        // Field 7: the 16-byte salt.
        assert!(contains(&[0x3a, 0x10]));
    }
}
