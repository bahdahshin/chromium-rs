// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/key_system_info.{h,cc}`.
//!
//! The EME types that the interface uses (`EmeInitDataType`,
//! `EncryptionScheme`, `EmeConfig::Rule`, `SupportedCodecs` and so on) are in
//! files that no crate has yet. They are associated types of
//! [`KeySystemInfo`].

use std::collections::BTreeSet;
use std::rc::Rc;

/// `media::KeySystemInfos`: the key systems, each in its own box. `K` is the
/// implementation, for example `dyn KeySystemInfo<...>`.
pub type KeySystemInfos<K> = Vec<Box<K>>;

/// `media::GetSupportedKeySystemsCB`: receives the `key_systems`, and the
/// set of `pending_key_systems` whose capability checks are still running.
/// A `base::RepeatingCallback` is run many times, so this is an `Rc<dyn Fn>`.
pub type GetSupportedKeySystemsCb<K> = Rc<dyn Fn(KeySystemInfos<K>, BTreeSet<String>)>;

/// `media::KeySystemInfo`: the properties of a registered key system.
///
/// The `key_system` and `requested_robustness` arguments come from web content
/// through Blink, which passes them as UTF-8 strings.
///
/// `SupportedCodecs` must have the value `EME_CODEC_NONE` as its `Default`.
pub trait KeySystemInfo {
    /// `media::EmeInitDataType`.
    type EmeInitDataType: Copy;
    /// `media::EncryptionScheme`.
    type EncryptionScheme: Copy;
    /// `media::EmeConfig::Rule`.
    type EmeConfigRule;
    /// `media::SupportedCodecs`, a `uint32_t` bit set. Its `Default` must be
    /// `EME_CODEC_NONE`, which is 0.
    type SupportedCodecs: Copy + Default;
    /// `media::EmeMediaType`.
    type EmeMediaType: Copy;
    /// `media::EmeFeatureSupport`.
    type EmeFeatureSupport;

    /// Gets the base key system name, e.g. "org.chromium.foo".
    fn get_base_key_system_name(&self) -> String;

    /// Returns whether the `key_system` is supported. Only the base key system
    /// and some of its sub key systems should be supported, e.g. for base key
    /// system name "org.chromium.foo", "org.chromium.foo" and
    /// "org.chromium.foo.bar" could be supported, but "org.chromium.baz" should
    /// NOT be supported.
    fn is_supported_key_system(&self, key_system: &str) -> bool {
        // By default, only support the base key system.
        key_system == self.get_base_key_system_name()
    }

    /// Whether the base key system should be used for all supported key
    /// systems when creating CDMs.
    fn should_use_base_key_system_name(&self) -> bool {
        // By default, use the sub key system names for creating CDMs.
        false
    }

    /// Returns whether `init_data_type` is supported by this key system.
    fn is_supported_init_data_type(&self, init_data_type: Self::EmeInitDataType) -> bool;

    /// Returns the configuration rule for supporting `encryption_scheme`.
    fn get_encryption_scheme_config_rule(
        &self,
        encryption_scheme: Self::EncryptionScheme,
    ) -> Self::EmeConfigRule;

    /// Returns the codecs supported by this key system.
    fn get_supported_codecs(&self) -> Self::SupportedCodecs;

    /// Returns the codecs can be used with the hardware-secure mode of this key
    /// system. The codecs may be supported with any hardware-based robustness
    /// level. Other parts of the code handle reporting appropriate levels of
    /// robustness support for audio and video.
    fn get_supported_hw_secure_codecs(&self) -> Self::SupportedCodecs {
        // EME_CODEC_NONE, by the requirement on SupportedCodecs.
        Self::SupportedCodecs::default()
    }

    /// Returns the configuration rule for supporting a robustness requirement.
    ///
    /// If `hw_secure_requirement` is `Some(true)`, then the key system already
    /// has a HW secure requirement; if `Some(false)`, it already has a
    /// requirement to disallow HW secure; if `None` (the C++ null pointer),
    /// there is no HW secure requirement to apply. This does not imply that
    /// `requested_robustness` should be ignored: both rules must be applied.
    fn get_robustness_config_rule(
        &self,
        key_system: &str,
        media_type: Self::EmeMediaType,
        requested_robustness: &str,
        hw_secure_requirement: Option<bool>,
    ) -> Self::EmeConfigRule;

    /// Returns the support this key system provides for persistent-license
    /// sessions. The returned rule (if supported) assumes the persistence
    /// requirement, which the key system config selector enforces, so it does
    /// not need to specify the persistence requirement explicitly.
    fn get_persistent_license_session_support(&self) -> Self::EmeConfigRule;

    /// Returns the support this key system provides for persistent state.
    fn get_persistent_state_support(&self) -> Self::EmeFeatureSupport;

    /// Returns the support this key system provides for distinctive
    /// identifiers.
    fn get_distinctive_identifier_support(&self) -> Self::EmeFeatureSupport;

    /// Returns whether AesDecryptor can be used for this key system.
    fn use_aes_decryptor(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A key system that supports the base name and nothing else. Its EME
    /// types are plain integers, with 0 as `EME_CODEC_NONE`.
    struct BaseOnly {
        name: String,
    }

    impl KeySystemInfo for BaseOnly {
        type EmeInitDataType = u32;
        type EncryptionScheme = u32;
        type EmeConfigRule = u32;
        type SupportedCodecs = u32;
        type EmeMediaType = u32;
        type EmeFeatureSupport = u32;

        fn get_base_key_system_name(&self) -> String {
            self.name.clone()
        }
        fn is_supported_init_data_type(&self, _init_data_type: u32) -> bool {
            true
        }
        fn get_encryption_scheme_config_rule(&self, _scheme: u32) -> u32 {
            1
        }
        fn get_supported_codecs(&self) -> u32 {
            0x7
        }
        fn get_robustness_config_rule(
            &self,
            _key_system: &str,
            _media_type: u32,
            _requested_robustness: &str,
            _hw_secure_requirement: Option<bool>,
        ) -> u32 {
            2
        }
        fn get_persistent_license_session_support(&self) -> u32 {
            3
        }
        fn get_persistent_state_support(&self) -> u32 {
            4
        }
        fn get_distinctive_identifier_support(&self) -> u32 {
            5
        }
    }

    fn base_only() -> BaseOnly {
        BaseOnly {
            name: "org.chromium.foo".to_string(),
        }
    }

    #[test]
    fn only_base_key_system_is_supported_by_default() {
        let info = base_only();
        assert!(info.is_supported_key_system("org.chromium.foo"));
        assert!(!info.is_supported_key_system("org.chromium.foo.bar"));
        assert!(!info.is_supported_key_system("org.chromium.baz"));
        assert!(!info.is_supported_key_system(""));
    }

    #[test]
    fn defaults_for_flags_and_codecs() {
        let info = base_only();
        assert!(!info.should_use_base_key_system_name());
        assert!(!info.use_aes_decryptor());
        assert_eq!(0, info.get_supported_hw_secure_codecs());
    }

    #[test]
    fn required_methods_are_called() {
        let info = base_only();
        assert_eq!("org.chromium.foo", info.get_base_key_system_name());
        assert!(info.is_supported_init_data_type(0));
        assert_eq!(1, info.get_encryption_scheme_config_rule(0));
        assert_eq!(7, info.get_supported_codecs());
        assert_eq!(2, info.get_robustness_config_rule("k", 0, "", None));
        assert_eq!(3, info.get_persistent_license_session_support());
        assert_eq!(4, info.get_persistent_state_support());
        assert_eq!(5, info.get_distinctive_identifier_support());
    }

    #[test]
    fn key_system_infos_hold_boxed_implementations() {
        let infos: KeySystemInfos<
            dyn KeySystemInfo<
                EmeInitDataType = u32,
                EncryptionScheme = u32,
                EmeConfigRule = u32,
                SupportedCodecs = u32,
                EmeMediaType = u32,
                EmeFeatureSupport = u32,
            >,
        > = vec![Box::new(base_only())];
        assert_eq!(1, infos.len());
        assert!(infos[0].is_supported_key_system("org.chromium.foo"));
    }

    #[test]
    fn callback_is_run_repeatedly_with_both_lists() {
        let calls = Rc::new(std::cell::Cell::new(0));
        let calls_in_cb = Rc::clone(&calls);
        let cb: GetSupportedKeySystemsCb<BaseOnly> = Rc::new(move |systems, pending| {
            calls_in_cb.set(calls_in_cb.get() + 1);
            assert_eq!(1, systems.len());
            assert_eq!(
                vec!["b".to_string()],
                pending.into_iter().collect::<Vec<_>>()
            );
        });
        let pending: BTreeSet<String> = ["b".to_string()].into_iter().collect();
        cb(vec![Box::new(base_only())], pending.clone());
        cb(vec![Box::new(base_only())], pending);
        assert_eq!(2, calls.get());
    }
}
