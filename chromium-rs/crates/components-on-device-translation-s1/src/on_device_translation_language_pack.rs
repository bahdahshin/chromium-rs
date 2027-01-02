// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/on_device_translation/public/language_pack.{h,cc}`.
//!
//! The language pack keys, the configs and their public key hashes, and the
//! names of the packages, directories and preferences.

use std::collections::BTreeSet;

use components_compose_s1::supported_languages::{
    supported_language_pair_from_non_english_supported_language, to_language_code,
    to_supported_language, SupportedLanguage,
};

/// The prefix of the preference names of the language pack components.
const PREF_NAME_PREFIX: &str = "on_device_translation.translate_kit_packages.";
/// The suffix of the preference that holds the path of an installed pack.
const COMPONENT_PATH_PREF_NAME_SUFFIX: &str = "_path";
/// The suffix of the preference that says whether a pack is registered.
const REGISTERED_FLAG_PREF_NAME_SUFFIX: &str = "_registered";

// Currently the translation always goes through English, so the languages
// need to include English in addition to all the keys.
const _: () = assert!(
    SupportedLanguage::MAX_VALUE as usize == LanguagePackKey::MAX_VALUE as usize + 1,
    "Mismatching SupportedLanguage size and LanguagePackKey size"
);

/// `LanguagePackComponentConfig`: the config for a language pack component.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LanguagePackComponentConfig {
    pub language1: SupportedLanguage,
    pub language2: SupportedLanguage,
    pub public_key_sha: [u8; 32],
}

/// `LanguagePackRequirements`: the return type of `GetLanguagePackRequirements`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LanguagePackRequirements {
    pub required_packs: LanguagePackKeySet,
    pub required_not_installed_packs: LanguagePackKeySet,
    pub to_be_registered_packs: LanguagePackKeySet,
}

/// `LanguagePackKey`: the key of a language pack component, in the order of the C++ enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LanguagePackKey {
    EnEs = 0,
    EnJa = 1,
    ArEn = 2,
    BnEn = 3,
    DeEn = 4,
    EnFr = 5,
    EnHi = 6,
    EnIt = 7,
    EnKo = 8,
    EnNl = 9,
    EnPl = 10,
    EnPt = 11,
    EnRu = 12,
    EnTh = 13,
    EnTr = 14,
    EnVi = 15,
    EnZh = 16,
    EnZhHant = 17,
    BgEn = 18,
    CsEn = 19,
    DaEn = 20,
    ElEn = 21,
    EnFi = 22,
    EnHr = 23,
    EnHu = 24,
    EnId = 25,
    EnIw = 26,
    EnLt = 27,
    EnNo = 28,
    EnRo = 29,
    EnSk = 30,
    EnSl = 31,
    EnSv = 32,
    EnUk = 33,
    EnKn = 34,
    EnTa = 35,
    EnTe = 36,
    EnMr = 37,
}

impl LanguagePackKey {
    /// C++ `kMinValue`.
    pub const MIN_VALUE: Self = Self::EnEs;
    /// C++ `kMaxValue`.
    pub const MAX_VALUE: Self = Self::EnMr;

    /// Every key, in the order of the enum.
    pub const ALL: [LanguagePackKey; 38] = [
        LanguagePackKey::EnEs,
        LanguagePackKey::EnJa,
        LanguagePackKey::ArEn,
        LanguagePackKey::BnEn,
        LanguagePackKey::DeEn,
        LanguagePackKey::EnFr,
        LanguagePackKey::EnHi,
        LanguagePackKey::EnIt,
        LanguagePackKey::EnKo,
        LanguagePackKey::EnNl,
        LanguagePackKey::EnPl,
        LanguagePackKey::EnPt,
        LanguagePackKey::EnRu,
        LanguagePackKey::EnTh,
        LanguagePackKey::EnTr,
        LanguagePackKey::EnVi,
        LanguagePackKey::EnZh,
        LanguagePackKey::EnZhHant,
        LanguagePackKey::BgEn,
        LanguagePackKey::CsEn,
        LanguagePackKey::DaEn,
        LanguagePackKey::ElEn,
        LanguagePackKey::EnFi,
        LanguagePackKey::EnHr,
        LanguagePackKey::EnHu,
        LanguagePackKey::EnId,
        LanguagePackKey::EnIw,
        LanguagePackKey::EnLt,
        LanguagePackKey::EnNo,
        LanguagePackKey::EnRo,
        LanguagePackKey::EnSk,
        LanguagePackKey::EnSl,
        LanguagePackKey::EnSv,
        LanguagePackKey::EnUk,
        LanguagePackKey::EnKn,
        LanguagePackKey::EnTa,
        LanguagePackKey::EnTe,
        LanguagePackKey::EnMr,
    ];
}

/// C++ `LanguagePackKeySet` (`base::EnumSet<LanguagePackKey>`), ordered by value.
pub type LanguagePackKeySet = BTreeSet<LanguagePackKey>;

/// The config for the TranslateKit language pack of En and Es.
pub const TRANSLATE_KIT_EN_ES_CONFIG: LanguagePackComponentConfig = LanguagePackComponentConfig {
    language1: SupportedLanguage::En,
    language2: SupportedLanguage::Es,
    public_key_sha: [
        0x63, 0xbd, 0x10, 0x98, 0x4e, 0xaa, 0xc3, 0xbe, 0x3b, 0xe0, 0x87, 0xba, 0x03, 0x5d, 0x7d,
        0x6e, 0x44, 0x7e, 0xaa, 0x02, 0xbb, 0x0c, 0xcc, 0x51, 0xb5, 0x74, 0x5d, 0xb8, 0x3c, 0x04,
        0xe1, 0xbb,
    ],
};

/// The config for the TranslateKit language pack of En and Ja.
pub const TRANSLATE_KIT_EN_JA_CONFIG: LanguagePackComponentConfig = LanguagePackComponentConfig {
    language1: SupportedLanguage::En,
    language2: SupportedLanguage::Ja,
    public_key_sha: [
        0x7d, 0x22, 0x33, 0x74, 0x1c, 0xa8, 0x62, 0x58, 0x77, 0xdc, 0x88, 0x87, 0x2d, 0x0e, 0x6e,
        0x4b, 0xad, 0xbf, 0x37, 0x29, 0x06, 0xff, 0xc7, 0x7b, 0xe4, 0x28, 0x83, 0x2f, 0xee, 0x7d,
        0xd3, 0x72,
    ],
};

/// The config for the TranslateKit language pack of Ar and En.
pub const TRANSLATE_KIT_AR_EN_CONFIG: LanguagePackComponentConfig = LanguagePackComponentConfig {
    language1: SupportedLanguage::Ar,
    language2: SupportedLanguage::En,
    public_key_sha: [
        0xa1, 0xb3, 0x67, 0xf5, 0x5a, 0x8a, 0xfc, 0x1b, 0xa3, 0x13, 0x8c, 0xab, 0xcc, 0x04, 0x0d,
        0xd8, 0x57, 0xc8, 0xbd, 0xc6, 0x1d, 0xfe, 0xa3, 0xfa, 0x6c, 0x5b, 0x90, 0x57, 0x79, 0x03,
        0x74, 0x93,
    ],
};

/// The config for the TranslateKit language pack of Bn and En.
pub const TRANSLATE_KIT_BN_EN_CONFIG: LanguagePackComponentConfig = LanguagePackComponentConfig {
    language1: SupportedLanguage::Bn,
    language2: SupportedLanguage::En,
    public_key_sha: [
        0x62, 0x6f, 0x69, 0x31, 0x9c, 0x78, 0xf3, 0x92, 0x30, 0xcd, 0x8c, 0x6c, 0xe8, 0xff, 0xd7,
        0x60, 0xb9, 0x35, 0xcf, 0x69, 0xb9, 0xc6, 0xae, 0x39, 0x77, 0xa8, 0x59, 0xab, 0x34, 0xe9,
        0xad, 0xaf,
    ],
};

/// The config for the TranslateKit language pack of De and En.
pub const TRANSLATE_KIT_DE_EN_CONFIG: LanguagePackComponentConfig = LanguagePackComponentConfig {
    language1: SupportedLanguage::De,
    language2: SupportedLanguage::En,
    public_key_sha: [
        0xd7, 0x55, 0x73, 0xae, 0x4f, 0x45, 0x74, 0xab, 0xed, 0x8d, 0x31, 0xb9, 0x2a, 0xd5, 0xb5,
        0x89, 0x16, 0x5d, 0x03, 0x0f, 0x18, 0x2c, 0x83, 0xea, 0x21, 0xbd, 0x81, 0x71, 0x91, 0x80,
        0xdb, 0x13,
    ],
};

/// The config for the TranslateKit language pack of En and Fr.
pub const TRANSLATE_KIT_EN_FR_CONFIG: LanguagePackComponentConfig = LanguagePackComponentConfig {
    language1: SupportedLanguage::En,
    language2: SupportedLanguage::Fr,
    public_key_sha: [
        0xe5, 0xa2, 0x55, 0xf1, 0x20, 0x0a, 0xb3, 0x0f, 0xac, 0x84, 0x2f, 0xc4, 0x0e, 0x3b, 0xbb,
        0x09, 0x11, 0x88, 0xed, 0xd0, 0x47, 0x06, 0x80, 0x53, 0x73, 0x1d, 0x96, 0xe4, 0x99, 0x14,
        0x14, 0x45,
    ],
};

/// The config for the TranslateKit language pack of En and Hi.
pub const TRANSLATE_KIT_EN_HI_CONFIG: LanguagePackComponentConfig = LanguagePackComponentConfig {
    language1: SupportedLanguage::En,
    language2: SupportedLanguage::Hi,
    public_key_sha: [
        0xa9, 0x81, 0xd8, 0xbc, 0x0d, 0x1d, 0xdf, 0x28, 0xa4, 0x79, 0x36, 0x36, 0x9b, 0xf5, 0x4e,
        0x1a, 0xcd, 0xa3, 0x4e, 0x8b, 0x0a, 0xac, 0xfe, 0x27, 0x90, 0xb5, 0x4a, 0xc7, 0x2f, 0xc9,
        0xc2, 0xab,
    ],
};

/// The config for the TranslateKit language pack of En and It.
pub const TRANSLATE_KIT_EN_IT_CONFIG: LanguagePackComponentConfig = LanguagePackComponentConfig {
    language1: SupportedLanguage::En,
    language2: SupportedLanguage::It,
    public_key_sha: [
        0xd7, 0xc3, 0x40, 0x59, 0x34, 0x55, 0x61, 0x1e, 0x89, 0x9e, 0x39, 0x37, 0x04, 0xb6, 0x49,
        0x75, 0xce, 0x86, 0xeb, 0xd3, 0xff, 0xd8, 0xd8, 0xf9, 0x9e, 0x37, 0x55, 0xe8, 0x0e, 0xce,
        0x42, 0x3e,
    ],
};

/// The config for the TranslateKit language pack of En and Ko.
pub const TRANSLATE_KIT_EN_KO_CONFIG: LanguagePackComponentConfig = LanguagePackComponentConfig {
    language1: SupportedLanguage::En,
    language2: SupportedLanguage::Ko,
    public_key_sha: [
        0xe2, 0x0c, 0x8f, 0x9e, 0x6d, 0x33, 0x06, 0x3c, 0x6d, 0xdc, 0x1c, 0x9f, 0x8e, 0x57, 0x5b,
        0xc6, 0x27, 0x90, 0xa0, 0x48, 0xea, 0x8e, 0x79, 0x93, 0xbd, 0xf4, 0x9b, 0x94, 0x02, 0x35,
        0xcc, 0x7a,
    ],
};

/// The config for the TranslateKit language pack of En and Nl.
pub const TRANSLATE_KIT_EN_NL_CONFIG: LanguagePackComponentConfig = LanguagePackComponentConfig {
    language1: SupportedLanguage::En,
    language2: SupportedLanguage::Nl,
    public_key_sha: [
        0x7d, 0xb7, 0x14, 0x60, 0x47, 0xda, 0xd9, 0xaa, 0x5d, 0xeb, 0xbf, 0x6d, 0x48, 0x51, 0x54,
        0x26, 0x12, 0x36, 0x9e, 0x12, 0x45, 0x31, 0xf0, 0x38, 0xf0, 0x70, 0x41, 0xb0, 0x90, 0xc3,
        0x89, 0x6b,
    ],
};

/// The config for the TranslateKit language pack of En and Pl.
pub const TRANSLATE_KIT_EN_PL_CONFIG: LanguagePackComponentConfig = LanguagePackComponentConfig {
    language1: SupportedLanguage::En,
    language2: SupportedLanguage::Pl,
    public_key_sha: [
        0x10, 0x03, 0x30, 0xeb, 0xe4, 0x8f, 0x45, 0xf3, 0xac, 0x73, 0x17, 0x8c, 0x9b, 0x27, 0x43,
        0x81, 0x26, 0x16, 0xdd, 0x2c, 0xf3, 0x76, 0x76, 0xb0, 0xb8, 0xf8, 0xa1, 0x6b, 0x61, 0xb9,
        0x71, 0x91,
    ],
};

/// The config for the TranslateKit language pack of En and Pt.
pub const TRANSLATE_KIT_EN_PT_CONFIG: LanguagePackComponentConfig = LanguagePackComponentConfig {
    language1: SupportedLanguage::En,
    language2: SupportedLanguage::Pt,
    public_key_sha: [
        0xcd, 0x31, 0x4d, 0x32, 0x6e, 0x09, 0xe9, 0x16, 0xca, 0x04, 0x4b, 0xc9, 0x9b, 0x76, 0x77,
        0xc2, 0xb0, 0x4a, 0xa9, 0xa9, 0x07, 0x14, 0x79, 0x30, 0xbd, 0xd1, 0xe3, 0xa9, 0x38, 0x73,
        0xd9, 0xee,
    ],
};

/// The config for the TranslateKit language pack of En and Ru.
pub const TRANSLATE_KIT_EN_RU_CONFIG: LanguagePackComponentConfig = LanguagePackComponentConfig {
    language1: SupportedLanguage::En,
    language2: SupportedLanguage::Ru,
    public_key_sha: [
        0x31, 0xe6, 0xdd, 0x3f, 0x9d, 0x86, 0xd1, 0x3d, 0xbe, 0xa8, 0xfb, 0x9d, 0x93, 0x12, 0xd5,
        0xc2, 0x9c, 0x6d, 0x49, 0x81, 0xe7, 0x4e, 0x56, 0x42, 0xba, 0x2c, 0x44, 0x62, 0x58, 0xa2,
        0x33, 0xc3,
    ],
};

/// The config for the TranslateKit language pack of En and Th.
pub const TRANSLATE_KIT_EN_TH_CONFIG: LanguagePackComponentConfig = LanguagePackComponentConfig {
    language1: SupportedLanguage::En,
    language2: SupportedLanguage::Th,
    public_key_sha: [
        0x73, 0xab, 0x92, 0x29, 0x91, 0xea, 0x31, 0x87, 0x4e, 0x06, 0xb5, 0x65, 0x64, 0x7c, 0x98,
        0x28, 0x34, 0x38, 0x53, 0x58, 0x61, 0x49, 0xa7, 0xfa, 0xa1, 0x63, 0xa5, 0x8b, 0x3c, 0x97,
        0x4e, 0xe2,
    ],
};

/// The config for the TranslateKit language pack of En and Tr.
pub const TRANSLATE_KIT_EN_TR_CONFIG: LanguagePackComponentConfig = LanguagePackComponentConfig {
    language1: SupportedLanguage::En,
    language2: SupportedLanguage::Tr,
    public_key_sha: [
        0xc5, 0x75, 0x1d, 0x50, 0x3e, 0x87, 0xaf, 0xad, 0x2b, 0xa1, 0x1e, 0x41, 0x04, 0x84, 0x77,
        0xae, 0xb1, 0x56, 0x82, 0xc2, 0x61, 0xa9, 0xa5, 0x5d, 0x60, 0x36, 0x57, 0xff, 0xb7, 0x2b,
        0xd8, 0x6e,
    ],
};

/// The config for the TranslateKit language pack of En and Vi.
pub const TRANSLATE_KIT_EN_VI_CONFIG: LanguagePackComponentConfig = LanguagePackComponentConfig {
    language1: SupportedLanguage::En,
    language2: SupportedLanguage::Vi,
    public_key_sha: [
        0xb3, 0xff, 0x8e, 0xa7, 0x44, 0x40, 0xce, 0xc4, 0xa0, 0x4c, 0xcb, 0xa8, 0xc7, 0x92, 0xf2,
        0x05, 0x42, 0x34, 0xf7, 0x35, 0x18, 0x15, 0x37, 0x1d, 0x66, 0x09, 0x36, 0x18, 0xe4, 0xd4,
        0x39, 0x33,
    ],
};

/// The config for the TranslateKit language pack of En and Zh.
pub const TRANSLATE_KIT_EN_ZH_CONFIG: LanguagePackComponentConfig = LanguagePackComponentConfig {
    language1: SupportedLanguage::En,
    language2: SupportedLanguage::Zh,
    public_key_sha: [
        0x1e, 0x44, 0x3e, 0x1c, 0x99, 0x33, 0x56, 0xd2, 0x5d, 0xcd, 0x47, 0x24, 0xc9, 0x15, 0xf5,
        0x1a, 0xa4, 0xfa, 0x2b, 0xc1, 0x84, 0xb7, 0x63, 0xb5, 0x1f, 0x9c, 0x1e, 0xe3, 0x9d, 0x7e,
        0x55, 0xc5,
    ],
};

/// The config for the TranslateKit language pack of En and ZhHant.
pub const TRANSLATE_KIT_EN_ZH_HANT_CONFIG: LanguagePackComponentConfig =
    LanguagePackComponentConfig {
        language1: SupportedLanguage::En,
        language2: SupportedLanguage::ZhHant,
        public_key_sha: [
            0xe8, 0x50, 0xdf, 0x7d, 0x99, 0xef, 0x90, 0x2e, 0xf0, 0x4d, 0xa5, 0x6c, 0xc8, 0xb9,
            0x40, 0x4b, 0xc3, 0x18, 0x64, 0x25, 0x95, 0x20, 0xdd, 0x4a, 0xcb, 0x70, 0x7e, 0x63,
            0xcf, 0xaa, 0x5f, 0x3b,
        ],
    };

/// The config for the TranslateKit language pack of Bg and En.
pub const TRANSLATE_KIT_BG_EN_CONFIG: LanguagePackComponentConfig = LanguagePackComponentConfig {
    language1: SupportedLanguage::Bg,
    language2: SupportedLanguage::En,
    public_key_sha: [
        0x6c, 0xdf, 0x57, 0x5f, 0x99, 0x8e, 0x24, 0xb1, 0x99, 0x9f, 0xc8, 0x99, 0xe5, 0xd0, 0xd9,
        0xec, 0xba, 0xc2, 0x52, 0x9e, 0x33, 0x02, 0xd0, 0x3a, 0x69, 0xea, 0x47, 0xd1, 0xf5, 0xc7,
        0xc3, 0xe5,
    ],
};

/// The config for the TranslateKit language pack of Cs and En.
pub const TRANSLATE_KIT_CS_EN_CONFIG: LanguagePackComponentConfig = LanguagePackComponentConfig {
    language1: SupportedLanguage::Cs,
    language2: SupportedLanguage::En,
    public_key_sha: [
        0xb1, 0xc4, 0xea, 0x3f, 0xb5, 0xcf, 0xba, 0x79, 0x30, 0xed, 0xac, 0x26, 0x86, 0xb4, 0xe4,
        0xba, 0x7a, 0xe6, 0x49, 0x10, 0xa4, 0xf3, 0x5c, 0x03, 0x6e, 0x83, 0x9a, 0xfd, 0xea, 0xbb,
        0x82, 0x65,
    ],
};

/// The config for the TranslateKit language pack of Da and En.
pub const TRANSLATE_KIT_DA_EN_CONFIG: LanguagePackComponentConfig = LanguagePackComponentConfig {
    language1: SupportedLanguage::Da,
    language2: SupportedLanguage::En,
    public_key_sha: [
        0x03, 0xed, 0xf8, 0x44, 0x84, 0xaa, 0x9e, 0x13, 0xd2, 0x2f, 0xe6, 0xfb, 0x6d, 0x22, 0x0b,
        0xa0, 0x9b, 0x6a, 0x3e, 0x8f, 0x2e, 0x89, 0x88, 0x07, 0xcd, 0x7d, 0x6b, 0x7d, 0x38, 0x89,
        0xe7, 0x7d,
    ],
};

/// The config for the TranslateKit language pack of El and En.
pub const TRANSLATE_KIT_EL_EN_CONFIG: LanguagePackComponentConfig = LanguagePackComponentConfig {
    language1: SupportedLanguage::El,
    language2: SupportedLanguage::En,
    public_key_sha: [
        0x29, 0xa0, 0x99, 0xad, 0x64, 0x3f, 0x23, 0x88, 0x90, 0x0c, 0xa9, 0x7b, 0x6c, 0x32, 0x6a,
        0x75, 0x46, 0x03, 0x1a, 0xd5, 0xb7, 0xeb, 0x89, 0x99, 0x28, 0xf6, 0x46, 0x39, 0x5f, 0x88,
        0x61, 0xed,
    ],
};

/// The config for the TranslateKit language pack of En and Fi.
pub const TRANSLATE_KIT_EN_FI_CONFIG: LanguagePackComponentConfig = LanguagePackComponentConfig {
    language1: SupportedLanguage::En,
    language2: SupportedLanguage::Fi,
    public_key_sha: [
        0x92, 0xb7, 0xbb, 0xb7, 0xc7, 0xad, 0x82, 0x5b, 0x94, 0xfd, 0xba, 0x43, 0x51, 0x59, 0x01,
        0xcf, 0xff, 0x81, 0x92, 0xc8, 0x4a, 0xfe, 0x17, 0x04, 0x48, 0x35, 0xc7, 0x93, 0x77, 0x0a,
        0x81, 0x85,
    ],
};

/// The config for the TranslateKit language pack of En and Hr.
pub const TRANSLATE_KIT_EN_HR_CONFIG: LanguagePackComponentConfig = LanguagePackComponentConfig {
    language1: SupportedLanguage::En,
    language2: SupportedLanguage::Hr,
    public_key_sha: [
        0x6a, 0x1a, 0x78, 0x89, 0x45, 0x2b, 0x32, 0xf1, 0xe6, 0x23, 0x26, 0x9e, 0x84, 0x70, 0x53,
        0x53, 0xc0, 0x51, 0xa2, 0xa9, 0xb2, 0x4f, 0xe5, 0x47, 0x3c, 0x55, 0x03, 0xed, 0x63, 0x21,
        0x17, 0xdb,
    ],
};

/// The config for the TranslateKit language pack of En and Hu.
pub const TRANSLATE_KIT_EN_HU_CONFIG: LanguagePackComponentConfig = LanguagePackComponentConfig {
    language1: SupportedLanguage::En,
    language2: SupportedLanguage::Hu,
    public_key_sha: [
        0xf4, 0xee, 0xf9, 0x6f, 0x3c, 0x96, 0x24, 0xc3, 0x6e, 0xbf, 0x68, 0xdc, 0x6f, 0xf1, 0x0d,
        0x58, 0x1a, 0xf4, 0x78, 0xd4, 0x0e, 0x9e, 0x55, 0x35, 0x75, 0x7d, 0xb4, 0x55, 0x9e, 0x3e,
        0xc9, 0x24,
    ],
};

/// The config for the TranslateKit language pack of En and Id.
pub const TRANSLATE_KIT_EN_ID_CONFIG: LanguagePackComponentConfig = LanguagePackComponentConfig {
    language1: SupportedLanguage::En,
    language2: SupportedLanguage::Id,
    public_key_sha: [
        0xa1, 0x07, 0xf5, 0x27, 0xbd, 0x5a, 0x87, 0x1f, 0xd3, 0x4e, 0x44, 0x35, 0x97, 0x41, 0xc6,
        0x58, 0xd7, 0x29, 0x25, 0x33, 0x52, 0x25, 0x72, 0x3a, 0x47, 0x85, 0x8c, 0x1d, 0x88, 0x40,
        0x1d, 0x1d,
    ],
};

/// The config for the TranslateKit language pack of En and Iw.
pub const TRANSLATE_KIT_EN_IW_CONFIG: LanguagePackComponentConfig = LanguagePackComponentConfig {
    language1: SupportedLanguage::En,
    language2: SupportedLanguage::Iw,
    public_key_sha: [
        0x31, 0x28, 0xaf, 0x49, 0xe0, 0x6e, 0x38, 0xc8, 0x21, 0xf7, 0x06, 0xd9, 0xad, 0x51, 0x21,
        0x03, 0x8c, 0xbd, 0x0c, 0x8f, 0x7d, 0x51, 0xb5, 0x3b, 0x40, 0x33, 0x8e, 0x09, 0x5d, 0x78,
        0x6f, 0x3c,
    ],
};

/// The config for the TranslateKit language pack of En and Lt.
pub const TRANSLATE_KIT_EN_LT_CONFIG: LanguagePackComponentConfig = LanguagePackComponentConfig {
    language1: SupportedLanguage::En,
    language2: SupportedLanguage::Lt,
    public_key_sha: [
        0xe3, 0x60, 0xdd, 0x89, 0xe4, 0x3e, 0x7a, 0x2a, 0x63, 0xc6, 0xdc, 0x79, 0x4d, 0x67, 0x76,
        0x7f, 0x98, 0xbc, 0xdd, 0x6c, 0xf4, 0x30, 0x33, 0x8e, 0xef, 0x82, 0x05, 0x97, 0x12, 0xcc,
        0xa5, 0xfa,
    ],
};

/// The config for the TranslateKit language pack of En and No.
pub const TRANSLATE_KIT_EN_NO_CONFIG: LanguagePackComponentConfig = LanguagePackComponentConfig {
    language1: SupportedLanguage::En,
    language2: SupportedLanguage::No,
    public_key_sha: [
        0xc7, 0xce, 0xeb, 0x48, 0x16, 0x9e, 0x4e, 0x88, 0xf9, 0xfe, 0x15, 0x1f, 0x67, 0x92, 0x1d,
        0x72, 0x34, 0x9c, 0x02, 0xfa, 0xfd, 0x24, 0x6c, 0x6f, 0xa6, 0x99, 0x90, 0xf1, 0xfa, 0x5a,
        0x99, 0xa0,
    ],
};

/// The config for the TranslateKit language pack of En and Ro.
pub const TRANSLATE_KIT_EN_RO_CONFIG: LanguagePackComponentConfig = LanguagePackComponentConfig {
    language1: SupportedLanguage::En,
    language2: SupportedLanguage::Ro,
    public_key_sha: [
        0x0a, 0x2f, 0xeb, 0x3c, 0xac, 0xf3, 0x64, 0xbf, 0x50, 0x2f, 0x9c, 0xff, 0xc7, 0x17, 0x81,
        0x0c, 0xf8, 0x47, 0xf5, 0x7a, 0xa5, 0x2b, 0xb2, 0x7a, 0x47, 0x24, 0x37, 0x15, 0xcc, 0x7f,
        0x03, 0xa7,
    ],
};

/// The config for the TranslateKit language pack of En and Sk.
pub const TRANSLATE_KIT_EN_SK_CONFIG: LanguagePackComponentConfig = LanguagePackComponentConfig {
    language1: SupportedLanguage::En,
    language2: SupportedLanguage::Sk,
    public_key_sha: [
        0xf4, 0xe9, 0x21, 0x11, 0x45, 0xae, 0x0a, 0x0c, 0xf6, 0x1f, 0x7c, 0x6a, 0x72, 0xe9, 0x7b,
        0x6f, 0xf5, 0x9a, 0x87, 0xda, 0x85, 0x0f, 0xea, 0x46, 0x25, 0xa5, 0x65, 0xfa, 0xdf, 0xd6,
        0xf5, 0x9d,
    ],
};

/// The config for the TranslateKit language pack of En and Sl.
pub const TRANSLATE_KIT_EN_SL_CONFIG: LanguagePackComponentConfig = LanguagePackComponentConfig {
    language1: SupportedLanguage::En,
    language2: SupportedLanguage::Sl,
    public_key_sha: [
        0xe1, 0x5f, 0xa1, 0xfb, 0x33, 0xbb, 0x42, 0xe5, 0x02, 0x81, 0x68, 0x0c, 0xf0, 0xc7, 0xcd,
        0xef, 0xfa, 0x09, 0x1f, 0xd9, 0x61, 0xf3, 0x4f, 0x55, 0x50, 0x6a, 0x71, 0x6b, 0xe0, 0xbe,
        0x65, 0xed,
    ],
};

/// The config for the TranslateKit language pack of En and Sv.
pub const TRANSLATE_KIT_EN_SV_CONFIG: LanguagePackComponentConfig = LanguagePackComponentConfig {
    language1: SupportedLanguage::En,
    language2: SupportedLanguage::Sv,
    public_key_sha: [
        0xf7, 0xff, 0xca, 0x43, 0xfb, 0x2e, 0xcd, 0x44, 0xdf, 0xb7, 0xc2, 0xa6, 0x8a, 0x66, 0x68,
        0x3e, 0xb1, 0x3b, 0x10, 0xd2, 0x7a, 0xc4, 0xc7, 0xf9, 0xdd, 0xc4, 0x87, 0xed, 0xf9, 0x22,
        0x0a, 0x6b,
    ],
};

/// The config for the TranslateKit language pack of En and Uk.
pub const TRANSLATE_KIT_EN_UK_CONFIG: LanguagePackComponentConfig = LanguagePackComponentConfig {
    language1: SupportedLanguage::En,
    language2: SupportedLanguage::Uk,
    public_key_sha: [
        0xe0, 0x84, 0x14, 0x12, 0x2b, 0xce, 0xb0, 0xbc, 0x6a, 0x3c, 0xc2, 0x07, 0x60, 0x82, 0x63,
        0x14, 0xa3, 0x39, 0x69, 0x87, 0x82, 0x86, 0x10, 0xd3, 0x55, 0x54, 0x50, 0x94, 0x01, 0xec,
        0xc5, 0xe3,
    ],
};

/// The config for the TranslateKit language pack of En and Kn.
pub const TRANSLATE_KIT_EN_KN_CONFIG: LanguagePackComponentConfig = LanguagePackComponentConfig {
    language1: SupportedLanguage::En,
    language2: SupportedLanguage::Kn,
    public_key_sha: [
        0x5c, 0x9d, 0x42, 0x31, 0xca, 0xf4, 0x97, 0x21, 0xf8, 0xbc, 0x77, 0x54, 0x88, 0x43, 0x65,
        0xf3, 0xa3, 0x8e, 0x84, 0x72, 0x60, 0xc6, 0x12, 0x54, 0x9b, 0x49, 0xc8, 0xef, 0xa4, 0xae,
        0x16, 0x79,
    ],
};

/// The config for the TranslateKit language pack of En and Ta.
pub const TRANSLATE_KIT_EN_TA_CONFIG: LanguagePackComponentConfig = LanguagePackComponentConfig {
    language1: SupportedLanguage::En,
    language2: SupportedLanguage::Ta,
    public_key_sha: [
        0xab, 0xf0, 0x56, 0xfa, 0x09, 0xfe, 0x6f, 0x40, 0x30, 0xe7, 0x05, 0xf1, 0x50, 0x6e, 0x3e,
        0x6c, 0xc1, 0xdd, 0x3c, 0xc0, 0x41, 0x49, 0x14, 0xe4, 0xc2, 0xd5, 0xf6, 0xbd, 0xcd, 0x9c,
        0xc4, 0x5d,
    ],
};

/// The config for the TranslateKit language pack of En and Te.
pub const TRANSLATE_KIT_EN_TE_CONFIG: LanguagePackComponentConfig = LanguagePackComponentConfig {
    language1: SupportedLanguage::En,
    language2: SupportedLanguage::Te,
    public_key_sha: [
        0xc7, 0x1c, 0x20, 0x31, 0x2a, 0x3f, 0xe8, 0x66, 0xb8, 0x2a, 0x7e, 0x77, 0x35, 0xc5, 0xf7,
        0x0a, 0x0f, 0x4f, 0x47, 0x69, 0x1a, 0x83, 0xf7, 0xca, 0x73, 0x0d, 0x8b, 0x86, 0xd8, 0x12,
        0xf0, 0x39,
    ],
};

/// The config for the TranslateKit language pack of En and Mr.
pub const TRANSLATE_KIT_EN_MR_CONFIG: LanguagePackComponentConfig = LanguagePackComponentConfig {
    language1: SupportedLanguage::En,
    language2: SupportedLanguage::Mr,
    public_key_sha: [
        0x5e, 0x81, 0xf0, 0xcf, 0x35, 0xbc, 0x9b, 0x58, 0x07, 0xf9, 0x4c, 0x25, 0x00, 0x24, 0x88,
        0x45, 0xff, 0x41, 0x3a, 0xd6, 0xd3, 0xb6, 0xbe, 0x40, 0x9d, 0x2e, 0xe3, 0xde, 0x5e, 0x42,
        0x00, 0x02,
    ],
};

/// `GetLanguagePackComponentConfig`: the config of a language pack key.
pub fn get_language_pack_component_config(
    key: LanguagePackKey,
) -> &'static LanguagePackComponentConfig {
    match key {
        LanguagePackKey::EnEs => &TRANSLATE_KIT_EN_ES_CONFIG,
        LanguagePackKey::EnJa => &TRANSLATE_KIT_EN_JA_CONFIG,
        LanguagePackKey::ArEn => &TRANSLATE_KIT_AR_EN_CONFIG,
        LanguagePackKey::BnEn => &TRANSLATE_KIT_BN_EN_CONFIG,
        LanguagePackKey::DeEn => &TRANSLATE_KIT_DE_EN_CONFIG,
        LanguagePackKey::EnFr => &TRANSLATE_KIT_EN_FR_CONFIG,
        LanguagePackKey::EnHi => &TRANSLATE_KIT_EN_HI_CONFIG,
        LanguagePackKey::EnIt => &TRANSLATE_KIT_EN_IT_CONFIG,
        LanguagePackKey::EnKo => &TRANSLATE_KIT_EN_KO_CONFIG,
        LanguagePackKey::EnNl => &TRANSLATE_KIT_EN_NL_CONFIG,
        LanguagePackKey::EnPl => &TRANSLATE_KIT_EN_PL_CONFIG,
        LanguagePackKey::EnPt => &TRANSLATE_KIT_EN_PT_CONFIG,
        LanguagePackKey::EnRu => &TRANSLATE_KIT_EN_RU_CONFIG,
        LanguagePackKey::EnTh => &TRANSLATE_KIT_EN_TH_CONFIG,
        LanguagePackKey::EnTr => &TRANSLATE_KIT_EN_TR_CONFIG,
        LanguagePackKey::EnVi => &TRANSLATE_KIT_EN_VI_CONFIG,
        LanguagePackKey::EnZh => &TRANSLATE_KIT_EN_ZH_CONFIG,
        LanguagePackKey::EnZhHant => &TRANSLATE_KIT_EN_ZH_HANT_CONFIG,
        LanguagePackKey::BgEn => &TRANSLATE_KIT_BG_EN_CONFIG,
        LanguagePackKey::CsEn => &TRANSLATE_KIT_CS_EN_CONFIG,
        LanguagePackKey::DaEn => &TRANSLATE_KIT_DA_EN_CONFIG,
        LanguagePackKey::ElEn => &TRANSLATE_KIT_EL_EN_CONFIG,
        LanguagePackKey::EnFi => &TRANSLATE_KIT_EN_FI_CONFIG,
        LanguagePackKey::EnHr => &TRANSLATE_KIT_EN_HR_CONFIG,
        LanguagePackKey::EnHu => &TRANSLATE_KIT_EN_HU_CONFIG,
        LanguagePackKey::EnId => &TRANSLATE_KIT_EN_ID_CONFIG,
        LanguagePackKey::EnIw => &TRANSLATE_KIT_EN_IW_CONFIG,
        LanguagePackKey::EnLt => &TRANSLATE_KIT_EN_LT_CONFIG,
        LanguagePackKey::EnNo => &TRANSLATE_KIT_EN_NO_CONFIG,
        LanguagePackKey::EnRo => &TRANSLATE_KIT_EN_RO_CONFIG,
        LanguagePackKey::EnSk => &TRANSLATE_KIT_EN_SK_CONFIG,
        LanguagePackKey::EnSl => &TRANSLATE_KIT_EN_SL_CONFIG,
        LanguagePackKey::EnSv => &TRANSLATE_KIT_EN_SV_CONFIG,
        LanguagePackKey::EnUk => &TRANSLATE_KIT_EN_UK_CONFIG,
        LanguagePackKey::EnKn => &TRANSLATE_KIT_EN_KN_CONFIG,
        LanguagePackKey::EnTa => &TRANSLATE_KIT_EN_TA_CONFIG,
        LanguagePackKey::EnTe => &TRANSLATE_KIT_EN_TE_CONFIG,
        LanguagePackKey::EnMr => &TRANSLATE_KIT_EN_MR_CONFIG,
    }
}

/// `NonEnglishSupportedLanguageFromLanguagePackKey`: the language of the pair that is not English.
pub fn non_english_supported_language_from_language_pack_key(
    key: LanguagePackKey,
) -> SupportedLanguage {
    match key {
        LanguagePackKey::EnEs => SupportedLanguage::Es,
        LanguagePackKey::EnJa => SupportedLanguage::Ja,
        LanguagePackKey::ArEn => SupportedLanguage::Ar,
        LanguagePackKey::BnEn => SupportedLanguage::Bn,
        LanguagePackKey::DeEn => SupportedLanguage::De,
        LanguagePackKey::EnFr => SupportedLanguage::Fr,
        LanguagePackKey::EnHi => SupportedLanguage::Hi,
        LanguagePackKey::EnIt => SupportedLanguage::It,
        LanguagePackKey::EnKo => SupportedLanguage::Ko,
        LanguagePackKey::EnNl => SupportedLanguage::Nl,
        LanguagePackKey::EnPl => SupportedLanguage::Pl,
        LanguagePackKey::EnPt => SupportedLanguage::Pt,
        LanguagePackKey::EnRu => SupportedLanguage::Ru,
        LanguagePackKey::EnTh => SupportedLanguage::Th,
        LanguagePackKey::EnTr => SupportedLanguage::Tr,
        LanguagePackKey::EnVi => SupportedLanguage::Vi,
        LanguagePackKey::EnZh => SupportedLanguage::Zh,
        LanguagePackKey::EnZhHant => SupportedLanguage::ZhHant,
        LanguagePackKey::BgEn => SupportedLanguage::Bg,
        LanguagePackKey::CsEn => SupportedLanguage::Cs,
        LanguagePackKey::DaEn => SupportedLanguage::Da,
        LanguagePackKey::ElEn => SupportedLanguage::El,
        LanguagePackKey::EnFi => SupportedLanguage::Fi,
        LanguagePackKey::EnHr => SupportedLanguage::Hr,
        LanguagePackKey::EnHu => SupportedLanguage::Hu,
        LanguagePackKey::EnId => SupportedLanguage::Id,
        LanguagePackKey::EnIw => SupportedLanguage::Iw,
        LanguagePackKey::EnLt => SupportedLanguage::Lt,
        LanguagePackKey::EnNo => SupportedLanguage::No,
        LanguagePackKey::EnRo => SupportedLanguage::Ro,
        LanguagePackKey::EnSk => SupportedLanguage::Sk,
        LanguagePackKey::EnSl => SupportedLanguage::Sl,
        LanguagePackKey::EnSv => SupportedLanguage::Sv,
        LanguagePackKey::EnUk => SupportedLanguage::Uk,
        LanguagePackKey::EnKn => SupportedLanguage::Kn,
        LanguagePackKey::EnTa => SupportedLanguage::Ta,
        LanguagePackKey::EnTe => SupportedLanguage::Te,
        LanguagePackKey::EnMr => SupportedLanguage::Mr,
    }
}

/// `LanguagePackKeyFromNonEnglishSupportedLanguage`: the key of a language that is not English.
///
/// # Panics
///
/// Panics if `supported_language` is `En`: the C++ code checks that it is not.
pub fn language_pack_key_from_non_english_supported_language(
    supported_language: SupportedLanguage,
) -> LanguagePackKey {
    match supported_language {
        SupportedLanguage::En => panic!("the language must not be English"),
        SupportedLanguage::Es => LanguagePackKey::EnEs,
        SupportedLanguage::Ja => LanguagePackKey::EnJa,
        SupportedLanguage::Ar => LanguagePackKey::ArEn,
        SupportedLanguage::Bn => LanguagePackKey::BnEn,
        SupportedLanguage::De => LanguagePackKey::DeEn,
        SupportedLanguage::Fr => LanguagePackKey::EnFr,
        SupportedLanguage::Hi => LanguagePackKey::EnHi,
        SupportedLanguage::It => LanguagePackKey::EnIt,
        SupportedLanguage::Ko => LanguagePackKey::EnKo,
        SupportedLanguage::Nl => LanguagePackKey::EnNl,
        SupportedLanguage::Pl => LanguagePackKey::EnPl,
        SupportedLanguage::Pt => LanguagePackKey::EnPt,
        SupportedLanguage::Ru => LanguagePackKey::EnRu,
        SupportedLanguage::Th => LanguagePackKey::EnTh,
        SupportedLanguage::Tr => LanguagePackKey::EnTr,
        SupportedLanguage::Vi => LanguagePackKey::EnVi,
        SupportedLanguage::Zh => LanguagePackKey::EnZh,
        SupportedLanguage::ZhHant => LanguagePackKey::EnZhHant,
        SupportedLanguage::Bg => LanguagePackKey::BgEn,
        SupportedLanguage::Cs => LanguagePackKey::CsEn,
        SupportedLanguage::Da => LanguagePackKey::DaEn,
        SupportedLanguage::El => LanguagePackKey::ElEn,
        SupportedLanguage::Fi => LanguagePackKey::EnFi,
        SupportedLanguage::Hr => LanguagePackKey::EnHr,
        SupportedLanguage::Hu => LanguagePackKey::EnHu,
        SupportedLanguage::Id => LanguagePackKey::EnId,
        SupportedLanguage::Iw => LanguagePackKey::EnIw,
        SupportedLanguage::Lt => LanguagePackKey::EnLt,
        SupportedLanguage::No => LanguagePackKey::EnNo,
        SupportedLanguage::Ro => LanguagePackKey::EnRo,
        SupportedLanguage::Sk => LanguagePackKey::EnSk,
        SupportedLanguage::Sl => LanguagePackKey::EnSl,
        SupportedLanguage::Sv => LanguagePackKey::EnSv,
        SupportedLanguage::Uk => LanguagePackKey::EnUk,
        SupportedLanguage::Kn => LanguagePackKey::EnKn,
        SupportedLanguage::Ta => LanguagePackKey::EnTa,
        SupportedLanguage::Te => LanguagePackKey::EnTe,
        SupportedLanguage::Mr => LanguagePackKey::EnMr,
    }
}

#[cfg(test)]
mod generated_tables {
    use super::*;

    pub const TO_LANGUAGE_CODE: &[(SupportedLanguage, &str)] = &[
        (SupportedLanguage::En, "en"),
        (SupportedLanguage::Es, "es"),
        (SupportedLanguage::Ja, "ja"),
        (SupportedLanguage::Ar, "ar"),
        (SupportedLanguage::Bn, "bn"),
        (SupportedLanguage::De, "de"),
        (SupportedLanguage::Fr, "fr"),
        (SupportedLanguage::Hi, "hi"),
        (SupportedLanguage::It, "it"),
        (SupportedLanguage::Ko, "ko"),
        (SupportedLanguage::Nl, "nl"),
        (SupportedLanguage::Pl, "pl"),
        (SupportedLanguage::Pt, "pt"),
        (SupportedLanguage::Ru, "ru"),
        (SupportedLanguage::Th, "th"),
        (SupportedLanguage::Tr, "tr"),
        (SupportedLanguage::Vi, "vi"),
        (SupportedLanguage::Zh, "zh"),
        (SupportedLanguage::ZhHant, "zh-Hant"),
        (SupportedLanguage::Bg, "bg"),
        (SupportedLanguage::Cs, "cs"),
        (SupportedLanguage::Da, "da"),
        (SupportedLanguage::El, "el"),
        (SupportedLanguage::Fi, "fi"),
        (SupportedLanguage::Hr, "hr"),
        (SupportedLanguage::Hu, "hu"),
        (SupportedLanguage::Id, "id"),
        (SupportedLanguage::Iw, "iw"),
        (SupportedLanguage::Lt, "lt"),
        (SupportedLanguage::No, "no"),
        (SupportedLanguage::Ro, "ro"),
        (SupportedLanguage::Sk, "sk"),
        (SupportedLanguage::Sl, "sl"),
        (SupportedLanguage::Sv, "sv"),
        (SupportedLanguage::Uk, "uk"),
        (SupportedLanguage::Kn, "kn"),
        (SupportedLanguage::Ta, "ta"),
        (SupportedLanguage::Te, "te"),
        (SupportedLanguage::Mr, "mr"),
    ];

    pub const TO_SUPPORTED_LANGUAGE: &[(&str, SupportedLanguage)] = &[
        ("en", SupportedLanguage::En),
        ("es", SupportedLanguage::Es),
        ("ja", SupportedLanguage::Ja),
        ("es", SupportedLanguage::Es),
        ("ja", SupportedLanguage::Ja),
        ("ar", SupportedLanguage::Ar),
        ("bn", SupportedLanguage::Bn),
        ("de", SupportedLanguage::De),
        ("fr", SupportedLanguage::Fr),
        ("hi", SupportedLanguage::Hi),
        ("it", SupportedLanguage::It),
        ("ko", SupportedLanguage::Ko),
        ("nl", SupportedLanguage::Nl),
        ("pl", SupportedLanguage::Pl),
        ("pt", SupportedLanguage::Pt),
        ("ru", SupportedLanguage::Ru),
        ("th", SupportedLanguage::Th),
        ("tr", SupportedLanguage::Tr),
        ("vi", SupportedLanguage::Vi),
        ("zh", SupportedLanguage::Zh),
        ("zh-Hant", SupportedLanguage::ZhHant),
    ];

    /// (key, first language, second language), from the C++ tests.
    pub const CONFIG_LANGUAGES: &[(LanguagePackKey, SupportedLanguage, SupportedLanguage)] = &[
        (
            LanguagePackKey::EnEs,
            SupportedLanguage::En,
            SupportedLanguage::Es,
        ),
        (
            LanguagePackKey::EnJa,
            SupportedLanguage::En,
            SupportedLanguage::Ja,
        ),
        (
            LanguagePackKey::ArEn,
            SupportedLanguage::Ar,
            SupportedLanguage::En,
        ),
        (
            LanguagePackKey::BnEn,
            SupportedLanguage::Bn,
            SupportedLanguage::En,
        ),
        (
            LanguagePackKey::DeEn,
            SupportedLanguage::De,
            SupportedLanguage::En,
        ),
        (
            LanguagePackKey::EnFr,
            SupportedLanguage::En,
            SupportedLanguage::Fr,
        ),
        (
            LanguagePackKey::EnHi,
            SupportedLanguage::En,
            SupportedLanguage::Hi,
        ),
        (
            LanguagePackKey::EnIt,
            SupportedLanguage::En,
            SupportedLanguage::It,
        ),
        (
            LanguagePackKey::EnKo,
            SupportedLanguage::En,
            SupportedLanguage::Ko,
        ),
        (
            LanguagePackKey::EnNl,
            SupportedLanguage::En,
            SupportedLanguage::Nl,
        ),
        (
            LanguagePackKey::EnPl,
            SupportedLanguage::En,
            SupportedLanguage::Pl,
        ),
        (
            LanguagePackKey::EnPt,
            SupportedLanguage::En,
            SupportedLanguage::Pt,
        ),
        (
            LanguagePackKey::EnRu,
            SupportedLanguage::En,
            SupportedLanguage::Ru,
        ),
        (
            LanguagePackKey::EnTh,
            SupportedLanguage::En,
            SupportedLanguage::Th,
        ),
        (
            LanguagePackKey::EnTr,
            SupportedLanguage::En,
            SupportedLanguage::Tr,
        ),
        (
            LanguagePackKey::EnVi,
            SupportedLanguage::En,
            SupportedLanguage::Vi,
        ),
        (
            LanguagePackKey::EnZh,
            SupportedLanguage::En,
            SupportedLanguage::Zh,
        ),
        (
            LanguagePackKey::EnZhHant,
            SupportedLanguage::En,
            SupportedLanguage::ZhHant,
        ),
        (
            LanguagePackKey::BgEn,
            SupportedLanguage::Bg,
            SupportedLanguage::En,
        ),
        (
            LanguagePackKey::CsEn,
            SupportedLanguage::Cs,
            SupportedLanguage::En,
        ),
        (
            LanguagePackKey::DaEn,
            SupportedLanguage::Da,
            SupportedLanguage::En,
        ),
        (
            LanguagePackKey::ElEn,
            SupportedLanguage::El,
            SupportedLanguage::En,
        ),
        (
            LanguagePackKey::EnFi,
            SupportedLanguage::En,
            SupportedLanguage::Fi,
        ),
        (
            LanguagePackKey::EnHr,
            SupportedLanguage::En,
            SupportedLanguage::Hr,
        ),
        (
            LanguagePackKey::EnHu,
            SupportedLanguage::En,
            SupportedLanguage::Hu,
        ),
        (
            LanguagePackKey::EnId,
            SupportedLanguage::En,
            SupportedLanguage::Id,
        ),
        (
            LanguagePackKey::EnIw,
            SupportedLanguage::En,
            SupportedLanguage::Iw,
        ),
        (
            LanguagePackKey::EnLt,
            SupportedLanguage::En,
            SupportedLanguage::Lt,
        ),
        (
            LanguagePackKey::EnNo,
            SupportedLanguage::En,
            SupportedLanguage::No,
        ),
        (
            LanguagePackKey::EnRo,
            SupportedLanguage::En,
            SupportedLanguage::Ro,
        ),
        (
            LanguagePackKey::EnSk,
            SupportedLanguage::En,
            SupportedLanguage::Sk,
        ),
        (
            LanguagePackKey::EnSl,
            SupportedLanguage::En,
            SupportedLanguage::Sl,
        ),
        (
            LanguagePackKey::EnSv,
            SupportedLanguage::En,
            SupportedLanguage::Sv,
        ),
        (
            LanguagePackKey::EnUk,
            SupportedLanguage::En,
            SupportedLanguage::Uk,
        ),
        (
            LanguagePackKey::EnKn,
            SupportedLanguage::En,
            SupportedLanguage::Kn,
        ),
        (
            LanguagePackKey::EnTa,
            SupportedLanguage::En,
            SupportedLanguage::Ta,
        ),
        (
            LanguagePackKey::EnTe,
            SupportedLanguage::En,
            SupportedLanguage::Te,
        ),
        (
            LanguagePackKey::EnTe,
            SupportedLanguage::En,
            SupportedLanguage::Te,
        ),
    ];

    pub const COMPONENT_PATH_PREF_NAMES: &[(LanguagePackKey, &str)] = &[
        (
            LanguagePackKey::EnEs,
            "on_device_translation.translate_kit_packages.en_es_path",
        ),
        (
            LanguagePackKey::EnJa,
            "on_device_translation.translate_kit_packages.en_ja_path",
        ),
        (
            LanguagePackKey::ArEn,
            "on_device_translation.translate_kit_packages.ar_en_path",
        ),
        (
            LanguagePackKey::BnEn,
            "on_device_translation.translate_kit_packages.bn_en_path",
        ),
        (
            LanguagePackKey::DeEn,
            "on_device_translation.translate_kit_packages.de_en_path",
        ),
        (
            LanguagePackKey::EnFr,
            "on_device_translation.translate_kit_packages.en_fr_path",
        ),
        (
            LanguagePackKey::EnHi,
            "on_device_translation.translate_kit_packages.en_hi_path",
        ),
        (
            LanguagePackKey::EnIt,
            "on_device_translation.translate_kit_packages.en_it_path",
        ),
        (
            LanguagePackKey::EnKo,
            "on_device_translation.translate_kit_packages.en_ko_path",
        ),
        (
            LanguagePackKey::EnNl,
            "on_device_translation.translate_kit_packages.en_nl_path",
        ),
        (
            LanguagePackKey::EnPl,
            "on_device_translation.translate_kit_packages.en_pl_path",
        ),
        (
            LanguagePackKey::EnPt,
            "on_device_translation.translate_kit_packages.en_pt_path",
        ),
        (
            LanguagePackKey::EnRu,
            "on_device_translation.translate_kit_packages.en_ru_path",
        ),
        (
            LanguagePackKey::EnTh,
            "on_device_translation.translate_kit_packages.en_th_path",
        ),
        (
            LanguagePackKey::EnTr,
            "on_device_translation.translate_kit_packages.en_tr_path",
        ),
        (
            LanguagePackKey::EnVi,
            "on_device_translation.translate_kit_packages.en_vi_path",
        ),
        (
            LanguagePackKey::EnZh,
            "on_device_translation.translate_kit_packages.en_zh_path",
        ),
        (
            LanguagePackKey::EnZhHant,
            "on_device_translation.translate_kit_packages.en_zh-Hant_path",
        ),
        (
            LanguagePackKey::BgEn,
            "on_device_translation.translate_kit_packages.bg_en_path",
        ),
        (
            LanguagePackKey::CsEn,
            "on_device_translation.translate_kit_packages.cs_en_path",
        ),
        (
            LanguagePackKey::DaEn,
            "on_device_translation.translate_kit_packages.da_en_path",
        ),
        (
            LanguagePackKey::ElEn,
            "on_device_translation.translate_kit_packages.el_en_path",
        ),
        (
            LanguagePackKey::EnFi,
            "on_device_translation.translate_kit_packages.en_fi_path",
        ),
        (
            LanguagePackKey::EnHr,
            "on_device_translation.translate_kit_packages.en_hr_path",
        ),
        (
            LanguagePackKey::EnHu,
            "on_device_translation.translate_kit_packages.en_hu_path",
        ),
        (
            LanguagePackKey::EnId,
            "on_device_translation.translate_kit_packages.en_id_path",
        ),
        (
            LanguagePackKey::EnIw,
            "on_device_translation.translate_kit_packages.en_iw_path",
        ),
        (
            LanguagePackKey::EnLt,
            "on_device_translation.translate_kit_packages.en_lt_path",
        ),
        (
            LanguagePackKey::EnNo,
            "on_device_translation.translate_kit_packages.en_no_path",
        ),
        (
            LanguagePackKey::EnRo,
            "on_device_translation.translate_kit_packages.en_ro_path",
        ),
        (
            LanguagePackKey::EnSk,
            "on_device_translation.translate_kit_packages.en_sk_path",
        ),
        (
            LanguagePackKey::EnSl,
            "on_device_translation.translate_kit_packages.en_sl_path",
        ),
        (
            LanguagePackKey::EnSv,
            "on_device_translation.translate_kit_packages.en_sv_path",
        ),
        (
            LanguagePackKey::EnUk,
            "on_device_translation.translate_kit_packages.en_uk_path",
        ),
        (
            LanguagePackKey::EnKn,
            "on_device_translation.translate_kit_packages.en_kn_path",
        ),
        (
            LanguagePackKey::EnTa,
            "on_device_translation.translate_kit_packages.en_ta_path",
        ),
        (
            LanguagePackKey::EnTe,
            "on_device_translation.translate_kit_packages.en_te_path",
        ),
        (
            LanguagePackKey::EnMr,
            "on_device_translation.translate_kit_packages.en_mr_path",
        ),
    ];

    pub const REGISTERED_FLAG_PREF_NAMES: &[(LanguagePackKey, &str)] = &[
        (
            LanguagePackKey::EnEs,
            "on_device_translation.translate_kit_packages.en_es_registered",
        ),
        (
            LanguagePackKey::EnJa,
            "on_device_translation.translate_kit_packages.en_ja_registered",
        ),
        (
            LanguagePackKey::ArEn,
            "on_device_translation.translate_kit_packages.ar_en_registered",
        ),
        (
            LanguagePackKey::BnEn,
            "on_device_translation.translate_kit_packages.bn_en_registered",
        ),
        (
            LanguagePackKey::DeEn,
            "on_device_translation.translate_kit_packages.de_en_registered",
        ),
        (
            LanguagePackKey::EnFr,
            "on_device_translation.translate_kit_packages.en_fr_registered",
        ),
        (
            LanguagePackKey::EnHi,
            "on_device_translation.translate_kit_packages.en_hi_registered",
        ),
        (
            LanguagePackKey::EnIt,
            "on_device_translation.translate_kit_packages.en_it_registered",
        ),
        (
            LanguagePackKey::EnKo,
            "on_device_translation.translate_kit_packages.en_ko_registered",
        ),
        (
            LanguagePackKey::EnNl,
            "on_device_translation.translate_kit_packages.en_nl_registered",
        ),
        (
            LanguagePackKey::EnPl,
            "on_device_translation.translate_kit_packages.en_pl_registered",
        ),
        (
            LanguagePackKey::EnPt,
            "on_device_translation.translate_kit_packages.en_pt_registered",
        ),
        (
            LanguagePackKey::EnRu,
            "on_device_translation.translate_kit_packages.en_ru_registered",
        ),
        (
            LanguagePackKey::EnTh,
            "on_device_translation.translate_kit_packages.en_th_registered",
        ),
        (
            LanguagePackKey::EnTr,
            "on_device_translation.translate_kit_packages.en_tr_registered",
        ),
        (
            LanguagePackKey::EnVi,
            "on_device_translation.translate_kit_packages.en_vi_registered",
        ),
        (
            LanguagePackKey::EnZh,
            "on_device_translation.translate_kit_packages.en_zh_registered",
        ),
        (
            LanguagePackKey::EnZhHant,
            "on_device_translation.translate_kit_packages.en_zh-Hant_registered",
        ),
        (
            LanguagePackKey::BgEn,
            "on_device_translation.translate_kit_packages.bg_en_registered",
        ),
        (
            LanguagePackKey::CsEn,
            "on_device_translation.translate_kit_packages.cs_en_registered",
        ),
        (
            LanguagePackKey::DaEn,
            "on_device_translation.translate_kit_packages.da_en_registered",
        ),
        (
            LanguagePackKey::ElEn,
            "on_device_translation.translate_kit_packages.el_en_registered",
        ),
        (
            LanguagePackKey::EnFi,
            "on_device_translation.translate_kit_packages.en_fi_registered",
        ),
        (
            LanguagePackKey::EnHr,
            "on_device_translation.translate_kit_packages.en_hr_registered",
        ),
        (
            LanguagePackKey::EnHu,
            "on_device_translation.translate_kit_packages.en_hu_registered",
        ),
        (
            LanguagePackKey::EnId,
            "on_device_translation.translate_kit_packages.en_id_registered",
        ),
        (
            LanguagePackKey::EnIw,
            "on_device_translation.translate_kit_packages.en_iw_registered",
        ),
        (
            LanguagePackKey::EnLt,
            "on_device_translation.translate_kit_packages.en_lt_registered",
        ),
        (
            LanguagePackKey::EnNo,
            "on_device_translation.translate_kit_packages.en_no_registered",
        ),
        (
            LanguagePackKey::EnRo,
            "on_device_translation.translate_kit_packages.en_ro_registered",
        ),
        (
            LanguagePackKey::EnSk,
            "on_device_translation.translate_kit_packages.en_sk_registered",
        ),
        (
            LanguagePackKey::EnSl,
            "on_device_translation.translate_kit_packages.en_sl_registered",
        ),
        (
            LanguagePackKey::EnSv,
            "on_device_translation.translate_kit_packages.en_sv_registered",
        ),
        (
            LanguagePackKey::EnUk,
            "on_device_translation.translate_kit_packages.en_uk_registered",
        ),
        (
            LanguagePackKey::EnKn,
            "on_device_translation.translate_kit_packages.en_kn_registered",
        ),
        (
            LanguagePackKey::EnTa,
            "on_device_translation.translate_kit_packages.en_ta_registered",
        ),
        (
            LanguagePackKey::EnTe,
            "on_device_translation.translate_kit_packages.en_te_registered",
        ),
        (
            LanguagePackKey::EnMr,
            "on_device_translation.translate_kit_packages.en_mr_registered",
        ),
    ];

    pub const PACKAGE_INSTALL_DIR_NAMES: &[(LanguagePackKey, &str)] = &[
        (LanguagePackKey::EnEs, "en_es"),
        (LanguagePackKey::EnJa, "en_ja"),
        (LanguagePackKey::ArEn, "ar_en"),
        (LanguagePackKey::BnEn, "bn_en"),
        (LanguagePackKey::DeEn, "de_en"),
        (LanguagePackKey::EnFr, "en_fr"),
        (LanguagePackKey::EnHi, "en_hi"),
        (LanguagePackKey::EnIt, "en_it"),
        (LanguagePackKey::EnKo, "en_ko"),
        (LanguagePackKey::EnNl, "en_nl"),
        (LanguagePackKey::EnPl, "en_pl"),
        (LanguagePackKey::EnPt, "en_pt"),
        (LanguagePackKey::EnRu, "en_ru"),
        (LanguagePackKey::EnTh, "en_th"),
        (LanguagePackKey::EnTr, "en_tr"),
        (LanguagePackKey::EnVi, "en_vi"),
        (LanguagePackKey::EnZh, "en_zh"),
        (LanguagePackKey::EnZhHant, "en_zh-Hant"),
        (LanguagePackKey::BgEn, "bg_en"),
        (LanguagePackKey::CsEn, "cs_en"),
        (LanguagePackKey::DaEn, "da_en"),
        (LanguagePackKey::ElEn, "el_en"),
        (LanguagePackKey::EnFi, "en_fi"),
        (LanguagePackKey::EnHr, "en_hr"),
        (LanguagePackKey::EnHu, "en_hu"),
        (LanguagePackKey::EnId, "en_id"),
        (LanguagePackKey::EnIw, "en_iw"),
        (LanguagePackKey::EnLt, "en_lt"),
        (LanguagePackKey::EnNo, "en_no"),
        (LanguagePackKey::EnRo, "en_ro"),
        (LanguagePackKey::EnSk, "en_sk"),
        (LanguagePackKey::EnSl, "en_sl"),
        (LanguagePackKey::EnSv, "en_sv"),
        (LanguagePackKey::EnUk, "en_uk"),
        (LanguagePackKey::EnKn, "en_kn"),
        (LanguagePackKey::EnTa, "en_ta"),
        (LanguagePackKey::EnTe, "en_te"),
        (LanguagePackKey::EnMr, "en_mr"),
    ];

    pub const PACKAGE_NAME_SUFFIXES: &[(LanguagePackKey, &str)] = &[
        (LanguagePackKey::EnEs, "en-es"),
        (LanguagePackKey::EnJa, "en-ja"),
        (LanguagePackKey::ArEn, "ar-en"),
        (LanguagePackKey::BnEn, "bn-en"),
        (LanguagePackKey::DeEn, "de-en"),
        (LanguagePackKey::EnFr, "en-fr"),
        (LanguagePackKey::EnHi, "en-hi"),
        (LanguagePackKey::EnIt, "en-it"),
        (LanguagePackKey::EnKo, "en-ko"),
        (LanguagePackKey::EnNl, "en-nl"),
        (LanguagePackKey::EnPl, "en-pl"),
        (LanguagePackKey::EnPt, "en-pt"),
        (LanguagePackKey::EnRu, "en-ru"),
        (LanguagePackKey::EnTh, "en-th"),
        (LanguagePackKey::EnTr, "en-tr"),
        (LanguagePackKey::EnVi, "en-vi"),
        (LanguagePackKey::EnZh, "en-zh"),
        (LanguagePackKey::EnZhHant, "en-zh-Hant"),
        (LanguagePackKey::BgEn, "bg-en"),
        (LanguagePackKey::CsEn, "cs-en"),
        (LanguagePackKey::DaEn, "da-en"),
        (LanguagePackKey::ElEn, "el-en"),
        (LanguagePackKey::EnFi, "en-fi"),
        (LanguagePackKey::EnHr, "en-hr"),
        (LanguagePackKey::EnHu, "en-hu"),
        (LanguagePackKey::EnId, "en-id"),
        (LanguagePackKey::EnIw, "en-iw"),
        (LanguagePackKey::EnLt, "en-lt"),
        (LanguagePackKey::EnNo, "en-no"),
        (LanguagePackKey::EnRo, "en-ro"),
        (LanguagePackKey::EnSk, "en-sk"),
        (LanguagePackKey::EnSl, "en-sl"),
        (LanguagePackKey::EnSv, "en-sv"),
        (LanguagePackKey::EnUk, "en-uk"),
        (LanguagePackKey::EnKn, "en-kn"),
        (LanguagePackKey::EnTa, "en-ta"),
        (LanguagePackKey::EnTe, "en-te"),
        (LanguagePackKey::EnMr, "en-mr"),
    ];

    pub const SOURCE_LANGUAGE_CODES: &[(LanguagePackKey, &str)] = &[
        (LanguagePackKey::EnEs, "en"),
        (LanguagePackKey::EnJa, "en"),
        (LanguagePackKey::ArEn, "ar"),
        (LanguagePackKey::BnEn, "bn"),
        (LanguagePackKey::DeEn, "de"),
        (LanguagePackKey::EnFr, "en"),
        (LanguagePackKey::EnHi, "en"),
        (LanguagePackKey::EnIt, "en"),
        (LanguagePackKey::EnKo, "en"),
        (LanguagePackKey::EnNl, "en"),
        (LanguagePackKey::EnPl, "en"),
        (LanguagePackKey::EnPt, "en"),
        (LanguagePackKey::EnRu, "en"),
        (LanguagePackKey::EnTh, "en"),
        (LanguagePackKey::EnTr, "en"),
        (LanguagePackKey::EnVi, "en"),
        (LanguagePackKey::EnZh, "en"),
        (LanguagePackKey::EnZhHant, "en"),
        (LanguagePackKey::BgEn, "bg"),
        (LanguagePackKey::CsEn, "cs"),
        (LanguagePackKey::DaEn, "da"),
        (LanguagePackKey::ElEn, "el"),
        (LanguagePackKey::EnFi, "en"),
        (LanguagePackKey::EnHr, "en"),
        (LanguagePackKey::EnHu, "en"),
        (LanguagePackKey::EnId, "en"),
        (LanguagePackKey::EnIw, "en"),
        (LanguagePackKey::EnLt, "en"),
        (LanguagePackKey::EnNo, "en"),
        (LanguagePackKey::EnRo, "en"),
        (LanguagePackKey::EnSk, "en"),
        (LanguagePackKey::EnSl, "en"),
        (LanguagePackKey::EnSv, "en"),
        (LanguagePackKey::EnUk, "en"),
        (LanguagePackKey::EnKn, "en"),
        (LanguagePackKey::EnTa, "en"),
        (LanguagePackKey::EnTe, "en"),
        (LanguagePackKey::EnMr, "en"),
    ];

    pub const TARGET_LANGUAGE_CODES: &[(LanguagePackKey, &str)] = &[
        (LanguagePackKey::EnEs, "es"),
        (LanguagePackKey::EnJa, "ja"),
        (LanguagePackKey::ArEn, "en"),
        (LanguagePackKey::BnEn, "en"),
        (LanguagePackKey::DeEn, "en"),
        (LanguagePackKey::EnFr, "fr"),
        (LanguagePackKey::EnHi, "hi"),
        (LanguagePackKey::EnIt, "it"),
        (LanguagePackKey::EnKo, "ko"),
        (LanguagePackKey::EnNl, "nl"),
        (LanguagePackKey::EnPl, "pl"),
        (LanguagePackKey::EnPt, "pt"),
        (LanguagePackKey::EnRu, "ru"),
        (LanguagePackKey::EnTh, "th"),
        (LanguagePackKey::EnTr, "tr"),
        (LanguagePackKey::EnVi, "vi"),
        (LanguagePackKey::EnZh, "zh"),
        (LanguagePackKey::EnZhHant, "zh-Hant"),
        (LanguagePackKey::BgEn, "en"),
        (LanguagePackKey::CsEn, "en"),
        (LanguagePackKey::DaEn, "en"),
        (LanguagePackKey::ElEn, "en"),
        (LanguagePackKey::EnFi, "fi"),
        (LanguagePackKey::EnHr, "hr"),
        (LanguagePackKey::EnHu, "hu"),
        (LanguagePackKey::EnId, "id"),
        (LanguagePackKey::EnIw, "iw"),
        (LanguagePackKey::EnLt, "lt"),
        (LanguagePackKey::EnNo, "no"),
        (LanguagePackKey::EnRo, "ro"),
        (LanguagePackKey::EnSk, "sk"),
        (LanguagePackKey::EnSl, "sl"),
        (LanguagePackKey::EnSv, "sv"),
        (LanguagePackKey::EnUk, "uk"),
        (LanguagePackKey::EnKn, "kn"),
        (LanguagePackKey::EnTa, "ta"),
        (LanguagePackKey::EnTe, "te"),
        (LanguagePackKey::EnMr, "mr"),
    ];

    pub const SUB_DIR_NAMES: &[(LanguagePackKey, [&str; 3])] = &[
        (
            LanguagePackKey::EnEs,
            ["en_es_dictionary", "en_es_nmt", "es_en_nmt"],
        ),
        (
            LanguagePackKey::EnJa,
            ["en_ja_dictionary", "en_ja_nmt", "ja_en_nmt"],
        ),
        (
            LanguagePackKey::ArEn,
            ["ar_en_dictionary", "ar_en_nmt", "en_ar_nmt"],
        ),
        (
            LanguagePackKey::BnEn,
            ["bn_en_dictionary", "bn_en_nmt", "en_bn_nmt"],
        ),
        (
            LanguagePackKey::DeEn,
            ["de_en_dictionary", "de_en_nmt", "en_de_nmt"],
        ),
        (
            LanguagePackKey::EnFr,
            ["en_fr_dictionary", "en_fr_nmt", "fr_en_nmt"],
        ),
        (
            LanguagePackKey::EnHi,
            ["en_hi_dictionary", "en_hi_nmt", "hi_en_nmt"],
        ),
        (
            LanguagePackKey::EnIt,
            ["en_it_dictionary", "en_it_nmt", "it_en_nmt"],
        ),
        (
            LanguagePackKey::EnKo,
            ["en_ko_dictionary", "en_ko_nmt", "ko_en_nmt"],
        ),
        (
            LanguagePackKey::EnNl,
            ["en_nl_dictionary", "en_nl_nmt", "nl_en_nmt"],
        ),
        (
            LanguagePackKey::EnPl,
            ["en_pl_dictionary", "en_pl_nmt", "pl_en_nmt"],
        ),
        (
            LanguagePackKey::EnPt,
            ["en_pt_dictionary", "en_pt_nmt", "pt_en_nmt"],
        ),
        (
            LanguagePackKey::EnRu,
            ["en_ru_dictionary", "en_ru_nmt", "ru_en_nmt"],
        ),
        (
            LanguagePackKey::EnTh,
            ["en_th_dictionary", "en_th_nmt", "th_en_nmt"],
        ),
        (
            LanguagePackKey::EnTr,
            ["en_tr_dictionary", "en_tr_nmt", "tr_en_nmt"],
        ),
        (
            LanguagePackKey::EnVi,
            ["en_vi_dictionary", "en_vi_nmt", "vi_en_nmt"],
        ),
        (
            LanguagePackKey::EnZh,
            ["en_zh_dictionary", "en_zh_nmt", "zh_en_nmt"],
        ),
        (
            LanguagePackKey::EnZhHant,
            ["en_zh-Hant_dictionary", "en_zh-Hant_nmt", "zh-Hant_en_nmt"],
        ),
        (
            LanguagePackKey::BgEn,
            ["bg_en_dictionary", "bg_en_nmt", "en_bg_nmt"],
        ),
        (
            LanguagePackKey::CsEn,
            ["cs_en_dictionary", "cs_en_nmt", "en_cs_nmt"],
        ),
        (
            LanguagePackKey::DaEn,
            ["da_en_dictionary", "da_en_nmt", "en_da_nmt"],
        ),
        (
            LanguagePackKey::ElEn,
            ["el_en_dictionary", "el_en_nmt", "en_el_nmt"],
        ),
        (
            LanguagePackKey::EnFi,
            ["en_fi_dictionary", "en_fi_nmt", "fi_en_nmt"],
        ),
        (
            LanguagePackKey::EnHr,
            ["en_hr_dictionary", "en_hr_nmt", "hr_en_nmt"],
        ),
        (
            LanguagePackKey::EnHu,
            ["en_hu_dictionary", "en_hu_nmt", "hu_en_nmt"],
        ),
        (
            LanguagePackKey::EnId,
            ["en_id_dictionary", "en_id_nmt", "id_en_nmt"],
        ),
        (
            LanguagePackKey::EnIw,
            ["en_iw_dictionary", "en_iw_nmt", "iw_en_nmt"],
        ),
        (
            LanguagePackKey::EnLt,
            ["en_lt_dictionary", "en_lt_nmt", "lt_en_nmt"],
        ),
        (
            LanguagePackKey::EnNo,
            ["en_no_dictionary", "en_no_nmt", "no_en_nmt"],
        ),
        (
            LanguagePackKey::EnRo,
            ["en_ro_dictionary", "en_ro_nmt", "ro_en_nmt"],
        ),
        (
            LanguagePackKey::EnSk,
            ["en_sk_dictionary", "en_sk_nmt", "sk_en_nmt"],
        ),
        (
            LanguagePackKey::EnSl,
            ["en_sl_dictionary", "en_sl_nmt", "sl_en_nmt"],
        ),
        (
            LanguagePackKey::EnSv,
            ["en_sv_dictionary", "en_sv_nmt", "sv_en_nmt"],
        ),
        (
            LanguagePackKey::EnUk,
            ["en_uk_dictionary", "en_uk_nmt", "uk_en_nmt"],
        ),
        (
            LanguagePackKey::EnKn,
            ["en_kn_dictionary", "en_kn_nmt", "kn_en_nmt"],
        ),
        (
            LanguagePackKey::EnTa,
            ["en_ta_dictionary", "en_ta_nmt", "ta_en_nmt"],
        ),
        (
            LanguagePackKey::EnTe,
            ["en_te_dictionary", "en_te_nmt", "te_en_nmt"],
        ),
        (
            LanguagePackKey::EnMr,
            ["en_mr_dictionary", "en_mr_nmt", "mr_en_nmt"],
        ),
    ];
}

/// `NonEnglishSupportedLanguageFromLanguagePackKey` as a pair: the two languages
/// of the pack in the order of `SupportedLanguagePairFromNonEnglishSupportedLanguage`.
fn language_pair_of_key(key: LanguagePackKey) -> (SupportedLanguage, SupportedLanguage) {
    supported_language_pair_from_non_english_supported_language(
        non_english_supported_language_from_language_pack_key(key),
    )
}

/// `CalculateRequiredLanguagePacks`: the packs for a translation from
/// `source_lang` to `target_lang`. The codes that are not supported give an
/// empty set, and so does a translation from a language to itself.
///
/// Translation between two non-English languages goes through English, so it
/// needs two packs.
pub fn calculate_required_language_packs(
    source_lang: &str,
    target_lang: &str,
) -> LanguagePackKeySet {
    let (Some(source), Some(target)) = (
        to_supported_language(source_lang),
        to_supported_language(target_lang),
    ) else {
        return LanguagePackKeySet::new();
    };
    if source == target {
        return LanguagePackKeySet::new();
    }
    if source == SupportedLanguage::En {
        return BTreeSet::from([language_pack_key_from_non_english_supported_language(
            target,
        )]);
    }
    if target == SupportedLanguage::En {
        return BTreeSet::from([language_pack_key_from_non_english_supported_language(
            source,
        )]);
    }
    BTreeSet::from([
        language_pack_key_from_non_english_supported_language(source),
        language_pack_key_from_non_english_supported_language(target),
    ])
}

/// `GetPackageInstallDirName`: the name of the install directory of a pack,
/// such as `en_es`.
pub fn get_package_install_dir_name(key: LanguagePackKey) -> String {
    let (first, second) = language_pair_of_key(key);
    format!("{}_{}", to_language_code(first), to_language_code(second))
}

/// `GetPackageNameSuffix`: the suffix of the package name of a pack, such as
/// `en-es`.
pub fn get_package_name_suffix(key: LanguagePackKey) -> String {
    let (first, second) = language_pair_of_key(key);
    format!("{}-{}", to_language_code(first), to_language_code(second))
}

/// `GetPackageInstallSubDirNamesForVerification`: the sub-directories of the
/// install directory that need to be verified.
pub fn get_package_install_sub_dir_names_for_verification(key: LanguagePackKey) -> Vec<String> {
    let (first, second) = language_pair_of_key(key);
    let first = to_language_code(first);
    let second = to_language_code(second);
    vec![
        format!("{first}_{second}_dictionary"),
        format!("{first}_{second}_nmt"),
        format!("{second}_{first}_nmt"),
    ]
}

/// `GetSourceLanguageCode`: the source language code of a pack, such as `en`.
pub fn get_source_language_code(key: LanguagePackKey) -> &'static str {
    to_language_code(language_pair_of_key(key).0)
}

/// `GetTargetLanguageCode`: the target language code of a pack, such as `es`.
pub fn get_target_language_code(key: LanguagePackKey) -> &'static str {
    to_language_code(language_pair_of_key(key).1)
}

/// `GetComponentPathPrefName`: the preference that holds the path of an
/// installed pack, such as `on_device_translation.translate_kit_packages.en_es_path`.
pub fn get_component_path_pref_name(config: &LanguagePackComponentConfig) -> String {
    format!(
        "{PREF_NAME_PREFIX}{}_{}{COMPONENT_PATH_PREF_NAME_SUFFIX}",
        to_language_code(config.language1),
        to_language_code(config.language2)
    )
}

/// `GetRegisteredFlagPrefName`: the preference that says whether a pack is
/// registered, such as `on_device_translation.translate_kit_packages.en_es_registered`.
pub fn get_registered_flag_pref_name(config: &LanguagePackComponentConfig) -> String {
    format!(
        "{PREF_NAME_PREFIX}{}_{}{REGISTERED_FLAG_PREF_NAME_SUFFIX}",
        to_language_code(config.language1),
        to_language_code(config.language2)
    )
}

#[cfg(test)]
mod tests {
    use super::generated_tables::*;
    use super::*;

    #[test]
    fn language_codes_match_the_cpp_tests() {
        for &(language, code) in TO_LANGUAGE_CODE {
            assert_eq!(to_language_code(language), code);
            assert_eq!(to_supported_language(code), Some(language));
        }
        for &(code, language) in TO_SUPPORTED_LANGUAGE {
            assert_eq!(to_supported_language(code), Some(language));
        }
        // The codes are compared exactly, and the empty string is not a code.
        assert_eq!(to_supported_language("En"), None);
        assert_eq!(to_supported_language(""), None);
    }

    #[test]
    fn language_pack_components_have_the_cpp_languages() {
        for &(key, first, second) in CONFIG_LANGUAGES {
            let config = get_language_pack_component_config(key);
            assert_eq!(config.language1, first);
            assert_eq!(config.language2, second);
        }
    }

    #[test]
    fn every_key_has_a_config_with_its_non_english_language() {
        assert_eq!(LanguagePackKey::ALL.len(), 38);
        for key in LanguagePackKey::ALL {
            let config = get_language_pack_component_config(key);
            let non_english = non_english_supported_language_from_language_pack_key(key);
            assert!(config.language1 == non_english || config.language2 == non_english);
            assert_eq!(
                language_pack_key_from_non_english_supported_language(non_english),
                key
            );
        }
    }

    #[test]
    fn component_path_pref_names_match_the_cpp_tests() {
        for &(key, expected) in COMPONENT_PATH_PREF_NAMES {
            assert_eq!(
                get_component_path_pref_name(get_language_pack_component_config(key)),
                expected
            );
        }
    }

    #[test]
    fn registered_flag_pref_names_match_the_cpp_tests() {
        for &(key, expected) in REGISTERED_FLAG_PREF_NAMES {
            assert_eq!(
                get_registered_flag_pref_name(get_language_pack_component_config(key)),
                expected
            );
        }
    }

    #[test]
    fn calculate_required_language_packs_matches_the_cpp_tests() {
        // Invalid language codes are not supported.
        assert_eq!(
            calculate_required_language_packs("en", "invalid"),
            LanguagePackKeySet::new()
        );
        assert_eq!(
            calculate_required_language_packs("invalid", "en"),
            LanguagePackKeySet::new()
        );
        // The same language needs no pack.
        assert_eq!(
            calculate_required_language_packs("en", "en"),
            LanguagePackKeySet::new()
        );
        assert_eq!(
            calculate_required_language_packs("es", "es"),
            LanguagePackKeySet::new()
        );
        assert_eq!(
            calculate_required_language_packs("ja", "ja"),
            LanguagePackKeySet::new()
        );
        // One of the languages is English.
        assert_eq!(
            calculate_required_language_packs("en", "es"),
            BTreeSet::from([LanguagePackKey::EnEs])
        );
        assert_eq!(
            calculate_required_language_packs("es", "en"),
            BTreeSet::from([LanguagePackKey::EnEs])
        );
        assert_eq!(
            calculate_required_language_packs("en", "ja"),
            BTreeSet::from([LanguagePackKey::EnJa])
        );
        assert_eq!(
            calculate_required_language_packs("ja", "en"),
            BTreeSet::from([LanguagePackKey::EnJa])
        );
        // Both languages are non-English.
        assert_eq!(
            calculate_required_language_packs("es", "ja"),
            BTreeSet::from([LanguagePackKey::EnEs, LanguagePackKey::EnJa])
        );
        assert_eq!(
            calculate_required_language_packs("ja", "es"),
            BTreeSet::from([LanguagePackKey::EnEs, LanguagePackKey::EnJa])
        );
    }

    #[test]
    fn package_install_dir_names_match_the_cpp_tests() {
        for &(key, expected) in PACKAGE_INSTALL_DIR_NAMES {
            assert_eq!(get_package_install_dir_name(key), expected);
        }
    }

    #[test]
    fn package_name_suffixes_match_the_cpp_tests() {
        for &(key, expected) in PACKAGE_NAME_SUFFIXES {
            assert_eq!(get_package_name_suffix(key), expected);
        }
    }

    #[test]
    fn sub_dir_names_for_verification_match_the_cpp_tests() {
        for &(key, expected) in SUB_DIR_NAMES {
            assert_eq!(
                get_package_install_sub_dir_names_for_verification(key),
                expected.map(str::to_owned).to_vec()
            );
        }
    }

    #[test]
    fn source_language_codes_match_the_cpp_tests() {
        for &(key, expected) in SOURCE_LANGUAGE_CODES {
            assert_eq!(get_source_language_code(key), expected);
        }
    }

    #[test]
    fn target_language_codes_match_the_cpp_tests() {
        for &(key, expected) in TARGET_LANGUAGE_CODES {
            assert_eq!(get_target_language_code(key), expected);
        }
    }
}
