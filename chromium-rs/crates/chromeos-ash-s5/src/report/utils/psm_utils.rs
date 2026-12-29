// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/report/utils/psm_utils.h` and `.cc`.
//!
//! The HMAC-SHA-256 is BoringSSL's in Chromium. The caller supplies it as
//! [`Primitives`], and the logic around it is here.

use chromium_base::strings::hex_encode;
use chromium_proto::third_party::private_membership::src::private_membership_rlwe::RlwePlaintextId;
use crypto_s1::hmac::sign_sha256;
use crypto_s1::primitives::Primitives;

/// Returns the upper case hex of the HMAC-SHA-256 of `message` with `key`.
fn get_digest_string(primitives: &dyn Primitives, key: &[u8], message: &[u8]) -> String {
    hex_encode(&sign_sha256(primitives, key, message))
}

/// Generates the PSM id for a use case and a window id, with the high entropy
/// seed. Returns `None` if any of the three is empty.
///
/// The seed is binary, so it is taken as bytes.
pub fn generate_psm_identifier(
    primitives: &dyn Primitives,
    high_entropy_seed: &[u8],
    psm_use_case_str: &[u8],
    window_id: &[u8],
) -> Option<RlwePlaintextId> {
    if high_entropy_seed.is_empty() || psm_use_case_str.is_empty() || window_id.is_empty() {
        // The C++ logs an error here. Logging is not ported.
        return None;
    }

    // base::JoinString with "|".
    let mut unhashed_psm_id = Vec::with_capacity(psm_use_case_str.len() + 1 + window_id.len());
    unhashed_psm_id.extend_from_slice(psm_use_case_str);
    unhashed_psm_id.push(b'|');
    unhashed_psm_id.extend_from_slice(window_id);

    Some(RlwePlaintextId {
        sensitive_id: get_digest_string(primitives, high_entropy_seed, &unhashed_psm_id),
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use chromium_proto::third_party::private_membership::src::private_membership_rlwe::RlweUseCase;
    use crypto_s1::hash::HashKind;
    use crypto_s1::kdf::ScryptParams;
    use crypto_s1::primitives::{HashState, HmacState};

    use super::*;

    /// `utils::kFakeHighEntropySeed` in test_utils.h.
    const FAKE_HIGH_ENTROPY_SEED: &[u8] =
        b"XXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXX";

    /// The HMAC calls made, as (key, message) pairs.
    type Calls = Rc<RefCell<Vec<(Vec<u8>, Vec<u8>)>>>;

    /// A fake for the primitives. The digest is not a real HMAC: it is the bytes
    /// 0xA0 to 0xBF, so that a test can check the hex encoding of the crate. The
    /// other primitives must not be called by these functions.
    struct FakePrimitives {
        calls: Calls,
    }

    struct FakeHmac {
        key: Vec<u8>,
        data: Vec<u8>,
        calls: Calls,
    }

    impl HmacState for FakeHmac {
        fn update(&mut self, data: &[u8]) {
            self.data.extend_from_slice(data);
        }

        fn finish(&mut self) -> Vec<u8> {
            self.calls
                .borrow_mut()
                .push((self.key.clone(), self.data.clone()));
            (0u8..32).map(|i| 0xA0 + i).collect()
        }
    }

    impl Primitives for FakePrimitives {
        fn hash_start(&self, _kind: HashKind) -> Box<dyn HashState> {
            panic!("the PSM identifier does not hash")
        }

        fn hmac_start(&self, _kind: HashKind, key: &[u8]) -> Box<dyn HmacState> {
            Box::new(FakeHmac {
                key: key.to_vec(),
                data: Vec::new(),
                calls: Rc::clone(&self.calls),
            })
        }

        fn hkdf(
            &self,
            _kind: HashKind,
            _secret: &[u8],
            _salt: &[u8],
            _info: &[u8],
            _out: &mut [u8],
        ) -> bool {
            panic!("the PSM identifier does not derive keys")
        }

        fn pbkdf2_hmac_sha1(
            &self,
            _password: &[u8],
            _salt: &[u8],
            _iterations: u32,
            _out: &mut [u8],
        ) -> bool {
            panic!("the PSM identifier does not derive keys")
        }

        fn scrypt(
            &self,
            _password: &[u8],
            _salt: &[u8],
            _params: &ScryptParams,
            _out: &mut [u8],
        ) -> bool {
            panic!("the PSM identifier does not derive keys")
        }

        fn aes_cbc_encrypt(&self, _key: &[u8], _iv: &[u8; 16], _plaintext: &[u8]) -> Vec<u8> {
            panic!("the PSM identifier does not encrypt")
        }

        fn aes_cbc_decrypt(
            &self,
            _key: &[u8],
            _iv: &[u8; 16],
            _ciphertext: &[u8],
        ) -> Option<Vec<u8>> {
            panic!("the PSM identifier does not decrypt")
        }

        fn aes_ctr(
            &self,
            _key: &[u8],
            _counter: &[u8; 16],
            _input: &[u8],
            _output: &mut [u8],
        ) -> bool {
            panic!("the PSM identifier does not encrypt")
        }

        fn clear_errors(&self) {}
    }

    fn fake() -> FakePrimitives {
        FakePrimitives {
            calls: Rc::new(RefCell::new(Vec::new())),
        }
    }

    // The C++ test GeneratePsmIdentifier checks an expected value computed by
    // BoringSSL's HMAC, which is a trait here, so it is not ported. This test checks
    // what the crate passes to the HMAC: the seed as the key, and the use case and
    // window id joined with "|" as the message. It also checks the hex encoding of
    // the digest.
    #[test]
    fn generate_psm_identifier_passes_seed_and_joined_message() {
        let primitives = fake();
        let use_case = RlweUseCase::CROS_FRESNEL_DAILY;
        let use_case_name = use_case.name();

        let id = generate_psm_identifier(
            &primitives,
            FAKE_HIGH_ENTROPY_SEED,
            use_case_name.as_bytes(),
            b"20230101",
        );

        let id = id.expect("all three inputs are set");
        // The hex is upper case, as base::HexEncode gives.
        assert_eq!(
            "A0A1A2A3A4A5A6A7A8A9AAABACADAEAFB0B1B2B3B4B5B6B7B8B9BABBBCBDBEBF",
            id.sensitive_id
        );
        assert_eq!(
            vec![(
                FAKE_HIGH_ENTROPY_SEED.to_vec(),
                b"CROS_FRESNEL_DAILY|20230101".to_vec()
            )],
            *primitives.calls.borrow()
        );
    }

    // The C++ test GeneratePsmIdentifierMissingParameters, with the same inputs.
    #[test]
    fn generate_psm_identifier_missing_parameters() {
        let primitives = fake();
        let use_case = RlweUseCase::CROS_FRESNEL_DAILY;
        let psm_use_case_str = use_case.name();
        let window_id = b"20230101";

        let missing_parameters = generate_psm_identifier(&primitives, b"", b"", b"");
        let no_window_id = generate_psm_identifier(
            &primitives,
            FAKE_HIGH_ENTROPY_SEED,
            psm_use_case_str.as_bytes(),
            b"",
        );
        let no_use_case =
            generate_psm_identifier(&primitives, FAKE_HIGH_ENTROPY_SEED, b"", window_id);
        let no_seed =
            generate_psm_identifier(&primitives, b"", psm_use_case_str.as_bytes(), window_id);

        assert!(missing_parameters.is_none());
        assert!(no_window_id.is_none());
        assert!(no_use_case.is_none());
        assert!(no_seed.is_none());
        assert!(primitives.calls.borrow().is_empty());
    }
}
