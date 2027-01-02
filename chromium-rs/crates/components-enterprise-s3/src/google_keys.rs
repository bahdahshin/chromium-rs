// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/enterprise/device_trust/core/attestation/google_keys.{h,cc}`.
//!
//! The two proto messages that the header uses (`GoogleRsaPublicKey` and
//! `DefaultGoogleRsaPublicKeySet`, from `device_trust_google_key.proto`) and the
//! `VAType` enum (`device_trust_interface.proto`) are not in any crate. They are
//! small, so their fields are ported here.

/// `enterprise_connectors::VAType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VAType {
    #[default]
    DefaultVa = 0,
    TestVa = 1,
}

/// `GoogleRsaPublicKey`: a proto2 message with two optional fields. An unset
/// field reads as its default.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GoogleRsaPublicKey {
    modulus_in_hex: Option<String>,
    key_id: Option<Vec<u8>>,
}

impl GoogleRsaPublicKey {
    /// `modulus_in_hex()`: the hex text, empty when unset.
    pub fn modulus_in_hex(&self) -> &str {
        self.modulus_in_hex.as_deref().unwrap_or("")
    }

    /// `set_modulus_in_hex()`.
    pub fn set_modulus_in_hex(&mut self, modulus_in_hex: &str) {
        self.modulus_in_hex = Some(modulus_in_hex.to_owned());
    }

    /// `has_key_id()`.
    pub fn has_key_id(&self) -> bool {
        self.key_id.is_some()
    }

    /// `key_id()`: the bytes, empty when unset.
    pub fn key_id(&self) -> &[u8] {
        self.key_id.as_deref().unwrap_or(&[])
    }

    /// `set_key_id()`.
    pub fn set_key_id(&mut self, key_id: &[u8]) {
        self.key_id = Some(key_id.to_vec());
    }
}

/// `DefaultGoogleRsaPublicKeySet`. An unset message is the default key.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DefaultGoogleRsaPublicKeySet {
    pub default_ca_encryption_key: GoogleRsaPublicKey,
    pub default_va_signing_key: GoogleRsaPublicKey,
    pub default_va_encryption_key: GoogleRsaPublicKey,
}

// VA server instance for prod.
// http://test-dvproxy-server.sandbox.google.com

const DEFAULT_VA_SIGNING_PUBLIC_KEY: &str =
    "bf7fefa3a661437b26aed0801db64d7ba8b58875c351d3bdc9f653847d4a67b3b67479327724d56aa0f71a3f57c2290fdc1ff05df80589715e381dfbbda2c4ac114c30d0a73c5b7b2e22178d26d8b65860aa8dd65e1b3d61a07c81de87c1e7e4590145624936a011ece10434c1d5d41f917c3dc4b41dd8392479130c4fd6eafc3bb4e0dedcc8f6a9c28428bf8fbba8bd6438a325a9d3eabee1e89e838138ad9969c292c6d9f6f52522333b84ddf9471ffe00f01bf2de5faa1621f967f49e158bf2b305360f886826cc6fdbef11a12b2d6002d70d8d1e8f40e0901ff94c203cb201a36a0bd6e83955f14b494f4f2f17c0c826657b85c25ffb8a73599721fa17ab";
const DEFAULT_VA_ENCRYPTION_PUBLIC_KEY: &str =
    "edba5e723da811e41636f792c7a77aef633fbf39b542aa537c93c93eaba7a3b10bc3e484388c13d625ef5573358ec9e7fbeb6baaaa87ca87d93fb61bf5760e296813c435763ed2c81f631e26e3ff1a670261cdc3c39a4640b6bbf4ead3d6587be43ef7f1f08e7596b628ec0b44c9b7ad71c9ee3a1258852c7a986c7614f0c4ecf0ce147650a53b6aa9ae107374a2d6d4e7922065f2f6eb537a994372e1936c87eb08318611d44daf6044f8527687dc7ce5319b51eae6ab12bee6bd16e59c499efa53d80232ae886c7ee9ad8bc1cbd6e4ac55cb8fa515671f7e7ad66e98769f52c3c309f98bf08a3b8fbb0166e97906151b46402217e65c5d01ddac8514340e8b";
/// The key ID of the default encryption key, 5 bytes with the leading 0x00.
const DEFAULT_VA_ENCRYPTION_PUBLIC_KEY_ID: &[u8] = &[0x00, 0x4a, 0xe2, 0xdc, 0xae];

// VA server instance for QA.
// https://qa-dvproxy-server-gws.sandbox.google.com
const TEST_VA_SIGNING_PUBLIC_KEY: &str =
    "baab3e277518c65b1b98290bb55061df9a50b9f32a4b0ff61c7c61c51e966fcdc891799a39ee0b7278f204a2b45a7e615080ff8f69f668e05adcf3486b319f80f9da814d9b86b16a3e68b4ce514ab5591112838a68dc3bfdcc4043a5aa8de52cae936847a271971ecaa188172692c13f3b0321239c90559f3b7ba91e66d38ef4db4c75104ac5f2f15e55a463c49753a88e56906b1725fd3f0c1372beb16d4904752c74452b0c9f757ee12877a859dd0666cafaccbfc33fe67d98a89a2c12ef525e4b16ea8972577dbfc567c2625a3eee6bcaa6cb4939b941f57236d1d57243f8c9766938269a8034d82fbd44044d2ee6a5c7275589afc3790b60280c0689900f";
const TEST_VA_ENCRYPTION_PUBLIC_KEY: &str =
    "c0c116e7ded8d7c1e577f9c8fb0d267c3c5c3e3b6800abb0309c248eaa5cd9bf91945132e4bb0111711356a388b756788e20bc1ecc9261ea9bcae8369cfd050ed8dc00b50fbe36d2c1c8a9b335f2e11096be76bebce8b5dcb0dc39ac0fd963b051474f794d4289cc0c52d0bab451b9e69a43ecd3a84330b0b2de4365c038ffceec0f1999d789615849c2f3c29d1d9ed42ccb7f330d5b56f40fb7cc6556190c3b698c20d83fb341a442fd69701fe0bdc41bdcf8056ccbc8d9b4275e8e43ec6b63c1ae70d52838dfa90a9cd9e7b6bd88ed3abf4fab444347104e30e635f4f296ac4c91939103e317d0eca5f36c48102e967f176a19a42220f3cf14634b6773be07";
/// The key ID of the QA encryption key, 5 bytes with the leading 0x00.
const TEST_VA_ENCRYPTION_PUBLIC_KEY_ID: &[u8] = &[0x00, 0xef, 0x22, 0x0f, 0xb0];

/// One value for each `VAType`.
#[derive(Clone, Debug, PartialEq, Eq)]
struct PerVaType {
    default_va: GoogleRsaPublicKey,
    test_va: GoogleRsaPublicKey,
}

impl PerVaType {
    fn get(&self, va_type: VAType) -> &GoogleRsaPublicKey {
        match va_type {
            VAType::DefaultVa => &self.default_va,
            VAType::TestVa => &self.test_va,
        }
    }
}

/// `GoogleKeys`: the public keys, with their key IDs, that the attestation
/// service uses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GoogleKeys {
    va_signing_keys: PerVaType,
    va_encryption_keys: PerVaType,
}

impl GoogleKeys {
    /// `GoogleKeys()`: the built-in keys. The signing keys have no key ID.
    pub fn new() -> Self {
        let mut default_signing = GoogleRsaPublicKey::default();
        default_signing.set_modulus_in_hex(DEFAULT_VA_SIGNING_PUBLIC_KEY);
        let mut test_signing = GoogleRsaPublicKey::default();
        test_signing.set_modulus_in_hex(TEST_VA_SIGNING_PUBLIC_KEY);

        let mut default_encryption = GoogleRsaPublicKey::default();
        default_encryption.set_modulus_in_hex(DEFAULT_VA_ENCRYPTION_PUBLIC_KEY);
        default_encryption.set_key_id(DEFAULT_VA_ENCRYPTION_PUBLIC_KEY_ID);
        let mut test_encryption = GoogleRsaPublicKey::default();
        test_encryption.set_modulus_in_hex(TEST_VA_ENCRYPTION_PUBLIC_KEY);
        test_encryption.set_key_id(TEST_VA_ENCRYPTION_PUBLIC_KEY_ID);

        Self {
            va_signing_keys: PerVaType {
                default_va: default_signing,
                test_va: test_signing,
            },
            va_encryption_keys: PerVaType {
                default_va: default_encryption,
                test_va: test_encryption,
            },
        }
    }

    /// `GoogleKeys(const DefaultGoogleRsaPublicKeySet&)`: the built-in keys,
    /// with the default VA keys replaced by those of `default_key_set`.
    pub fn from_default_set(default_key_set: &DefaultGoogleRsaPublicKeySet) -> Self {
        let mut keys = Self::new();
        keys.va_signing_keys.default_va = default_key_set.default_va_signing_key.clone();
        keys.va_encryption_keys.default_va = default_key_set.default_va_encryption_key.clone();
        keys
    }

    /// `va_signing_key(va_type)`.
    pub fn va_signing_key(&self, va_type: VAType) -> &GoogleRsaPublicKey {
        self.va_signing_keys.get(va_type)
    }

    /// `va_encryption_key(va_type)`.
    pub fn va_encryption_key(&self, va_type: VAType) -> &GoogleRsaPublicKey {
        self.va_encryption_keys.get(va_type)
    }
}

impl Default for GoogleKeys {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
#[path = "google_keys_tests.rs"]
mod tests;
