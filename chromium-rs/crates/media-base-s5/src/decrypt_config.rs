// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/decrypt_config.h` and `decrypt_config.cc`.
//!
//! A `DecryptConfig` holds the encryption parameters of one encrypted buffer:
//! the key ID, the initialization vector, the subsample layout and, for 'cbcs',
//! the encryption pattern.

use chromium_base::strings::hex_encode;
use media_base_s2::encryption_scheme::{get_encryption_scheme_name, EncryptionScheme};
use media_base_s3::encryption_pattern::EncryptionPattern;
use media_base_s3::subsample_entry::SubsampleEntry;
use std::fmt;

/// `DecryptConfig::kDecryptionKeySize`: keys are always 128 bits.
pub const DECRYPTION_KEY_SIZE: usize = 16;

/// The C++ `DecryptConfig`. The C++ strings are byte strings, so the key ID and
/// the IV are `Vec<u8>`.
#[derive(Clone, Debug)]
pub struct DecryptConfig {
    encryption_scheme: EncryptionScheme,
    key_id: Vec<u8>,
    // Initialization vector.
    iv: Vec<u8>,
    // Subsample information. May be empty for some formats, meaning the entire
    // frame (less data ignored by data_offset_) is encrypted.
    subsamples: Vec<SubsampleEntry>,
    // Only specified if the encryption scheme requires a pattern.
    encryption_pattern: Option<EncryptionPattern>,
}

impl DecryptConfig {
    /// `DecryptConfig::CreateCencConfig`: a 'cenc' config, which has no pattern.
    ///
    /// # Panics
    ///
    /// The same checks as [`DecryptConfig::new`].
    pub fn create_cenc_config(key_id: &[u8], iv: &[u8], subsamples: &[SubsampleEntry]) -> Self {
        Self::new(EncryptionScheme::Cenc, key_id, iv, subsamples, None)
    }

    /// `DecryptConfig::CreateCbcsConfig`: a 'cbcs' config, with an optional
    /// pattern.
    ///
    /// # Panics
    ///
    /// The same checks as [`DecryptConfig::new`].
    pub fn create_cbcs_config(
        key_id: &[u8],
        iv: &[u8],
        subsamples: &[SubsampleEntry],
        encryption_pattern: Option<EncryptionPattern>,
    ) -> Self {
        Self::new(
            EncryptionScheme::Cbcs,
            key_id,
            iv,
            subsamples,
            encryption_pattern,
        )
    }

    /// The C++ constructor.
    ///
    /// # Panics
    ///
    /// The C++ `CHECK`s fail, and this panics, when the scheme is
    /// `Unencrypted` (an unencrypted buffer has no `DecryptConfig`), when
    /// `key_id` is empty, when `iv` is not [`DECRYPTION_KEY_SIZE`] bytes, or
    /// when a pattern is given for a scheme other than 'cbcs'.
    pub fn new(
        encryption_scheme: EncryptionScheme,
        key_id: &[u8],
        iv: &[u8],
        subsamples: &[SubsampleEntry],
        encryption_pattern: Option<EncryptionPattern>,
    ) -> Self {
        // Unencrypted blocks should not have a DecryptConfig.
        assert_ne!(
            encryption_scheme,
            EncryptionScheme::Unencrypted,
            "Unencrypted blocks should not have a DecryptConfig"
        );
        assert!(!key_id.is_empty(), "key_id must not be empty");
        assert_eq!(
            iv.len(),
            DECRYPTION_KEY_SIZE,
            "iv must be {DECRYPTION_KEY_SIZE} bytes"
        );
        // Pattern not allowed for non-'cbcs' schemes.
        assert!(
            encryption_scheme == EncryptionScheme::Cbcs || encryption_pattern.is_none(),
            "Pattern not allowed for non-'cbcs' schemes"
        );
        Self {
            encryption_scheme,
            key_id: key_id.to_vec(),
            iv: iv.to_vec(),
            subsamples: subsamples.to_vec(),
            encryption_pattern,
        }
    }

    /// `DecryptConfig::key_id`.
    pub fn key_id(&self) -> &[u8] {
        &self.key_id
    }

    /// `DecryptConfig::iv`.
    pub fn iv(&self) -> &[u8] {
        &self.iv
    }

    /// `DecryptConfig::subsamples`.
    pub fn subsamples(&self) -> &[SubsampleEntry] {
        &self.subsamples
    }

    /// `DecryptConfig::encryption_scheme`.
    pub fn encryption_scheme(&self) -> EncryptionScheme {
        self.encryption_scheme
    }

    /// `DecryptConfig::encryption_pattern`. The C++ returns a reference to the
    /// optional; the pattern is `Copy`, so this returns it by value.
    pub fn encryption_pattern(&self) -> Option<EncryptionPattern> {
        self.encryption_pattern
    }

    /// `DecryptConfig::CopyNewSubsamplesIV`: a config with the same scheme,
    /// key ID and pattern, and new subsamples and IV.
    ///
    /// # Panics
    ///
    /// The same checks as [`DecryptConfig::new`], on the new IV.
    pub fn copy_new_subsamples_iv(&self, subsamples: &[SubsampleEntry], iv: &[u8]) -> Self {
        Self::new(
            self.encryption_scheme,
            &self.key_id,
            iv,
            subsamples,
            self.encryption_pattern,
        )
    }

    /// `DecryptConfig::HasPattern`: whether an encryption pattern is set.
    pub fn has_pattern(&self) -> bool {
        self.encryption_pattern.is_some()
    }

    /// `DecryptConfig::Matches`: true if all fields in `config` match this
    /// config.
    pub fn matches(&self, config: &DecryptConfig) -> bool {
        if self.key_id != config.key_id
            || self.iv != config.iv
            || self.subsamples.len() != config.subsamples.len()
            || self.encryption_scheme != config.encryption_scheme
            || self.encryption_pattern != config.encryption_pattern
        {
            return false;
        }
        self.subsamples
            .iter()
            .zip(config.subsamples.iter())
            .all(|(a, b)| a.clear_bytes == b.clear_bytes && a.cypher_bytes == b.cypher_bytes)
    }

    /// `DecryptConfig::Print`: writes the config to `os`, as the C++ `operator<<`
    /// does.
    pub fn print<W: fmt::Write>(&self, os: &mut W) -> fmt::Result {
        write!(
            os,
            "key_id:'{}' iv:'{}' scheme:{}",
            hex_encode(&self.key_id),
            hex_encode(&self.iv),
            get_encryption_scheme_name(self.encryption_scheme)
        )?;

        if let Some(pattern) = self.encryption_pattern {
            write!(
                os,
                " pattern:{}:{}",
                pattern.crypt_byte_block(),
                pattern.skip_byte_block()
            )?;
        }

        write!(os, " subsamples:[")?;
        for entry in &self.subsamples {
            write!(
                os,
                "(clear:{}, cypher:{})",
                entry.clear_bytes, entry.cypher_bytes
            )?;
        }
        write!(os, "]")
    }
}

/// The C++ `operator<<(std::ostream&, const DecryptConfig&)`.
impl fmt::Display for DecryptConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.print(f)
    }
}

#[cfg(test)]
#[path = "decrypt_config_tests.rs"]
mod tests;
