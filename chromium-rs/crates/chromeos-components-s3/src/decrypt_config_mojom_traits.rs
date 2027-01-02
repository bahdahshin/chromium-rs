// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/components/cdm_factory_daemon/mojom/
//! decrypt_config_mojom_traits.h` and `.cc`.
//!
//! The C++ traits convert the media types to and from the mojom types of
//! `chromeos.cdm.mojom`, which are generated from `content_decryption_module.mojom`.
//! The generated types are not in any crate, so the `mojom` module below has the
//! types that this file uses, with the values of the mojom file. The mojo
//! serialization is not ported: the data views are the values that the generated
//! readers give to `Read`.
//!
//! `Read` of the C++ `DecryptConfig` calls a constructor that CHECKs its
//! arguments. Here `read` checks them first, and returns `None` for a value that
//! the constructor would reject, so that the caller rejects the message.

use media_base_s10::decryptor::DecryptorStatus;
use media_base_s2::encryption_scheme::EncryptionScheme;
use media_base_s3::encryption_pattern::EncryptionPattern;
use media_base_s3::subsample_entry::SubsampleEntry;
use media_base_s5::decrypt_config::{DecryptConfig, DECRYPTION_KEY_SIZE};

/// The generated types of `chromeos.cdm.mojom`, as this file uses them.
pub mod mojom {
    /// `chromeos.cdm.mojom.DecryptStatus`. The values are 0 to 2.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum DecryptStatus {
        Success,
        NoKey,
        Failure,
    }

    /// `chromeos.cdm.mojom.EncryptionScheme`. The values are 0 and 1.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum EncryptionScheme {
        Cenc,
        Cbcs,
    }

    impl EncryptionScheme {
        /// The mojom enum from its wire number. `None` for a number the enum
        /// does not have.
        pub fn from_i32(number: i32) -> Option<Self> {
            match number {
                0 => Some(Self::Cenc),
                1 => Some(Self::Cbcs),
                _ => None,
            }
        }
    }

    /// `chromeos.cdm.mojom.EncryptionPattern`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct EncryptionPatternDataView {
        pub crypt_byte_block: u32,
        pub skip_byte_block: u32,
    }

    /// `chromeos.cdm.mojom.SubsampleEntry`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct SubsampleEntryDataView {
        pub clear_bytes: u32,
        pub cipher_bytes: u32,
    }

    /// `chromeos.cdm.mojom.DecryptConfig`, as the reader gives it: the scheme is
    /// the wire number, which `read` checks.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct DecryptConfigDataView {
        pub encryption_scheme: i32,
        pub key_id: Vec<u8>,
        pub iv: Vec<u8>,
        pub subsamples: Vec<SubsampleEntryDataView>,
        pub encryption_pattern: Option<EncryptionPatternDataView>,
    }
}

use mojom::{
    DecryptConfigDataView, DecryptStatus, EncryptionPatternDataView, SubsampleEntryDataView,
};

/// `EnumTraits<DecryptStatus, media::Decryptor::Status>`.
pub struct DecryptStatusEnumTraits;

impl DecryptStatusEnumTraits {
    /// `ToMojom`. Both "need more data" and "error" are sent as a failure.
    pub fn to_mojom(input: DecryptorStatus) -> DecryptStatus {
        match input {
            DecryptorStatus::Success => DecryptStatus::Success,
            DecryptorStatus::NoKey => DecryptStatus::NoKey,
            DecryptorStatus::NeedMoreData | DecryptorStatus::Error => DecryptStatus::Failure,
        }
    }

    /// `FromMojom`. A failure is an error.
    pub fn from_mojom(input: DecryptStatus) -> Option<DecryptorStatus> {
        Some(match input {
            DecryptStatus::Success => DecryptorStatus::Success,
            DecryptStatus::NoKey => DecryptorStatus::NoKey,
            DecryptStatus::Failure => DecryptorStatus::Error,
        })
    }
}

/// `EnumTraits<EncryptionScheme, media::EncryptionScheme>`.
pub struct EncryptionSchemeEnumTraits;

impl EncryptionSchemeEnumTraits {
    /// `ToMojom`.
    ///
    /// # Panics
    ///
    /// Panics for `Unencrypted`, which the C++ `NOTREACHED()` rejects: an
    /// unencrypted buffer has no decrypt config.
    pub fn to_mojom(input: EncryptionScheme) -> mojom::EncryptionScheme {
        match input {
            EncryptionScheme::Unencrypted => {
                panic!("an unencrypted buffer has no encryption scheme to send")
            }
            EncryptionScheme::Cenc => mojom::EncryptionScheme::Cenc,
            EncryptionScheme::Cbcs => mojom::EncryptionScheme::Cbcs,
        }
    }

    /// `FromMojom`.
    pub fn from_mojom(input: mojom::EncryptionScheme) -> Option<EncryptionScheme> {
        Some(match input {
            mojom::EncryptionScheme::Cenc => EncryptionScheme::Cenc,
            mojom::EncryptionScheme::Cbcs => EncryptionScheme::Cbcs,
        })
    }
}

/// `StructTraits<EncryptionPatternDataView, media::EncryptionPattern>`.
pub struct EncryptionPatternStructTraits;

impl EncryptionPatternStructTraits {
    /// `crypt_byte_block`.
    pub fn crypt_byte_block(input: &EncryptionPattern) -> u32 {
        input.crypt_byte_block()
    }

    /// `skip_byte_block`.
    pub fn skip_byte_block(input: &EncryptionPattern) -> u32 {
        input.skip_byte_block()
    }

    /// `Read`: `None` when the pattern is not valid, as `EncryptionPattern::Create`
    /// refuses it.
    pub fn read(input: &EncryptionPatternDataView) -> Option<EncryptionPattern> {
        EncryptionPattern::create(input.crypt_byte_block, input.skip_byte_block)
    }
}

/// `StructTraits<SubsampleEntryDataView, media::SubsampleEntry>`.
pub struct SubsampleEntryStructTraits;

impl SubsampleEntryStructTraits {
    /// `clear_bytes`.
    pub fn clear_bytes(input: &SubsampleEntry) -> u32 {
        input.clear_bytes
    }

    /// `cipher_bytes`.
    pub fn cipher_bytes(input: &SubsampleEntry) -> u32 {
        input.cypher_bytes
    }

    /// `Read`.
    pub fn read(input: &SubsampleEntryDataView) -> SubsampleEntry {
        SubsampleEntry::new(input.clear_bytes, input.cipher_bytes)
    }
}

/// `StructTraits<DecryptConfigDataView, std::unique_ptr<media::DecryptConfig>>`.
/// A null decrypt config is `None`.
pub struct DecryptConfigStructTraits;

impl DecryptConfigStructTraits {
    /// `IsNull`.
    pub fn is_null(input: &Option<DecryptConfig>) -> bool {
        input.is_none()
    }

    /// `SetToNull`.
    pub fn set_to_null(output: &mut Option<DecryptConfig>) {
        *output = None;
    }

    /// `encryption_scheme`.
    pub fn encryption_scheme(input: &DecryptConfig) -> EncryptionScheme {
        input.encryption_scheme()
    }

    /// `key_id`. The bytes are kept as they are.
    pub fn key_id(input: &DecryptConfig) -> &[u8] {
        input.key_id()
    }

    /// `iv`.
    pub fn iv(input: &DecryptConfig) -> &[u8] {
        input.iv()
    }

    /// `subsamples`.
    pub fn subsamples(input: &DecryptConfig) -> &[SubsampleEntry] {
        input.subsamples()
    }

    /// `encryption_pattern`.
    pub fn encryption_pattern(input: &DecryptConfig) -> Option<EncryptionPattern> {
        input.encryption_pattern()
    }

    /// `Read`. Returns `None` when a field is not valid, or when the
    /// `DecryptConfig` constructor would CHECK on the values.
    pub fn read(input: &DecryptConfigDataView) -> Option<DecryptConfig> {
        let scheme = mojom::EncryptionScheme::from_i32(input.encryption_scheme)?;
        let encryption_scheme = EncryptionSchemeEnumTraits::from_mojom(scheme)?;
        let subsamples: Vec<SubsampleEntry> = input
            .subsamples
            .iter()
            .map(SubsampleEntryStructTraits::read)
            .collect();
        let encryption_pattern = match &input.encryption_pattern {
            Some(pattern) => Some(EncryptionPatternStructTraits::read(pattern)?),
            None => None,
        };
        // The checks of the DecryptConfig constructor.
        if input.key_id.is_empty() || input.iv.len() != DECRYPTION_KEY_SIZE {
            return None;
        }
        if encryption_scheme != EncryptionScheme::Cbcs && encryption_pattern.is_some() {
            return None;
        }
        Some(DecryptConfig::new(
            encryption_scheme,
            &input.key_id,
            &input.iv,
            &subsamples,
            encryption_pattern,
        ))
    }

    /// The data view that the writer of the mojom struct sends for `input`. Used
    /// by the tests to round trip the struct.
    pub fn to_data_view(input: &DecryptConfig) -> DecryptConfigDataView {
        DecryptConfigDataView {
            encryption_scheme: EncryptionSchemeEnumTraits::to_mojom(Self::encryption_scheme(input))
                as i32,
            key_id: Self::key_id(input).to_vec(),
            iv: Self::iv(input).to_vec(),
            subsamples: Self::subsamples(input)
                .iter()
                .map(|entry| SubsampleEntryDataView {
                    clear_bytes: SubsampleEntryStructTraits::clear_bytes(entry),
                    cipher_bytes: SubsampleEntryStructTraits::cipher_bytes(entry),
                })
                .collect(),
            encryption_pattern: Self::encryption_pattern(input).map(|pattern| {
                EncryptionPatternDataView {
                    crypt_byte_block: EncryptionPatternStructTraits::crypt_byte_block(&pattern),
                    skip_byte_block: EncryptionPatternStructTraits::skip_byte_block(&pattern),
                }
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encryption_pattern_round_trips() {
        let input = EncryptionPattern::create(1, 2).expect("valid pattern");
        let data = EncryptionPatternDataView {
            crypt_byte_block: EncryptionPatternStructTraits::crypt_byte_block(&input),
            skip_byte_block: EncryptionPatternStructTraits::skip_byte_block(&input),
        };
        assert_eq!(EncryptionPatternStructTraits::read(&data), Some(input));
    }

    #[test]
    fn invalid_encryption_pattern_is_rejected() {
        let data = EncryptionPatternDataView {
            crypt_byte_block: u32::MAX,
            skip_byte_block: 0,
        };
        // `ValidateEncryptionPatternSize` is on by default, so `Create` refuses
        // a block size above `kMaxPatternSize`, and the read fails.
        assert_eq!(EncryptionPatternStructTraits::read(&data), None);
    }

    #[test]
    fn subsample_entry_round_trips() {
        let data = SubsampleEntryDataView {
            clear_bytes: 22,
            cipher_bytes: 42,
        };
        let output = SubsampleEntryStructTraits::read(&data);
        assert_eq!(SubsampleEntryStructTraits::clear_bytes(&output), 22);
        assert_eq!(SubsampleEntryStructTraits::cipher_bytes(&output), 42);
    }

    #[test]
    fn decrypt_config_round_trips() {
        let pattern = EncryptionPattern::create(1, 2);
        let input = DecryptConfig::new(
            EncryptionScheme::Cbcs,
            b"FAKEKEY",
            &[b'1'; DECRYPTION_KEY_SIZE],
            &[SubsampleEntry::new(1, 3)],
            pattern,
        );
        let data = DecryptConfigStructTraits::to_data_view(&input);
        let output = DecryptConfigStructTraits::read(&data).expect("valid");
        assert_eq!(
            DecryptConfigStructTraits::encryption_scheme(&output),
            EncryptionScheme::Cbcs
        );
        assert_eq!(DecryptConfigStructTraits::key_id(&output), b"FAKEKEY");
        assert_eq!(
            DecryptConfigStructTraits::iv(&output),
            &[b'1'; DECRYPTION_KEY_SIZE]
        );
        assert_eq!(DecryptConfigStructTraits::subsamples(&output).len(), 1);
        assert_eq!(
            DecryptConfigStructTraits::subsamples(&output)[0].clear_bytes,
            1
        );
        assert_eq!(
            DecryptConfigStructTraits::subsamples(&output)[0].cypher_bytes,
            3
        );
        assert_eq!(
            DecryptConfigStructTraits::encryption_pattern(&output),
            pattern
        );
    }

    #[test]
    fn decrypt_config_with_a_bad_field_is_rejected() {
        let good = DecryptConfig::new(
            EncryptionScheme::Cenc,
            b"key",
            &[0; DECRYPTION_KEY_SIZE],
            &[],
            None,
        );
        let base = DecryptConfigStructTraits::to_data_view(&good);

        let bad_scheme = DecryptConfigDataView {
            encryption_scheme: 5,
            ..base.clone()
        };
        assert!(DecryptConfigStructTraits::read(&bad_scheme).is_none());

        let empty_key = DecryptConfigDataView {
            key_id: Vec::new(),
            ..base.clone()
        };
        assert!(DecryptConfigStructTraits::read(&empty_key).is_none());

        let short_iv = DecryptConfigDataView {
            iv: vec![0; DECRYPTION_KEY_SIZE - 1],
            ..base.clone()
        };
        assert!(DecryptConfigStructTraits::read(&short_iv).is_none());

        let pattern_on_cenc = DecryptConfigDataView {
            encryption_pattern: Some(EncryptionPatternDataView {
                crypt_byte_block: 1,
                skip_byte_block: 2,
            }),
            ..base
        };
        assert!(DecryptConfigStructTraits::read(&pattern_on_cenc).is_none());
    }

    #[test]
    fn null_decrypt_config() {
        let mut output = Some(DecryptConfig::new(
            EncryptionScheme::Cenc,
            b"key",
            &[0; DECRYPTION_KEY_SIZE],
            &[],
            None,
        ));
        assert!(!DecryptConfigStructTraits::is_null(&output));
        DecryptConfigStructTraits::set_to_null(&mut output);
        assert!(DecryptConfigStructTraits::is_null(&output));
    }

    #[test]
    fn decrypt_status_mapping() {
        assert_eq!(
            DecryptStatusEnumTraits::to_mojom(DecryptorStatus::NeedMoreData),
            DecryptStatus::Failure
        );
        assert_eq!(
            DecryptStatusEnumTraits::to_mojom(DecryptorStatus::Error),
            DecryptStatus::Failure
        );
        assert_eq!(
            DecryptStatusEnumTraits::from_mojom(DecryptStatus::Failure),
            Some(DecryptorStatus::Error)
        );
        assert_eq!(
            DecryptStatusEnumTraits::from_mojom(DecryptStatus::NoKey),
            Some(DecryptorStatus::NoKey)
        );
    }

    #[test]
    #[should_panic(expected = "unencrypted")]
    fn unencrypted_scheme_cannot_be_sent() {
        EncryptionSchemeEnumTraits::to_mojom(EncryptionScheme::Unencrypted);
    }
}
