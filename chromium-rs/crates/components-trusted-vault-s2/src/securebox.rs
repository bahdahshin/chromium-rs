// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/trusted_vault/securebox.h` and `.cc`.
//!
//! SecureBox v2 encryption, with NIST P-256 keys.
//!
//! The C++ code calls BoringSSL through `crypto/keypair.h`, `crypto/kex.h`,
//! `crypto/aead.h`, `crypto/kdf.h`, `crypto/random.h` and `crypto/hmac.h`.
//! None of them is in a crate that this port can use, so the primitives are
//! the trait [`SecureBoxCrypto`], which the caller supplies. All SecureBox
//! logic (the wire format, the key derivation inputs, the checks and the error
//! results) is in this file.
//!
//! The C++ `std::unique_ptr` results are returned as owned values. The C++
//! `base::PassKey<SecureBoxKeyPair>` arguments are replaced by crate-private
//! constructors, which only this module's key pair uses.

/// Length of a NIST P-256 private scalar in bytes (`kP256FieldBytes`).
const P256_FIELD_BYTES: usize = 32;
/// Length of an AES-128 key (`kAES128KeyLength`).
const AES128_KEY_LENGTH: usize = 16;
/// Length of an AES-GCM nonce (`kNonceLength`).
const NONCE_LENGTH: usize = 12;
/// Length of an uncompressed X9.62 P-256 point (`kECPointLength`).
const EC_POINT_LENGTH: usize = 65;
/// Length of the version prefix (`kVersionLength`).
const VERSION_LENGTH: usize = 2;
/// The version prefix (`kSecureBoxVersion`).
const SECURE_BOX_VERSION: [u8; 2] = [0x02, 0];
/// The HKDF salt (`kHkdfSalt`).
const HKDF_SALT: [u8; 11] = [
    b'S', b'E', b'C', b'U', b'R', b'E', b'B', b'O', b'X', 0x02, 0,
];
/// The HKDF info when the sender's public key is part of the secret
/// (`kHkdfInfoWithPublicKey`).
const HKDF_INFO_WITH_PUBLIC_KEY: &[u8] = b"P256 HKDF-SHA-256 AES-128-GCM";
/// The HKDF info for the symmetric mode (`kHkdfInfoWithoutPublicKey`).
const HKDF_INFO_WITHOUT_PUBLIC_KEY: &[u8] = b"SHARED HKDF-SHA-256 AES-128-GCM";
/// The AEAD used by SecureBox (`kAeadAlgorithm`).
pub const SECURE_BOX_AEAD_ALGORITHM: AeadAlgorithm = AeadAlgorithm::Aes128Gcm;

/// `crypto::aead::Algorithm`, for the AES-GCM algorithms that the trusted
/// vault code uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AeadAlgorithm {
    Aes128Gcm,
    Aes256Gcm,
}

impl AeadAlgorithm {
    /// `crypto::aead::KeySizeFor`.
    pub const fn key_size(self) -> usize {
        match self {
            AeadAlgorithm::Aes128Gcm => 16,
            AeadAlgorithm::Aes256Gcm => 32,
        }
    }
}

/// The primitives that SecureBox needs. Each function is an associated
/// function, because the C++ calls a process-wide library with no state.
///
/// The implementation must follow the C++ contracts: a key from
/// [`private_key_from_ec_p256_scalar`](Self::private_key_from_ec_p256_scalar)
/// or [`public_key_from_ec_p256_point`](Self::public_key_from_ec_p256_point)
/// is a valid P-256 key, and `aes_gcm_open` returns `None` if the data was
/// changed.
pub trait SecureBoxCrypto {
    /// An EC P-256 private key (`crypto::keypair::PrivateKey`).
    type PrivateKey: Clone;
    /// An EC P-256 public key (`crypto::keypair::PublicKey`).
    type PublicKey: Clone;

    /// `crypto::keypair::PrivateKey::GenerateEcP256()`. Never fails.
    fn generate_ec_p256() -> Self::PrivateKey;
    /// `crypto::keypair::PrivateKey::FromEcP256PrivateScalar`: the scalar in
    /// padded big-endian format. `None` if it is not a valid P-256 scalar.
    fn private_key_from_ec_p256_scalar(scalar: &[u8]) -> Option<Self::PrivateKey>;
    /// `PrivateKey::IsEcP256()`.
    fn private_key_is_ec_p256(key: &Self::PrivateKey) -> bool;
    /// `PrivateKey::ToEcP256PrivateScalar()`: the 32-byte padded scalar.
    fn private_key_to_ec_p256_scalar(key: &Self::PrivateKey) -> [u8; P256_FIELD_BYTES];
    /// `crypto::keypair::PublicKey::FromPrivateKey`.
    fn public_key_from_private_key(key: &Self::PrivateKey) -> Self::PublicKey;
    /// `crypto::keypair::PublicKey::FromEcP256Point`: an X9.62 uncompressed
    /// point. `None` if the point is not valid.
    fn public_key_from_ec_p256_point(point: &[u8]) -> Option<Self::PublicKey>;
    /// `PublicKey::IsEcP256()`.
    fn public_key_is_ec_p256(key: &Self::PublicKey) -> bool;
    /// `PublicKey::ToUncompressedX962Point()`.
    fn public_key_to_uncompressed_x962_point(key: &Self::PublicKey) -> Vec<u8>;
    /// `crypto::kex::EcdhP256`: the 32-byte shared secret.
    fn ecdh_p256(
        public_key: &Self::PublicKey,
        private_key: &Self::PrivateKey,
    ) -> [u8; P256_FIELD_BYTES];
    /// `crypto::kdf::Hkdf<16>` with SHA-256.
    fn hkdf_sha256_aes128_key(
        key_material: &[u8],
        salt: &[u8],
        info: &[u8],
    ) -> [u8; AES128_KEY_LENGTH];
    /// `crypto::RandBytesAsVector`.
    fn random_bytes(length: usize) -> Vec<u8>;
    /// `crypto::aead::Seal`: the ciphertext with the tag appended.
    fn aead_seal(
        algorithm: AeadAlgorithm,
        key: &[u8],
        plaintext: &[u8],
        nonce: &[u8],
        additional_data: &[u8],
    ) -> Vec<u8>;
    /// `crypto::aead::Open`. `None` if the authentication fails.
    fn aead_open(
        algorithm: AeadAlgorithm,
        key: &[u8],
        ciphertext: &[u8],
        nonce: &[u8],
        additional_data: &[u8],
    ) -> Option<Vec<u8>>;
    /// `crypto::hmac::SignSha256`.
    fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; 32];
    /// `crypto::hmac::VerifySha256`: compares in constant time.
    fn hmac_sha256_verify(key: &[u8], data: &[u8], mac: &[u8; 32]) -> bool;
}

/// `trusted_vault::SecureBoxSymmetricEncrypt`.
///
/// Encrypts `payload` according to SecureBox v2: the key is derived from
/// `shared_secret` with HKDF-SHA256, and `payload` is encrypted with AES-128-GCM
/// with a random 96-bit nonce and `header` as the additional data.
/// `shared_secret`, `header` and `payload` may be empty, though an empty
/// `shared_secret` should not be used.
pub fn secure_box_symmetric_encrypt<C: SecureBoxCrypto>(
    shared_secret: &[u8],
    header: &[u8],
    payload: &[u8],
) -> Vec<u8> {
    secure_box_encrypt_impl::<C>(None, shared_secret, header, payload)
}

/// `trusted_vault::SecureBoxSymmetricDecrypt`. `None` if the payload was
/// encrypted with different parameters, or it is not valid SecureBox data.
pub fn secure_box_symmetric_decrypt<C: SecureBoxCrypto>(
    shared_secret: &[u8],
    header: &[u8],
    encrypted_payload: &[u8],
) -> Option<Vec<u8>> {
    secure_box_decrypt_impl::<C>(None, shared_secret, header, encrypted_payload)
}

/// `SecureBoxComputeSecret`: the 16-byte AES-GCM key.
///
/// If `keys` is `Some`, the ECDH secret is computed first and used as the
/// start of the key material. `shared_secret` is appended, and the HKDF of the
/// result is the key. `shared_secret` may be empty.
fn secure_box_compute_secret<C: SecureBoxCrypto>(
    keys: Option<(&C::PrivateKey, &C::PublicKey)>,
    shared_secret: &[u8],
) -> [u8; AES128_KEY_LENGTH] {
    let mut dh_secret: Vec<u8> = Vec::new();
    let hkdf_info = match keys {
        Some((private_key, public_key)) => {
            dh_secret = C::ecdh_p256(public_key, private_key).to_vec();
            HKDF_INFO_WITH_PUBLIC_KEY
        }
        None => HKDF_INFO_WITHOUT_PUBLIC_KEY,
    };
    let key_material = concat_bytes(&[&dh_secret, shared_secret]);
    C::hkdf_sha256_aes128_key(&key_material, &HKDF_SALT, hkdf_info)
}

/// `SecureBoxEncryptImpl`. `keys` is the sender's private key and the
/// recipient's public key, or `None` for the symmetric mode. `shared_secret`,
/// `header` and `payload` may be empty.
fn secure_box_encrypt_impl<C: SecureBoxCrypto>(
    keys: Option<(&C::PrivateKey, &C::PublicKey)>,
    shared_secret: &[u8],
    header: &[u8],
    payload: &[u8],
) -> Vec<u8> {
    let secret = secure_box_compute_secret::<C>(keys, shared_secret);
    let nonce = C::random_bytes(NONCE_LENGTH);
    let ciphertext = C::aead_seal(SECURE_BOX_AEAD_ALGORITHM, &secret, payload, &nonce, header);
    let encoded_our_public_key = match keys {
        Some((our_private_key, _)) => C::public_key_to_uncompressed_x962_point(
            &C::public_key_from_private_key(our_private_key),
        ),
        None => Vec::new(),
    };
    concat_bytes(&[
        &SECURE_BOX_VERSION,
        &encoded_our_public_key,
        &nonce,
        &ciphertext,
    ])
}

/// `SecureBoxDecryptImpl`. `our_key_pair` may be unset. `None` if decryption
/// failed.
fn secure_box_decrypt_impl<C: SecureBoxCrypto>(
    our_key_pair: Option<&C::PrivateKey>,
    shared_secret: &[u8],
    header: &[u8],
    encrypted_payload: &[u8],
) -> Option<Vec<u8>> {
    let mut min_payload_size = VERSION_LENGTH + NONCE_LENGTH;
    if our_key_pair.is_some() {
        min_payload_size += EC_POINT_LENGTH;
    }
    // The version is checked only when the payload is long enough for it, as
    // the minimum size is at least the version length.
    if encrypted_payload.len() < min_payload_size
        || encrypted_payload.first() != Some(&SECURE_BOX_VERSION[0])
        || encrypted_payload.get(1) != Some(&SECURE_BOX_VERSION[1])
    {
        return None;
    }
    let mut offset = VERSION_LENGTH;
    let mut their_public_key: Option<C::PublicKey> = None;
    if our_key_pair.is_some() {
        let point = encrypted_payload.get(offset..offset + EC_POINT_LENGTH)?;
        their_public_key = Some(C::public_key_from_ec_p256_point(point)?);
        offset += EC_POINT_LENGTH;
    }
    let keys = our_key_pair.zip(their_public_key.as_ref());
    let secret_key = secure_box_compute_secret::<C>(keys, shared_secret);
    let nonce = encrypted_payload.get(offset..offset + NONCE_LENGTH)?;
    offset += NONCE_LENGTH;
    let ciphertext = encrypted_payload.get(offset..)?;
    C::aead_open(
        SECURE_BOX_AEAD_ALGORITHM,
        &secret_key,
        ciphertext,
        nonce,
        header,
    )
}

/// `ConcatBytes`: concatenates the spans.
fn concat_bytes(parts: &[&[u8]]) -> Vec<u8> {
    let total: usize = parts.iter().map(|part| part.len()).sum();
    let mut result = Vec::with_capacity(total);
    for part in parts {
        result.extend_from_slice(part);
    }
    result
}

/// `trusted_vault::SecureBoxPublicKey`.
/// The C++ copy constructor is deleted, so this type is not `Clone`.
pub struct SecureBoxPublicKey<C: SecureBoxCrypto> {
    key: C::PublicKey,
}

impl<C: SecureBoxCrypto> std::fmt::Debug for SecureBoxPublicKey<C> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SecureBoxPublicKey").finish_non_exhaustive()
    }
}

impl<C: SecureBoxCrypto> SecureBoxPublicKey<C> {
    /// `SecureBoxPublicKey::CreateByImport`. Takes an X9.62 formatted NIST
    /// P-256 point, as returned by [`export_to_bytes`](Self::export_to_bytes).
    /// `None` if the point format is not correct or it is not a valid P-256
    /// point.
    pub fn create_by_import(key_bytes: &[u8]) -> Option<Self> {
        let key = C::public_key_from_ec_p256_point(key_bytes)?;
        Some(Self::from_key(key))
    }

    /// The `explicit SecureBoxPublicKey(crypto::keypair::PublicKey)`
    /// constructor. `# Panics` if the key is not EC P-256 (`CHECK`).
    fn from_key(key: C::PublicKey) -> Self {
        assert!(
            C::public_key_is_ec_p256(&key),
            "CHECK failed: key_.IsEcP256()"
        );
        Self { key }
    }

    /// `SecureBoxPublicKey(crypto::keypair::PublicKey key, PassKey<SecureBoxKeyPair>)`.
    /// Only the key pair makes this key, so it is crate-private.
    pub(crate) fn new_for_key_pair(key: C::PublicKey) -> Self {
        Self::from_key(key)
    }

    /// `ExportToBytes`: the X9.62 formatted NIST P-256 point.
    pub fn export_to_bytes(&self) -> Vec<u8> {
        C::public_key_to_uncompressed_x962_point(&self.key)
    }

    /// `Encrypt`: SecureBox v2 with a fresh P-256 key pair for the sender.
    /// `shared_secret`, `header` and `payload` may be empty.
    pub fn encrypt(&self, shared_secret: &[u8], header: &[u8], payload: &[u8]) -> Vec<u8> {
        let our_key_pair = C::generate_ec_p256();
        secure_box_encrypt_impl::<C>(
            Some((&our_key_pair, &self.key)),
            shared_secret,
            header,
            payload,
        )
    }
}

/// `trusted_vault::SecureBoxPrivateKey`.
/// The C++ copy constructor is deleted, so this type is not `Clone`.
pub struct SecureBoxPrivateKey<C: SecureBoxCrypto> {
    key: C::PrivateKey,
}

impl<C: SecureBoxCrypto> std::fmt::Debug for SecureBoxPrivateKey<C> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SecureBoxPrivateKey")
            .finish_non_exhaustive()
    }
}

impl<C: SecureBoxCrypto> SecureBoxPrivateKey<C> {
    /// `SecureBoxPrivateKey::CreateByImport`. Takes a NIST P-256 scalar in
    /// padded big-endian format. `None` if the scalar cannot be decoded or the
    /// format is not correct.
    pub fn create_by_import(key_bytes: &[u8]) -> Option<Self> {
        let key = C::private_key_from_ec_p256_scalar(key_bytes)?;
        Some(Self::from_key(key))
    }

    /// The `explicit SecureBoxPrivateKey(crypto::keypair::PrivateKey)`
    /// constructor. `# Panics` if the key is not EC P-256 (`CHECK`).
    fn from_key(key: C::PrivateKey) -> Self {
        assert!(
            C::private_key_is_ec_p256(&key),
            "CHECK failed: key_.IsEcP256()"
        );
        Self { key }
    }

    /// `SecureBoxPrivateKey(crypto::keypair::PrivateKey key, PassKey<SecureBoxKeyPair>)`.
    /// Only the key pair makes this key, so it is crate-private.
    pub(crate) fn new_for_key_pair(key: C::PrivateKey) -> Self {
        Self::from_key(key)
    }

    /// `ExportToBytes`: the NIST P-256 scalar in padded big-endian format.
    pub fn export_to_bytes(&self) -> Vec<u8> {
        C::private_key_to_ec_p256_scalar(&self.key).to_vec()
    }

    /// `Decrypt`: the inverse of [`SecureBoxPublicKey::encrypt`]. `None` if the
    /// payload was encrypted with different parameters, or it is not valid
    /// SecureBox data.
    pub fn decrypt(
        &self,
        shared_secret: &[u8],
        header: &[u8],
        encrypted_payload: &[u8],
    ) -> Option<Vec<u8>> {
        secure_box_decrypt_impl::<C>(Some(&self.key), shared_secret, header, encrypted_payload)
    }
}

/// `trusted_vault::SecureBoxKeyPair`.
/// The C++ copy constructor is deleted, so this type is not `Clone`.
pub struct SecureBoxKeyPair<C: SecureBoxCrypto> {
    private_key: SecureBoxPrivateKey<C>,
    public_key: SecureBoxPublicKey<C>,
}

impl<C: SecureBoxCrypto> std::fmt::Debug for SecureBoxKeyPair<C> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SecureBoxKeyPair").finish_non_exhaustive()
    }
}

impl<C: SecureBoxCrypto> SecureBoxKeyPair<C> {
    /// `SecureBoxKeyPair::GenerateRandom`. Never fails.
    pub fn generate_random() -> Self {
        Self::from_private_key(C::generate_ec_p256())
    }

    /// `SecureBoxKeyPair::CreateByPrivateKeyImport`. Takes a NIST P-256 scalar
    /// in padded big-endian format. `None` if it cannot be decoded.
    pub fn create_by_private_key_import(private_key_bytes: &[u8]) -> Option<Self> {
        let key = C::private_key_from_ec_p256_scalar(private_key_bytes)?;
        Some(Self::from_private_key(key))
    }

    /// `explicit SecureBoxKeyPair(crypto::keypair::PrivateKey private_key)`:
    /// the public key is computed from the private key.
    fn from_private_key(private_key: C::PrivateKey) -> Self {
        let public = C::public_key_from_private_key(&private_key);
        let private_key = SecureBoxPrivateKey::new_for_key_pair(private_key);
        let public_key = SecureBoxPublicKey::new_for_key_pair(public);
        Self {
            private_key,
            public_key,
        }
    }

    /// `private_key()`.
    pub fn private_key(&self) -> &SecureBoxPrivateKey<C> {
        &self.private_key
    }

    /// `public_key()`.
    pub fn public_key(&self) -> &SecureBoxPublicKey<C> {
        &self.public_key
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::FakeCrypto;

    type Keys = SecureBoxKeyPair<FakeCrypto>;

    const TEST_SHARED_SECRET: &[u8] = b"TEST_SHARED_SECRET";
    const TEST_HEADER: &[u8] = b"TEST_HEADER";
    const TEST_PAYLOAD: &[u8] = b"TEST_PAYLOAD";

    #[test]
    fn should_return_null_if_create_by_import_with_incorrect_size() {
        // Sizes other than 65 bytes give nothing.
        assert!(SecureBoxPublicKey::<FakeCrypto>::create_by_import(&[1; 64]).is_none());
        assert!(SecureBoxPublicKey::<FakeCrypto>::create_by_import(&[1; 66]).is_none());
        assert!(SecureBoxPublicKey::<FakeCrypto>::create_by_import(&[]).is_none());
    }

    #[test]
    fn should_export_and_import_public_key() {
        let key_pair = Keys::generate_random();

        let exported_public_key = key_pair.public_key().export_to_bytes();
        assert_eq!(exported_public_key.len(), 65);

        let imported_public_key =
            SecureBoxPublicKey::<FakeCrypto>::create_by_import(&exported_public_key);
        let Some(imported_public_key) = imported_public_key else {
            panic!("the exported public key does not import");
        };
        assert_eq!(imported_public_key.export_to_bytes(), exported_public_key);
    }

    #[test]
    fn should_export_and_import_private_key() {
        let key_pair = Keys::generate_random();

        let exported_private_key = key_pair.private_key().export_to_bytes();
        assert_eq!(exported_private_key.len(), 32);

        let Some(imported_private_key) =
            SecureBoxPrivateKey::<FakeCrypto>::create_by_import(&exported_private_key)
        else {
            panic!("the exported private key does not import");
        };
        assert_eq!(imported_private_key.export_to_bytes(), exported_private_key);
    }

    #[test]
    fn should_export_private_key_and_import_key_pair() {
        let key_pair = Keys::generate_random();
        let exported_private_key = key_pair.private_key().export_to_bytes();

        let Some(imported_key_pair) = Keys::create_by_private_key_import(&exported_private_key)
        else {
            panic!("the exported private key does not import");
        };
        assert_eq!(
            imported_key_pair.private_key().export_to_bytes(),
            exported_private_key
        );
        assert_eq!(
            imported_key_pair.public_key().export_to_bytes(),
            key_pair.public_key().export_to_bytes()
        );
    }

    #[test]
    fn should_generate_different_keys() {
        let key_pair_a = Keys::generate_random();
        let key_pair_b = Keys::generate_random();

        assert_ne!(
            key_pair_a.public_key().export_to_bytes(),
            key_pair_b.public_key().export_to_bytes()
        );
        assert_ne!(
            key_pair_a.private_key().export_to_bytes(),
            key_pair_b.private_key().export_to_bytes()
        );
    }

    #[test]
    fn should_encrypt_then_decrypt() {
        let key_pair = Keys::generate_random();

        let encrypted =
            key_pair
                .public_key()
                .encrypt(TEST_SHARED_SECRET, TEST_HEADER, TEST_PAYLOAD);
        let decrypted = key_pair
            .private_key()
            .decrypt(TEST_SHARED_SECRET, TEST_HEADER, &encrypted);
        assert_eq!(decrypted.as_deref(), Some(TEST_PAYLOAD));
    }

    #[test]
    fn should_encrypt_then_decrypt_with_empty_shared_secret() {
        let key_pair = Keys::generate_random();

        let encrypted = key_pair
            .public_key()
            .encrypt(&[], TEST_HEADER, TEST_PAYLOAD);
        let decrypted = key_pair.private_key().decrypt(&[], TEST_HEADER, &encrypted);
        assert_eq!(decrypted.as_deref(), Some(TEST_PAYLOAD));
    }

    #[test]
    fn should_encrypt_then_decrypt_with_empty_header() {
        let key_pair = Keys::generate_random();

        let encrypted = key_pair
            .public_key()
            .encrypt(TEST_SHARED_SECRET, &[], TEST_PAYLOAD);
        let decrypted = key_pair
            .private_key()
            .decrypt(TEST_SHARED_SECRET, &[], &encrypted);
        assert_eq!(decrypted.as_deref(), Some(TEST_PAYLOAD));
    }

    #[test]
    fn should_encrypt_then_decrypt_with_empty_payload() {
        let key_pair = Keys::generate_random();

        let encrypted = key_pair
            .public_key()
            .encrypt(TEST_SHARED_SECRET, TEST_HEADER, &[]);
        let decrypted = key_pair
            .private_key()
            .decrypt(TEST_SHARED_SECRET, TEST_HEADER, &encrypted);
        assert_eq!(decrypted, Some(Vec::new()));
    }

    #[test]
    fn should_encrypt_then_decrypt_in_symmetric_mode() {
        let encrypted = secure_box_symmetric_encrypt::<FakeCrypto>(
            TEST_SHARED_SECRET,
            TEST_HEADER,
            TEST_PAYLOAD,
        );
        let decrypted =
            secure_box_symmetric_decrypt::<FakeCrypto>(TEST_SHARED_SECRET, TEST_HEADER, &encrypted);
        assert_eq!(decrypted.as_deref(), Some(TEST_PAYLOAD));
    }

    #[test]
    fn encrypted_payload_has_the_framing_of_secure_box_v2() {
        // Version, the sender's point, the nonce, the ciphertext and the tag.
        let key_pair = Keys::generate_random();
        let encrypted =
            key_pair
                .public_key()
                .encrypt(TEST_SHARED_SECRET, TEST_HEADER, TEST_PAYLOAD);
        assert_eq!(encrypted.len(), 2 + 65 + 12 + TEST_PAYLOAD.len() + 16);
        assert_eq!(encrypted.get(..2), Some(&[0x02u8, 0][..]));
        assert_eq!(encrypted.get(2), Some(&0x04));

        let symmetric = secure_box_symmetric_encrypt::<FakeCrypto>(
            TEST_SHARED_SECRET,
            TEST_HEADER,
            TEST_PAYLOAD,
        );
        assert_eq!(symmetric.len(), 2 + 12 + TEST_PAYLOAD.len() + 16);
        assert_eq!(symmetric.get(..2), Some(&[0x02u8, 0][..]));
    }

    #[test]
    fn decrypt_rejects_wrong_parameters_and_damaged_data() {
        let key_pair = Keys::generate_random();
        let encrypted =
            key_pair
                .public_key()
                .encrypt(TEST_SHARED_SECRET, TEST_HEADER, TEST_PAYLOAD);

        // Another shared secret or header.
        assert_eq!(
            key_pair
                .private_key()
                .decrypt(b"OTHER", TEST_HEADER, &encrypted),
            None
        );
        assert_eq!(
            key_pair
                .private_key()
                .decrypt(TEST_SHARED_SECRET, b"OTHER", &encrypted),
            None
        );
        // A wrong version.
        let mut wrong_version = encrypted.clone();
        wrong_version[0] = 0x01;
        assert_eq!(
            key_pair
                .private_key()
                .decrypt(TEST_SHARED_SECRET, TEST_HEADER, &wrong_version),
            None
        );
        // Shorter than the minimum size, and empty.
        assert_eq!(
            key_pair
                .private_key()
                .decrypt(TEST_SHARED_SECRET, TEST_HEADER, &encrypted[..60]),
            None
        );
        assert_eq!(
            key_pair
                .private_key()
                .decrypt(TEST_SHARED_SECRET, TEST_HEADER, &[]),
            None
        );
        // A changed tag.
        let mut changed_tag = encrypted.clone();
        if let Some(last) = changed_tag.last_mut() {
            *last ^= 0x01;
        }
        assert_eq!(
            key_pair
                .private_key()
                .decrypt(TEST_SHARED_SECRET, TEST_HEADER, &changed_tag),
            None
        );
    }

    #[test]
    fn symmetric_decrypt_rejects_short_input() {
        assert_eq!(
            secure_box_symmetric_decrypt::<FakeCrypto>(TEST_SHARED_SECRET, TEST_HEADER, &[2, 0]),
            None
        );
    }
}
