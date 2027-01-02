// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/base/ime/ash/extension_ime_util.{h,cc}`.
//!
//! An input method ID is a prefix, then the extension ID (32 bytes), then the
//! engine ID. The C++ code cuts these with byte positions. Here the IDs are
//! `&str`. A cut that falls inside a multi-byte character gives U+FFFD for the
//! broken bytes. In practice extension IDs are ASCII.
//!
//! The C++ `CHECK`s on the empty arguments of the `Get...InputMethodID`
//! functions are `assert!`s here, so they panic.
//!
//! The extension IDs depend on the branding: `GOOGLE_CHROME_BRANDING` is the
//! build flag of the C++ code. Both sets of IDs are kept, in
//! [`GOOGLE_CHROME_EXTENSION_IDS`] and [`CHROMIUM_EXTENSION_IDS`], and the
//! functions use the set of the build flag, which is `false` here. The
//! `*_for_branding` functions take the set as an argument.

/// `ash::extension_ime_util::kBrailleImeExtensionId`.
pub const BRAILLE_IME_EXTENSION_ID: &str = "jddehjeebkoimngcbdkaahpobgicbffp";
/// `kBrailleImeExtensionPath`: relative to `chrome::DIR_RESOURCES`.
pub const BRAILLE_IME_EXTENSION_PATH: &str = "chromeos/accessibility/braille_ime";
/// `kBrailleImeEngineId`.
pub const BRAILLE_IME_ENGINE_ID: &str = "_comp_ime_jddehjeebkoimngcbdkaahpobgicbffpbraille";
/// `kArcImeLanguage`: the fake language name used for ARC IMEs.
pub const ARC_IME_LANGUAGE: &str = "_arc_ime_language_";

/// `BUILDFLAG(GOOGLE_CHROME_BRANDING)` of this build.
pub const GOOGLE_CHROME_BRANDING: bool = false;

/// The extension IDs that differ by branding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BrandedExtensionIds {
    /// `kXkbExtensionId`.
    pub xkb: &'static str,
    /// `kM17nExtensionId`.
    pub m17n: &'static str,
    /// `kHangulExtensionId`.
    pub hangul: &'static str,
    /// `kMozcExtensionId`.
    pub mozc: &'static str,
    /// `kT13nExtensionId`.
    pub t13n: &'static str,
    /// `kChinesePinyinExtensionId`.
    pub chinese_pinyin: &'static str,
    /// `kChineseZhuyinExtensionId`.
    pub chinese_zhuyin: &'static str,
    /// `kChineseCangjieExtensionId`.
    pub chinese_cangjie: &'static str,
}

/// The IDs of the `GOOGLE_CHROME_BRANDING` build.
pub const GOOGLE_CHROME_EXTENSION_IDS: BrandedExtensionIds = BrandedExtensionIds {
    xkb: "jkghodnilhceideoidjikpgommlajknk",
    m17n: "jkghodnilhceideoidjikpgommlajknk",
    hangul: "bdgdidmhaijohebebipajioienkglgfo",
    mozc: "jkghodnilhceideoidjikpgommlajknk",
    t13n: "jkghodnilhceideoidjikpgommlajknk",
    chinese_pinyin: "jkghodnilhceideoidjikpgommlajknk",
    chinese_zhuyin: "jkghodnilhceideoidjikpgommlajknk",
    chinese_cangjie: "jkghodnilhceideoidjikpgommlajknk",
};

/// The IDs of the builds without `GOOGLE_CHROME_BRANDING`.
pub const CHROMIUM_EXTENSION_IDS: BrandedExtensionIds = BrandedExtensionIds {
    xkb: "fgoepimhcoialccpbmpnnblemnepkkao",
    m17n: "jhffeifommiaekmbkkjlpmilogcfdohp",
    hangul: "bdgdidmhaijohebebipajioienkglgfo",
    mozc: "bbaiamgfapehflhememkfglaehiobjnk",
    t13n: "gjaehgfemfahhmlgpdfknkhdnemmolop",
    chinese_pinyin: "cpgalbafkoofkjmaeonnfijgpfennjjn",
    chinese_zhuyin: "ekbifjdfhkmdeeajnolmgdlmkllopefi",
    chinese_cangjie: "aeebooiibjahgpgmhkeocbeekccfknbj",
};

/// The IDs of this build.
fn branded_ids() -> &'static BrandedExtensionIds {
    if GOOGLE_CHROME_BRANDING {
        &GOOGLE_CHROME_EXTENSION_IDS
    } else {
        &CHROMIUM_EXTENSION_IDS
    }
}

const EXTENSION_IME_PREFIX: &str = "_ext_ime_";
const COMPONENT_EXTENSION_IME_PREFIX: &str = "_comp_ime_";
const ARC_IME_PREFIX: &str = "_arc_ime_";
const EXTENSION_ID_LENGTH: usize = 32;

/// `substr(pos, count)` of `std::string`, for text: the cut is clamped to the
/// end of the ID, and a broken character is U+FFFD.
fn substring(text: &str, pos: usize, count: usize) -> String {
    let bytes = text.as_bytes();
    let start = pos.min(bytes.len());
    let end = start.saturating_add(count).min(bytes.len());
    String::from_utf8_lossy(bytes.get(start..end).unwrap_or_default()).into_owned()
}

/// `GetInputMethodID`: the ID of `engine_id` in the extension `extension_id`.
///
/// # Panics
///
/// When either argument is empty. This is a CHECK in C++.
pub fn get_input_method_id(extension_id: &str, engine_id: &str) -> String {
    assert!(!extension_id.is_empty(), "extension_id is empty");
    assert!(!engine_id.is_empty(), "engine_id is empty");
    format!("{EXTENSION_IME_PREFIX}{extension_id}{engine_id}")
}

/// `GetComponentInputMethodID`: as `get_input_method_id`, for a component
/// extension.
///
/// # Panics
///
/// When either argument is empty. This is a CHECK in C++.
pub fn get_component_input_method_id(extension_id: &str, engine_id: &str) -> String {
    assert!(!extension_id.is_empty(), "extension_id is empty");
    assert!(!engine_id.is_empty(), "engine_id is empty");
    format!("{COMPONENT_EXTENSION_IME_PREFIX}{extension_id}{engine_id}")
}

/// `GetArcInputMethodID`: as `get_input_method_id`, for an ARC IME.
///
/// # Panics
///
/// When either argument is empty. This is a CHECK in C++.
pub fn get_arc_input_method_id(extension_id: &str, engine_id: &str) -> String {
    assert!(!extension_id.is_empty(), "extension_id is empty");
    assert!(!engine_id.is_empty(), "engine_id is empty");
    format!("{ARC_IME_PREFIX}{extension_id}{engine_id}")
}

/// `GetExtensionIDFromInputMethodID`: the extension ID of an extension, component
/// extension or ARC input method ID. Another ID gives `""`.
pub fn get_extension_id_from_input_method_id(input_method_id: &str) -> String {
    if is_extension_ime(input_method_id) {
        return substring(
            input_method_id,
            EXTENSION_IME_PREFIX.len(),
            EXTENSION_ID_LENGTH,
        );
    }
    if is_component_extension_ime(input_method_id) {
        return substring(
            input_method_id,
            COMPONENT_EXTENSION_IME_PREFIX.len(),
            EXTENSION_ID_LENGTH,
        );
    }
    if is_arc_ime(input_method_id) {
        return substring(input_method_id, ARC_IME_PREFIX.len(), EXTENSION_ID_LENGTH);
    }
    String::new()
}

/// `GetComponentIDByInputMethodID`: the engine ID part of an input method ID.
/// An ID without a prefix is returned as it is.
pub fn get_component_id_by_input_method_id(input_method_id: &str) -> String {
    if is_component_extension_ime(input_method_id) {
        return substring(
            input_method_id,
            COMPONENT_EXTENSION_IME_PREFIX.len() + EXTENSION_ID_LENGTH,
            usize::MAX,
        );
    }
    if is_extension_ime(input_method_id) {
        return substring(
            input_method_id,
            EXTENSION_IME_PREFIX.len() + EXTENSION_ID_LENGTH,
            usize::MAX,
        );
    }
    if is_arc_ime(input_method_id) {
        return substring(
            input_method_id,
            ARC_IME_PREFIX.len() + EXTENSION_ID_LENGTH,
            usize::MAX,
        );
    }
    input_method_id.to_owned()
}

/// `GetInputMethodIDByEngineID` with the IDs of this build.
pub fn get_input_method_id_by_engine_id(engine_id: &str) -> String {
    get_input_method_id_by_engine_id_for_ids(branded_ids(), engine_id)
}

/// `GetInputMethodIDByEngineID` with the IDs in `ids`. An ID that is already an
/// input method ID is returned as it is. A known engine ID gets the prefix of
/// its component extension. An unknown one is returned as it is.
pub fn get_input_method_id_by_engine_id_for_ids(
    ids: &BrandedExtensionIds,
    engine_id: &str,
) -> String {
    if engine_id.starts_with(COMPONENT_EXTENSION_IME_PREFIX)
        || engine_id.starts_with(EXTENSION_IME_PREFIX)
        || engine_id.starts_with(ARC_IME_PREFIX)
    {
        return engine_id.to_owned();
    }
    if engine_id.starts_with("xkb:") {
        return get_component_input_method_id(ids.xkb, engine_id);
    }
    if engine_id.starts_with("vkd_") {
        return get_component_input_method_id(ids.m17n, engine_id);
    }
    if engine_id.starts_with("nacl_mozc_") {
        return get_component_input_method_id(ids.mozc, engine_id);
    }
    if engine_id.starts_with("hangul_") {
        return get_component_input_method_id(ids.hangul, engine_id);
    }
    if engine_id.starts_with("zh-") && engine_id.contains("pinyin") {
        return get_component_input_method_id(ids.chinese_pinyin, engine_id);
    }
    if engine_id.starts_with("zh-") && engine_id.contains("zhuyin") {
        return get_component_input_method_id(ids.chinese_zhuyin, engine_id);
    }
    if engine_id.starts_with("zh-") && engine_id.contains("cangjie") {
        return get_component_input_method_id(ids.chinese_cangjie, engine_id);
    }
    if engine_id.contains("-t-i0-") {
        return get_component_input_method_id(ids.t13n, engine_id);
    }
    engine_id.to_owned()
}

/// `IsExtensionIME`: an extension input method ID, which has an extension ID
/// and more after it. It does not check that the extension is installed.
pub fn is_extension_ime(input_method_id: &str) -> bool {
    input_method_id.starts_with(EXTENSION_IME_PREFIX)
        && input_method_id.len() > EXTENSION_IME_PREFIX.len() + EXTENSION_ID_LENGTH
}

/// `IsComponentExtensionIME`: a component extension input method ID. It does not
/// check that the component is allowlisted.
pub fn is_component_extension_ime(input_method_id: &str) -> bool {
    input_method_id.starts_with(COMPONENT_EXTENSION_IME_PREFIX)
        && input_method_id.len() > COMPONENT_EXTENSION_IME_PREFIX.len() + EXTENSION_ID_LENGTH
}

/// `IsArcIME`: an ARC input method ID. It does not check that the IME is installed.
pub fn is_arc_ime(input_method_id: &str) -> bool {
    input_method_id.starts_with(ARC_IME_PREFIX)
        && input_method_id.len() > ARC_IME_PREFIX.len() + EXTENSION_ID_LENGTH
}

/// `IsKeyboardLayoutExtension`: a component extension input method of an XKB
/// keyboard layout.
pub fn is_keyboard_layout_extension(input_method_id: &str) -> bool {
    if is_component_extension_ime(input_method_id) {
        return get_component_id_by_input_method_id(input_method_id).starts_with("xkb:");
    }
    false
}

/// `IsCros1pKorean` with the IDs of this build.
pub fn is_cros_1p_korean(input_method_id: &str) -> bool {
    is_cros_1p_korean_for_branding(branded_ids(), input_method_id, GOOGLE_CHROME_BRANDING)
}

/// `IsCros1pKorean` for a build with the IDs `ids`. Only the
/// `GOOGLE_CHROME_BRANDING` build has the first-party Korean IME, so
/// `google_chrome_branding` must be true for an ID to match.
pub fn is_cros_1p_korean_for_branding(
    ids: &BrandedExtensionIds,
    input_method_id: &str,
    google_chrome_branding: bool,
) -> bool {
    if !google_chrome_branding {
        return false;
    }
    input_method_id == format!("{COMPONENT_EXTENSION_IME_PREFIX}{}ko-t-i0-und", ids.xkb)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn get_input_method_id_test() {
        assert_eq!(get_input_method_id("ABCDE", "12345"), "_ext_ime_ABCDE12345");
    }

    #[test]
    fn get_component_input_method_id_test() {
        assert_eq!(
            get_component_input_method_id("ABCDE", "12345"),
            "_comp_ime_ABCDE12345"
        );
    }

    #[test]
    fn get_arc_input_method_id_test() {
        assert_eq!(
            get_arc_input_method_id("ABCDE", "12345"),
            "_arc_ime_ABCDE12345"
        );
    }

    #[test]
    fn get_extension_id_from_input_method_id_test() {
        assert_eq!(get_extension_id_from_input_method_id("mozc"), "");
        assert_eq!(
            get_extension_id_from_input_method_id(&get_input_method_id(
                "12345678901234567890123456789012",
                "mozc"
            )),
            "12345678901234567890123456789012"
        );
        assert_eq!(
            get_extension_id_from_input_method_id(&get_component_input_method_id(
                "12345678901234567890123456789012",
                "mozc"
            )),
            "12345678901234567890123456789012"
        );
    }

    #[test]
    fn is_extension_ime_test() {
        assert!(is_extension_ime(&get_input_method_id(
            "abcde_xxxxxxxxxxxxxxxxxxxxxxxxxx",
            "12345"
        )));
        assert!(!is_extension_ime(&get_component_input_method_id(
            "abcde_xxxxxxxxxxxxxxxxxxxxxxxxxx",
            "12345"
        )));
        assert!(!is_extension_ime(&get_arc_input_method_id(
            "abcde_xxxxxxxxxxxxxxxxxxxxxxxxxx",
            "12345"
        )));
        assert!(!is_extension_ime(""));
        assert!(!is_extension_ime("mozc"));
    }

    #[test]
    fn is_component_extension_ime_test() {
        assert!(is_component_extension_ime(&get_component_input_method_id(
            "abcde_xxxxxxxxxxxxxxxxxxxxxxxxxx",
            "12345"
        )));
        assert!(!is_component_extension_ime(&get_input_method_id(
            "abcde_xxxxxxxxxxxxxxxxxxxxxxxxxx",
            "12345"
        )));
        assert!(!is_component_extension_ime(&get_arc_input_method_id(
            "abcde_xxxxxxxxxxxxxxxxxxxxxxxxxx",
            "12345"
        )));
        assert!(!is_component_extension_ime(""));
        assert!(!is_component_extension_ime("mozc"));
    }

    #[test]
    fn is_arc_ime_test() {
        assert!(is_arc_ime(&get_arc_input_method_id(
            "abcde_xxxxxxxxxxxxxxxxxxxxxxxxxx",
            "12345"
        )));
        assert!(!is_arc_ime(&get_input_method_id(
            "abcde_xxxxxxxxxxxxxxxxxxxxxxxxxx",
            "12345"
        )));
        assert!(!is_arc_ime(&get_component_input_method_id(
            "abcde_xxxxxxxxxxxxxxxxxxxxxxxxxx",
            "12345"
        )));
        assert!(!is_arc_ime(""));
        assert!(!is_arc_ime("mozc"));
    }

    #[test]
    fn is_cros_1p_korean_test() {
        assert!(!is_cros_1p_korean(&format!(
            "{}{}{}",
            "some_extension_type", "some_extension_id", "some_local_input_method_id"
        )));
        assert!(!is_cros_1p_korean(&format!(
            "{}{}{}",
            "_comp_ime_", "some_extension_id", "some_local_input_method_id"
        )));
        assert!(!is_cros_1p_korean(&format!(
            "{}{}{}",
            "_comp_ime_", "jkghodnilhceideoidjikpgommlajknk", "some_local_input_method_id"
        )));
        // The expected value follows the branding of this build: true only for
        // the GOOGLE_CHROME_BRANDING build.
        assert_eq!(
            is_cros_1p_korean(&format!(
                "{}{}{}",
                "_comp_ime_", "jkghodnilhceideoidjikpgommlajknk", "ko-t-i0-und"
            )),
            GOOGLE_CHROME_BRANDING
        );
    }

    #[test]
    fn is_cros_1p_korean_matches_the_chrome_ids_only_with_chrome_branding() {
        let id = "_comp_ime_jkghodnilhceideoidjikpgommlajknkko-t-i0-und";
        assert!(is_cros_1p_korean_for_branding(
            &GOOGLE_CHROME_EXTENSION_IDS,
            id,
            true
        ));
        assert!(!is_cros_1p_korean_for_branding(
            &GOOGLE_CHROME_EXTENSION_IDS,
            id,
            false
        ));
        assert!(!is_cros_1p_korean_for_branding(
            &CHROMIUM_EXTENSION_IDS,
            id,
            true
        ));
    }

    #[test]
    fn engine_ids_get_the_component_prefix_of_their_extension() {
        let ids = &CHROMIUM_EXTENSION_IDS;
        assert_eq!(
            get_input_method_id_by_engine_id_for_ids(ids, "xkb:fr:fra"),
            format!("_comp_ime_{}xkb:fr:fra", ids.xkb)
        );
        assert_eq!(
            get_input_method_id_by_engine_id_for_ids(ids, "zh-hant-t-i0-pinyin"),
            format!("_comp_ime_{}zh-hant-t-i0-pinyin", ids.chinese_pinyin)
        );
        assert_eq!(
            get_input_method_id_by_engine_id_for_ids(ids, "zh-tw-t-i0-cangjie-1987"),
            format!("_comp_ime_{}zh-tw-t-i0-cangjie-1987", ids.chinese_cangjie)
        );
        assert_eq!(
            get_input_method_id_by_engine_id_for_ids(ids, "_arc_ime_abc"),
            "_arc_ime_abc"
        );
        assert_eq!(
            get_input_method_id_by_engine_id_for_ids(ids, "unknown-engine"),
            "unknown-engine"
        );
        assert_eq!(
            get_input_method_id_by_engine_id_for_ids(ids, "vkd_vi_telex"),
            format!("_comp_ime_{}vkd_vi_telex", ids.m17n)
        );
    }

    #[test]
    fn keyboard_layout_extension_and_component_id() {
        let component = get_component_input_method_id(CHROMIUM_EXTENSION_IDS.xkb, "xkb:us::eng");
        assert!(is_keyboard_layout_extension(&component));
        assert_eq!(
            get_component_id_by_input_method_id(&component),
            "xkb:us::eng"
        );
        assert!(!is_keyboard_layout_extension("mozc"));
        assert_eq!(get_component_id_by_input_method_id("mozc"), "mozc");
    }

    #[test]
    fn extension_ids_of_both_brandings_are_kept() {
        assert_eq!(
            CHROMIUM_EXTENSION_IDS.xkb,
            "fgoepimhcoialccpbmpnnblemnepkkao"
        );
        assert_eq!(
            GOOGLE_CHROME_EXTENSION_IDS.xkb,
            "jkghodnilhceideoidjikpgommlajknk"
        );
        assert_eq!(
            GOOGLE_CHROME_EXTENSION_IDS.hangul,
            CHROMIUM_EXTENSION_IDS.hangul
        );
    }

    #[test]
    #[should_panic(expected = "extension_id is empty")]
    fn get_input_method_id_checks_its_arguments() {
        let _ = get_input_method_id("", "12345");
    }
}
