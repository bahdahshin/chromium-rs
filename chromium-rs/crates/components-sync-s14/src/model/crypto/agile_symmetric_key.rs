// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/model/crypto/agile_symmetric_key.h` and `.cc`.
//!
//! The C++ code reads the libraries of the process: the AEAD functions, the
//! random bytes, the hashes of the legacy Nigori keys and the feature flags.
//! Here they are in an [`AgileCrypto`] that every operation takes.

use chromium_base::feature::FeatureList;
use chromium_proto::components::sync::protocol::agile_encryption_keys::{
    AgileSymmetricKey as ProtoKey, AgileSymmetricKey_Aes256GcmKey,
    AgileSymmetricKey_Chacha20Poly1305Key, AgileSymmetricKey_KeyTypeOneof,
};
use chromium_proto::components::sync::protocol::nigori_specifics::NigoriKey;
use components_sync_s3::model::crypto::nigori::{Nigori, NigoriPassKey};
use crypto_s1::primitives::Primitives;
use crypto_s1::random::rand_bytes_as_vector;
use crypto_s2::aead::{self, Aead, AeadLibrary, Algorithm};
use third_party_api::crypto::SecureRandom;

/// The libraries that the keys of this module use.
pub struct AgileCrypto<'a, L: AeadLibrary> {
    /// The AEAD functions of the BoringSSL library.
    pub aead: &'a L,
    /// The hashes and the ciphers of the legacy Nigori keys.
    pub primitives: &'a dyn Primitives,
    /// `crypto::RandBytes`.
    pub rng: &'a dyn SecureRandom,
    /// The feature flags, read by the legacy Nigori encryption.
    pub features: &'a FeatureList,
}

/// `kDefaultAgileSymmetricKeyAlgorithm`.
const DEFAULT_AGILE_SYMMETRIC_KEY_ALGORITHM: Algorithm = Algorithm::Aes256Gcm;

/// `AgileSymmetricKey`: an AEAD-based symmetric key, or a legacy Nigori key.
#[derive(Debug)]
pub struct AgileSymmetricKey {
    cipher: Cipher,
}

/// The private `AgileSymmetricKey::Cipher`, which the C++ code has as a virtual
/// interface with two implementations.
#[derive(Debug)]
enum Cipher {
    Aead(AeadCipher),
    LegacyNigori(LegacyNigoriCipher),
}

/// `AgileSymmetricKey::AeadCipher`.
#[derive(Debug)]
struct AeadCipher {
    alg: Algorithm,
    key: Vec<u8>,
}

/// `AgileSymmetricKey::LegacyNigoriCipher`.
struct LegacyNigoriCipher {
    nigori: Nigori,
}

impl std::fmt::Debug for LegacyNigoriCipher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("LegacyNigoriCipher")
    }
}

impl AgileSymmetricKey {
    /// `AgileSymmetricKey::CreateRandom`: a key with a random AES-256-GCM key.
    pub fn create_random<L: AeadLibrary>(crypto: &AgileCrypto<'_, L>) -> Option<Self> {
        let alg = DEFAULT_AGILE_SYMMETRIC_KEY_ALGORITHM;
        let key = rand_bytes_as_vector(crypto.rng, aead::key_size_for(crypto.aead, alg));
        AeadCipher::create_from_algorithm_and_key_material(crypto.aead, alg, key).map(|cipher| {
            Self {
                cipher: Cipher::Aead(cipher),
            }
        })
    }

    /// `AgileSymmetricKey::FromLegacyNigoriProto`: wraps a legacy Nigori key.
    pub fn from_legacy_nigori_proto(proto: &NigoriKey) -> Option<Self> {
        let nigori = Nigori::create_by_import(
            NigoriPassKey::for_testing(),
            proto.encryption_key.as_deref().unwrap_or_default(),
            proto.mac_key.as_deref().unwrap_or_default(),
        )?;
        Self::create_from_cipher_if_not_null(Some(Cipher::LegacyNigori(LegacyNigoriCipher {
            nigori,
        })))
    }

    /// `CreateFromCipherIfNotNull`: the key of `cipher`, or `None` if there is no
    /// cipher.
    fn create_from_cipher_if_not_null(cipher: Option<Cipher>) -> Option<Self> {
        cipher.map(|cipher| Self { cipher })
    }

    /// `AgileSymmetricKey::FromProto`: reads the algorithm from `proto`. Returns
    /// `None` if the proto has no key type or the key has the wrong size.
    pub fn from_proto<L: AeadLibrary>(
        crypto: &AgileCrypto<'_, L>,
        proto: &ProtoKey,
    ) -> Option<Self> {
        match &proto.key_type {
            None => None,
            Some(AgileSymmetricKey_KeyTypeOneof::Aes256Gcm(aes_proto)) => {
                AeadCipher::create_from_algorithm_and_key_material(
                    crypto.aead,
                    Algorithm::Aes256Gcm,
                    aes_proto.key.clone().unwrap_or_default(),
                )
                .map(|cipher| Self {
                    cipher: Cipher::Aead(cipher),
                })
            }
            Some(AgileSymmetricKey_KeyTypeOneof::Chacha20Poly1305(chacha_proto)) => {
                AeadCipher::create_from_algorithm_and_key_material(
                    crypto.aead,
                    Algorithm::ChaCha20Poly1305,
                    chacha_proto.key.clone().unwrap_or_default(),
                )
                .map(|cipher| Self {
                    cipher: Cipher::Aead(cipher),
                })
            }
            Some(AgileSymmetricKey_KeyTypeOneof::LegacyNigori(legacy)) => {
                Self::from_legacy_nigori_proto(legacy)
            }
        }
    }

    /// `Encrypt`: the nonce and the ciphertext, which [`Self::decrypt`] reads.
    pub fn encrypt<L: AeadLibrary>(
        &self,
        crypto: &AgileCrypto<'_, L>,
        plaintext: &[u8],
    ) -> Vec<u8> {
        match &self.cipher {
            Cipher::Aead(cipher) => cipher.encrypt(crypto, plaintext),
            Cipher::LegacyNigori(cipher) => cipher.encrypt(crypto, plaintext),
        }
    }

    /// `Decrypt`. Returns `None` if the decryption or the verification fails.
    pub fn decrypt<L: AeadLibrary>(
        &self,
        crypto: &AgileCrypto<'_, L>,
        ciphertext: &[u8],
    ) -> Option<Vec<u8>> {
        match &self.cipher {
            Cipher::Aead(cipher) => cipher.decrypt(crypto, ciphertext),
            Cipher::LegacyNigori(cipher) => cipher.decrypt(crypto, ciphertext),
        }
    }

    /// `ToProto`: the key as a proto.
    pub fn to_proto(&self) -> ProtoKey {
        match &self.cipher {
            Cipher::Aead(cipher) => cipher.to_proto(),
            Cipher::LegacyNigori(cipher) => cipher.to_proto(),
        }
    }

    /// `GetLegacyNigoriKeyName`: the name of a legacy Nigori key, or an empty
    /// string for the other keys.
    pub fn get_legacy_nigori_key_name(&self, primitives: &dyn Primitives) -> String {
        match &self.cipher {
            Cipher::Aead(_) => String::new(),
            Cipher::LegacyNigori(cipher) => cipher.nigori.get_key_name(primitives),
        }
    }
}

impl AeadCipher {
    /// `CreateFromAlgorithmAndKeyMaterial`. Returns `None` if the key does not
    /// have the key size of `alg`.
    fn create_from_algorithm_and_key_material<L: AeadLibrary>(
        lib: &L,
        alg: Algorithm,
        key: Vec<u8>,
    ) -> Option<Self> {
        if key.len() != aead::key_size_for(lib, alg) {
            return None;
        }
        Some(Self { alg, key })
    }

    fn encrypt<L: AeadLibrary>(&self, crypto: &AgileCrypto<'_, L>, plaintext: &[u8]) -> Vec<u8> {
        let aead = Aead::new(crypto.aead, self.alg, &self.key);
        let nonce_size = aead::nonce_size_for(crypto.aead, self.alg);
        let nonce = rand_bytes_as_vector(crypto.rng, nonce_size);
        let ciphertext = aead.seal(plaintext, &nonce, &[]);
        let mut output = Vec::with_capacity(nonce.len() + ciphertext.len());
        output.extend_from_slice(&nonce);
        output.extend_from_slice(&ciphertext);
        output
    }

    fn decrypt<L: AeadLibrary>(
        &self,
        crypto: &AgileCrypto<'_, L>,
        ciphertext: &[u8],
    ) -> Option<Vec<u8>> {
        let nonce_size = aead::nonce_size_for(crypto.aead, self.alg);
        // `SpanReader::Read`: a short input gives no nonce.
        let (nonce, raw_ciphertext) = ciphertext.split_at_checked(nonce_size)?;
        let aead = Aead::new(crypto.aead, self.alg, &self.key);
        aead.open(raw_ciphertext, nonce, &[])
    }

    fn to_proto(&self) -> ProtoKey {
        let key_type = match self.alg {
            Algorithm::Aes256Gcm => {
                AgileSymmetricKey_KeyTypeOneof::Aes256Gcm(AgileSymmetricKey_Aes256GcmKey {
                    key: Some(self.key.clone()),
                    unknown_fields: Vec::new(),
                })
            }
            Algorithm::ChaCha20Poly1305 => AgileSymmetricKey_KeyTypeOneof::Chacha20Poly1305(
                AgileSymmetricKey_Chacha20Poly1305Key {
                    key: Some(self.key.clone()),
                    unknown_fields: Vec::new(),
                },
            ),
            // The constructors take only the two algorithms above.
            Algorithm::Aes128CtrHmacSha256 | Algorithm::Aes128Gcm | Algorithm::Aes256GcmSiv => {
                panic!("NOTREACHED: unsupported AEAD algorithm")
            }
        };
        ProtoKey {
            key_type: Some(key_type),
            unknown_fields: Vec::new(),
        }
    }
}

impl LegacyNigoriCipher {
    fn encrypt<L: AeadLibrary>(&self, crypto: &AgileCrypto<'_, L>, plaintext: &[u8]) -> Vec<u8> {
        self.nigori
            .encrypt_to_bytes(crypto.features, crypto.primitives, crypto.rng, plaintext)
    }

    fn decrypt<L: AeadLibrary>(
        &self,
        crypto: &AgileCrypto<'_, L>,
        ciphertext: &[u8],
    ) -> Option<Vec<u8>> {
        self.nigori
            .decrypt_from_bytes(crypto.primitives, ciphertext)
    }

    fn to_proto(&self) -> ProtoKey {
        let (encryption_key, mac_key) = self.nigori.export_keys();
        ProtoKey {
            key_type: Some(AgileSymmetricKey_KeyTypeOneof::LegacyNigori(NigoriKey {
                encryption_key: Some(encryption_key),
                mac_key: Some(mac_key),
                unknown_fields: Vec::new(),
            })),
            unknown_fields: Vec::new(),
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;
