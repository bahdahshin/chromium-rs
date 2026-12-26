// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/model/crypto/nigori.h` and `.cc`.
//!
//! The keys are derived with the primitives that the caller passes in, and the
//! random bytes come from the caller's [`SecureRandom`]. The C++ reads the
//! `kSyncNigoriAuthenticateIV` feature when each value is encrypted, so the
//! port takes the [`FeatureList`] at that call.
//!
//! The C++ `NigoriPassKey` is a token that only the named friends can make. The
//! port keeps the token in the signatures, and [`NigoriPassKey::for_testing`]
//! makes one for tests.

use std::cell::Cell;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::strings::{base64_decode, base64_encode};
use chromium_base::time::Clock;
use components_sync_s1::base::features::SYNC_NIGORI_AUTHENTICATE_IV;
use components_sync_s1::base::passphrase_enums::KeyDerivationMethod;
use crypto_s1::aes_cbc;
use crypto_s1::hash::SHA256_SIZE;
use crypto_s1::hmac;
use crypto_s1::kdf::{self, Pbkdf2HmacSha1Params, ScryptParams};
use crypto_s1::primitives::Primitives;
use crypto_s1::random::{rand_bytes_as_array, rand_bytes_as_vector};
use crypto_s1::subtle_passkey::SubtlePassKey;
use third_party_api::crypto::SecureRandom;

use super::key_derivation_params::KeyDerivationParams;

/// `Nigori::kIvSize`.
pub const IV_SIZE: usize = 16;

/// The size of the MAC, which is a SHA-256 digest.
const HASH_SIZE: usize = SHA256_SIZE;

/// `Nigori::Keys::kKeySizeBytes`.
const KEY_SIZE_BYTES: usize = 16;

/// The default scrypt cost, 2^13.
const DEFAULT_SCRYPT_COST_PARAMETER: u64 = 8192;

/// The salt of PBKDF2, the bytes that `InitByDerivationUsingPbkdf2` uses.
const PBKDF2_SALT: [u8; 16] = [
    0xc7, 0xca, 0xfb, 0x23, 0xec, 0x2a, 0x9d, 0x4c, 0x03, 0x5a, 0x90, 0xae, 0xed, 0x8b, 0xa4, 0x98,
];

/// The name that `GetKeyName` encrypts.
const NIGORI_KEY_NAME: &str = "nigori-key";

thread_local! {
    /// `GetScryptCostParameter`. It is per thread, so that a test that sets it
    /// does not change the other tests.
    static SCRYPT_COST_PARAMETER: Cell<u64> =
        const { Cell::new(DEFAULT_SCRYPT_COST_PARAMETER) };
}

/// `NigoriPassKey`: the token that the constructors of [`Nigori`] take.
#[derive(Debug)]
pub struct NigoriPassKey(());

impl NigoriPassKey {
    fn new() -> Self {
        Self(())
    }

    /// `NigoriPassKey::ForTesting`.
    pub fn for_testing() -> Self {
        Self::new()
    }
}

/// `Nigori::Type`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum NigoriType {
    Password = 1,
}

/// `NigoriStream`: the length-prefixed encoding that the key name is computed
/// from. Each item is a 32-bit big-endian length, then the item itself.
#[derive(Default)]
struct NigoriStream {
    buffer: Vec<u8>,
}

impl NigoriStream {
    /// `operator<<(const std::string&)`. The length is truncated to 32 bits,
    /// as the C++ implicit conversion is.
    fn append_value(&mut self, value: &[u8]) -> &mut Self {
        self.buffer
            .extend_from_slice(&(value.len() as u32).to_be_bytes());
        self.buffer.extend_from_slice(value);
        self
    }

    /// `operator<<(const Nigori::Type)`: the length 4, then the type as 32 bits.
    fn append_type(&mut self, nigori_type: NigoriType) -> &mut Self {
        self.buffer
            .extend_from_slice(&(std::mem::size_of::<u32>() as u32).to_be_bytes());
        self.buffer
            .extend_from_slice(&(nigori_type as u32).to_be_bytes());
        self
    }

    /// `str()`.
    fn into_bytes(self) -> Vec<u8> {
        self.buffer
    }
}

/// `Nigori::Keys`: the encryption key and the MAC key.
struct Keys {
    encryption_key: [u8; KEY_SIZE_BYTES],
    mac_key: [u8; KEY_SIZE_BYTES],
}

impl Keys {
    /// `Keys::InitByDerivationUsingPbkdf2`.
    fn init_by_derivation_using_pbkdf2(primitives: &dyn Primitives, password: &[u8]) -> Self {
        let mut keys = Self {
            encryption_key: [0; KEY_SIZE_BYTES],
            mac_key: [0; KEY_SIZE_BYTES],
        };
        // The varying iteration counts are how Nigori separates the two keys:
        // the salt stays the same and the count changes.
        // Kenc = PBKDF2(P, Suser, Nenc, 16)
        kdf::pbkdf2_hmac_sha1(
            primitives,
            &Pbkdf2HmacSha1Params { iterations: 1003 },
            password,
            &PBKDF2_SALT,
            &mut keys.encryption_key,
            make_crypto_pass_key(),
        );
        // Kmac = PBKDF2(P, Suser, Nmac, 16)
        kdf::pbkdf2_hmac_sha1(
            primitives,
            &Pbkdf2HmacSha1Params { iterations: 1004 },
            password,
            &PBKDF2_SALT,
            &mut keys.mac_key,
            make_crypto_pass_key(),
        );
        keys
    }

    /// `Keys::InitByDerivationUsingScrypt`: one scrypt output of twice the key
    /// size, split into the two keys.
    fn init_by_derivation_using_scrypt(
        primitives: &dyn Primitives,
        salt: &[u8],
        password: &[u8],
    ) -> Self {
        let params = ScryptParams {
            cost: SCRYPT_COST_PARAMETER.with(Cell::get),
            block_size: 8,
            parallelization: 11,
            max_memory_bytes: 32 * 1024 * 1024,
        };
        let mut derived = [0u8; KEY_SIZE_BYTES * 2];
        kdf::scrypt(
            primitives,
            &params,
            password,
            salt,
            &mut derived,
            make_crypto_pass_key(),
        );
        let mut keys = Self {
            encryption_key: [0; KEY_SIZE_BYTES],
            mac_key: [0; KEY_SIZE_BYTES],
        };
        keys.encryption_key
            .copy_from_slice(&derived[..KEY_SIZE_BYTES]);
        keys.mac_key.copy_from_slice(&derived[KEY_SIZE_BYTES..]);
        keys
    }

    /// `Keys::InitByImport`. Both keys must have the key size, and the result is
    /// `None` otherwise.
    fn init_by_import(encryption_key: &[u8], mac_key: &[u8]) -> Option<Self> {
        Some(Self {
            encryption_key: encryption_key.try_into().ok()?,
            mac_key: mac_key.try_into().ok()?,
        })
    }
}

/// `Nigori::MakeCryptoPassKey`.
fn make_crypto_pass_key() -> SubtlePassKey {
    SubtlePassKey::new()
}

/// The name of the histogram suffix of a key derivation method.
fn histogram_suffix_for_key_derivation_method(method: KeyDerivationMethod) -> &'static str {
    match method {
        KeyDerivationMethod::Pbkdf2HmacSha1_1003 => "Pbkdf2",
        KeyDerivationMethod::Scrypt8192_8_11 => "Scrypt8192",
    }
}

/// `Nigori`: the keys that encrypt and decrypt sync data.
pub struct Nigori {
    keys: Keys,
}

impl Nigori {
    /// `Nigori::CreateByDerivation`. Derives the keys from `password` with the
    /// method of `params`. The derivation time is recorded in `histograms`, as
    /// read from `clock`, which is read twice.
    pub fn create_by_derivation(
        pass_key: NigoriPassKey,
        primitives: &dyn Primitives,
        histograms: &Histograms,
        clock: &dyn Clock,
        params: &KeyDerivationParams,
        password: &[u8],
    ) -> Nigori {
        Self::create_by_derivation_impl(pass_key, primitives, histograms, clock, params, password)
    }

    /// `Nigori::CreateByImport`. Takes the keys as they were exported. Returns
    /// `None` if a key does not have the key size.
    pub fn create_by_import(
        _pass_key: NigoriPassKey,
        encryption_key: &[u8],
        mac_key: &[u8],
    ) -> Option<Nigori> {
        Keys::init_by_import(encryption_key, mac_key).map(|keys| Nigori { keys })
    }

    /// `Nigori::GetKeyName`: a name that identifies the keys. It is the
    /// encryption of "nigori-key" with a zero IV, and its MAC, in Base64.
    pub fn get_key_name(&self, primitives: &dyn Primitives) -> String {
        let mut plaintext = NigoriStream::default();
        plaintext
            .append_type(NigoriType::Password)
            .append_value(NIGORI_KEY_NAME.as_bytes());

        let iv = [0u8; aes_cbc::BLOCK_SIZE];
        let ciphertext = aes_cbc::encrypt(
            primitives,
            &self.keys.encryption_key,
            &iv,
            &plaintext.into_bytes(),
        );
        let mac = hmac::sign_sha256(primitives, &self.keys.mac_key, &ciphertext);

        let mut output = ciphertext;
        output.extend_from_slice(&mac);
        base64_encode(&output)
    }

    /// `Nigori::Encrypt`: the encryption of `value`, in Base64.
    pub fn encrypt(
        &self,
        features: &FeatureList,
        primitives: &dyn Primitives,
        rng: &dyn SecureRandom,
        value: &[u8],
    ) -> String {
        base64_encode(&self.encrypt_to_bytes(features, primitives, rng, value))
    }

    /// `Nigori::Decrypt`. `encrypted` is Base64. On success `decrypted` is set,
    /// and on failure it is left as it was.
    pub fn decrypt(
        &self,
        primitives: &dyn Primitives,
        encrypted: &str,
        decrypted: &mut Vec<u8>,
    ) -> bool {
        let Some(input_buf) = base64_decode(encrypted) else {
            return false;
        };
        match self.decrypt_from_bytes(primitives, &input_buf) {
            Some(plaintext) => {
                *decrypted = plaintext;
                true
            }
            None => false,
        }
    }

    /// `Nigori::EncryptToBytes`. The output is the IV, the ciphertext and the
    /// MAC. With the feature `kSyncNigoriAuthenticateIV` the MAC covers the IV
    /// and the ciphertext, and without it the MAC covers the ciphertext only.
    pub fn encrypt_to_bytes(
        &self,
        features: &FeatureList,
        primitives: &dyn Primitives,
        rng: &dyn SecureRandom,
        plaintext: &[u8],
    ) -> Vec<u8> {
        let iv: [u8; IV_SIZE] = rand_bytes_as_array(rng);

        let ciphertext = aes_cbc::encrypt(primitives, &self.keys.encryption_key, &iv, plaintext);

        let mut output = Vec::with_capacity(iv.len() + ciphertext.len() + HASH_SIZE);
        output.extend_from_slice(&iv);
        output.extend_from_slice(&ciphertext);

        let mac = if features.is_enabled(&SYNC_NIGORI_AUTHENTICATE_IV) {
            hmac::sign_sha256(primitives, &self.keys.mac_key, &output)
        } else {
            hmac::sign_sha256(primitives, &self.keys.mac_key, &ciphertext)
        };
        output.extend_from_slice(&mac);
        output
    }

    /// `Nigori::DecryptFromBytes`. The input is the IV, the ciphertext and the
    /// MAC. The MAC may cover the IV and the ciphertext, or the ciphertext only,
    /// so both are accepted.
    pub fn decrypt_from_bytes(
        &self,
        primitives: &dyn Primitives,
        encrypted: &[u8],
    ) -> Option<Vec<u8>> {
        if encrypted.len() < IV_SIZE * 2 + HASH_SIZE {
            return None;
        }
        let mac_start = encrypted.len() - HASH_SIZE;
        let iv: [u8; IV_SIZE] = encrypted.get(..IV_SIZE)?.try_into().ok()?;
        let ciphertext = encrypted.get(IV_SIZE..mac_start)?;
        let mac: [u8; HASH_SIZE] = encrypted.get(mac_start..)?.try_into().ok()?;
        let without_mac = encrypted.get(..mac_start)?;

        if !hmac::verify_sha256(primitives, &self.keys.mac_key, without_mac, &mac)
            && !hmac::verify_sha256(primitives, &self.keys.mac_key, ciphertext, &mac)
        {
            return None;
        }

        aes_cbc::decrypt(primitives, &self.keys.encryption_key, &iv, ciphertext)
    }

    /// `Nigori::ExportKeys`: the encryption key and the MAC key.
    pub fn export_keys(&self) -> (Vec<u8>, Vec<u8>) {
        (
            self.keys.encryption_key.to_vec(),
            self.keys.mac_key.to_vec(),
        )
    }

    /// `Nigori::CreateByDerivationForTesting`: as
    /// [`Nigori::create_by_derivation`], with a test pass key.
    pub fn create_by_derivation_for_testing(
        primitives: &dyn Primitives,
        histograms: &Histograms,
        clock: &dyn Clock,
        params: &KeyDerivationParams,
        password: &[u8],
    ) -> Nigori {
        Self::create_by_derivation_impl(
            NigoriPassKey::for_testing(),
            primitives,
            histograms,
            clock,
            params,
            password,
        )
    }

    /// `Nigori::GenerateScryptSalt`: 32 random bytes.
    pub fn generate_scrypt_salt(rng: &dyn SecureRandom) -> Vec<u8> {
        rand_bytes_as_vector(rng, 32)
    }

    /// `Nigori::SetUseScryptCostParameterForTesting`: a low cost makes the scrypt
    /// tests fast. The setting is per thread.
    pub fn set_use_scrypt_cost_parameter_for_testing(use_low_scrypt_cost: bool) {
        let cost = if use_low_scrypt_cost {
            32
        } else {
            DEFAULT_SCRYPT_COST_PARAMETER
        };
        SCRYPT_COST_PARAMETER.with(|value| value.set(cost));
    }

    /// `Nigori::CreateByDerivationImpl`.
    fn create_by_derivation_impl(
        _pass_key: NigoriPassKey,
        primitives: &dyn Primitives,
        histograms: &Histograms,
        clock: &dyn Clock,
        params: &KeyDerivationParams,
        password: &[u8],
    ) -> Nigori {
        let begin_time = clock.now_ticks();
        let keys = match params.method() {
            KeyDerivationMethod::Pbkdf2HmacSha1_1003 => {
                Keys::init_by_derivation_using_pbkdf2(primitives, password)
            }
            KeyDerivationMethod::Scrypt8192_8_11 => {
                Keys::init_by_derivation_using_scrypt(primitives, params.scrypt_salt(), password)
            }
        };
        let duration = clock.now_ticks() - begin_time;
        histograms.record(
            &format!(
                "Sync.Crypto.NigoriKeyDerivationDuration.{}",
                histogram_suffix_for_key_derivation_method(params.method())
            ),
            duration.in_millis(),
        );
        Nigori { keys }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use chromium_base::time::{Time, TimeDelta, TimeTicks};
    use crypto_s1::hash::HashKind;
    use crypto_s1::primitives::{HashState, HmacState};

    use super::*;

    /// A tick clock that advances by 250 ms on each call to `now_ticks`, as the
    /// C++ `FakeTickClock` does.
    #[derive(Default)]
    struct FakeTickClock {
        call_count: Cell<i64>,
    }

    impl FakeTickClock {
        const TICKS_ADVANCE_AFTER_EACH_CALL_MS: i64 = 250;

        fn call_count(&self) -> i64 {
            self.call_count.get()
        }
    }

    impl Clock for FakeTickClock {
        fn now(&self) -> Time {
            Time::default()
        }

        fn now_ticks(&self) -> TimeTicks {
            let current_call_count = self.call_count.get();
            self.call_count.set(current_call_count + 1);
            TimeTicks::from_origin(TimeDelta::from_millis(
                current_call_count * Self::TICKS_ADVANCE_AFTER_EACH_CALL_MS,
            ))
        }
    }

    /// A counting random source. It is not random, but the tests only need
    /// bytes that are not all equal.
    #[derive(Default)]
    struct CountingRandom {
        next: Cell<u8>,
    }

    impl SecureRandom for CountingRandom {
        fn fill(&self, out: &mut [u8]) {
            for byte in out {
                *byte = self.next.get();
                self.next.set(self.next.get().wrapping_add(1));
            }
        }
    }

    /// Primitives for the tests whose output is not checked. The key derivation
    /// returns zeros. The other primitives are not used by the tests that use
    /// this type, and they panic if they are.
    struct ZeroKeyDerivation;

    struct UnusedHash;

    impl HashState for UnusedHash {
        fn update(&mut self, _data: &[u8]) {
            panic!("the hash is not used by this test");
        }
        fn finish(&mut self) -> Vec<u8> {
            panic!("the hash is not used by this test");
        }
        fn digest_size(&self) -> usize {
            panic!("the hash is not used by this test");
        }
        fn clone_state(&self) -> Box<dyn HashState> {
            panic!("the hash is not used by this test");
        }
    }

    struct UnusedHmac;

    impl HmacState for UnusedHmac {
        fn update(&mut self, _data: &[u8]) {
            panic!("the HMAC is not used by this test");
        }
        fn finish(&mut self) -> Vec<u8> {
            panic!("the HMAC is not used by this test");
        }
    }

    impl Primitives for ZeroKeyDerivation {
        fn hash_start(&self, _kind: HashKind) -> Box<dyn HashState> {
            Box::new(UnusedHash)
        }
        fn hmac_start(&self, _kind: HashKind, _key: &[u8]) -> Box<dyn HmacState> {
            Box::new(UnusedHmac)
        }
        fn hkdf(
            &self,
            _kind: HashKind,
            _secret: &[u8],
            _salt: &[u8],
            _info: &[u8],
            _out: &mut [u8],
        ) -> bool {
            panic!("HKDF is not used by this test");
        }
        fn pbkdf2_hmac_sha1(
            &self,
            _password: &[u8],
            _salt: &[u8],
            _iterations: u32,
            out: &mut [u8],
        ) -> bool {
            out.fill(0);
            true
        }
        fn scrypt(
            &self,
            _password: &[u8],
            _salt: &[u8],
            _params: &kdf::ScryptParams,
            out: &mut [u8],
        ) -> bool {
            out.fill(0);
            true
        }
        fn aes_cbc_encrypt(&self, _key: &[u8], _iv: &[u8; 16], _plaintext: &[u8]) -> Vec<u8> {
            panic!("AES is not used by this test");
        }
        fn aes_cbc_decrypt(
            &self,
            _key: &[u8],
            _iv: &[u8; 16],
            _ciphertext: &[u8],
        ) -> Option<Vec<u8>> {
            panic!("AES is not used by this test");
        }
        fn aes_ctr(
            &self,
            _key: &[u8],
            _counter: &[u8; 16],
            _input: &[u8],
            _output: &mut [u8],
        ) -> bool {
            panic!("AES-CTR is not used by this test");
        }
        fn clear_errors(&self) {}
    }

    #[test]
    fn should_fail_to_import_empty() {
        assert!(Nigori::create_by_import(NigoriPassKey::for_testing(), b"", b"").is_none());
    }

    #[test]
    fn should_fail_to_import_invalid() {
        assert!(Nigori::create_by_import(NigoriPassKey::for_testing(), b"foo", b"bar").is_none());
    }

    #[test]
    fn generate_scrypt_salt_should_return_salt_of_correct_size() {
        assert_eq!(
            32,
            Nigori::generate_scrypt_salt(&CountingRandom::default()).len()
        );
    }

    /// This test uses the counting random source, so it checks only that
    /// `generate_scrypt_salt` passes the source's bytes through. It does not check
    /// that the production `SecureRandom` is random.
    #[test]
    fn generate_scrypt_salt_should_return_nontrivial_salt() {
        let salt = Nigori::generate_scrypt_salt(&CountingRandom::default());
        // At least two different bytes, so the salt is not all zeros.
        assert!(salt.iter().any(|&byte| byte != salt[0]));
    }

    #[test]
    fn create_by_derivation_should_report_pbkdf2_duration_in_histogram() {
        let fake_tick_clock = FakeTickClock::default();
        let histograms = Histograms::default();
        let _nigori = Nigori::create_by_derivation_for_testing(
            &ZeroKeyDerivation,
            &histograms,
            &fake_tick_clock,
            &KeyDerivationParams::create_for_pbkdf2(),
            b"Passphrase!",
        );
        assert_eq!(2, fake_tick_clock.call_count());
        assert_eq!(
            vec![FakeTickClock::TICKS_ADVANCE_AFTER_EACH_CALL_MS],
            histograms.samples("Sync.Crypto.NigoriKeyDerivationDuration.Pbkdf2")
        );
    }

    #[test]
    fn create_by_derivation_should_report_scrypt_duration_in_histogram() {
        Nigori::set_use_scrypt_cost_parameter_for_testing(true);
        let fake_tick_clock = FakeTickClock::default();
        let histograms = Histograms::default();
        let _nigori = Nigori::create_by_derivation_for_testing(
            &ZeroKeyDerivation,
            &histograms,
            &fake_tick_clock,
            &KeyDerivationParams::create_for_scrypt(b"somesalt"),
            b"Passphrase!",
        );
        assert_eq!(2, fake_tick_clock.call_count());
        assert_eq!(
            vec![FakeTickClock::TICKS_ADVANCE_AFTER_EACH_CALL_MS],
            histograms.samples("Sync.Crypto.NigoriKeyDerivationDuration.Scrypt8192")
        );
        Nigori::set_use_scrypt_cost_parameter_for_testing(false);
    }
}
