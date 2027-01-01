// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/services/font/fontconfig_matching.h` and `.cc`.
//!
//! The FontConfig library is not ported. The calls that this file makes on it
//! are the trait [`FontConfigApi`], which the caller supplies. The logic
//! around the calls is ported here.

use std::ffi::OsStr;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::PathBuf;

use chromium_base::strings::is_string_utf8;

/// The font name properties that are searched. The C++ passes the
/// `FC_POSTSCRIPT_NAME` and `FC_FULLNAME` constants of FontConfig.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FontConfigParameter {
    PostScriptName,
    FullName,
}

/// The first font that FontConfig returns for a query.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FontConfigFont {
    /// The `FC_FILE` value as bytes, or `None` if it is not set.
    pub file: Option<Vec<u8>>,
    /// The `FC_INDEX` value, or `None` if it is not set.
    pub index: Option<i32>,
}

/// The FontConfig calls of this file.
pub trait FontConfigApi {
    /// Lists the fonts for a pattern that sets `parameter` to `font_name` and
    /// `FC_SCALABLE` to true, and asks for the `file` and `index` objects.
    /// Returns the first font, or `None` if the set is empty.
    fn first_scalable_font(
        &self,
        parameter: FontConfigParameter,
        font_name: &[u8],
    ) -> Option<FontConfigFont>;

    /// `FcConfigGetSysRoot(nullptr)`, or `None` when there is no sysroot.
    fn sysroot(&self) -> Option<Vec<u8>>;

    /// Whether the file at `path` can be opened for reading. The default asks
    /// the operating system.
    fn can_open_file(&self, path: &[u8]) -> bool {
        std::fs::File::open(OsStr::from_bytes(path)).is_ok()
    }
}

/// A font that was found on the system.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FontConfigMatchResult {
    pub file_path: PathBuf,
    pub ttc_index: u32,
}

/// Searches FontConfig for a system font, by full font name or by PostScript
/// name. Used for `@font-face { src: local() }` references in Blink.
pub struct FontConfigLocalMatching;

/// The extensions of sfnt (TrueType and OpenType) fonts. The match is
/// case-sensitive, as in the C++.
const SFNT_EXTENSIONS: [&[u8]; 6] = [b".ttf", b".otc", b".TTF", b".ttc", b".otf", b".OTF"];

impl FontConfigLocalMatching {
    /// `FindFontByPostscriptNameOrFullFontName`: the PostScript name is tried
    /// first, then the full name. `font_name` must be UTF-8.
    pub fn find_font_by_postscript_name_or_full_font_name(
        api: &dyn FontConfigApi,
        font_name: &[u8],
    ) -> Option<FontConfigMatchResult> {
        let postscript_result =
            Self::find_font_by_specified_name(api, FontConfigParameter::PostScriptName, font_name);
        if postscript_result.is_some() {
            return postscript_result;
        }
        Self::find_font_by_specified_name(api, FontConfigParameter::FullName, font_name)
    }

    /// `FindFontBySpecifiedName`. Returns the first match, if it is an sfnt
    /// font whose file can be opened and whose index is not negative.
    fn find_font_by_specified_name(
        api: &dyn FontConfigApi,
        parameter: FontConfigParameter,
        font_name: &[u8],
    ) -> Option<FontConfigMatchResult> {
        if !is_string_utf8(font_name) {
            return None;
        }

        let font = api.first_scalable_font(parameter, font_name)?;
        let c_filename = font.file?;

        // The sysroot is prepended to the file name.
        let mut filename = api.sysroot().unwrap_or_default();
        filename.extend_from_slice(&c_filename);

        // Only sfnt (TrueType) fonts are returned. The file name is the only
        // way to tell them apart here.
        let is_sfnt = SFNT_EXTENSIONS
            .iter()
            .any(|extension| filename.ends_with(extension));
        if !is_sfnt {
            return None;
        }

        if !api.can_open_file(&filename) {
            return None;
        }

        // The index is 0 when FontConfig does not set it.
        let ttc_index = font.index.unwrap_or(0);
        if ttc_index < 0 {
            return None;
        }

        Some(FontConfigMatchResult {
            file_path: PathBuf::from(std::ffi::OsString::from_vec(filename)),
            ttc_index: ttc_index as u32,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    /// A FontConfig that has one font for each name.
    #[derive(Default)]
    struct FakeFontConfig {
        // (parameter, font name) -> first font.
        fonts: Vec<(FontConfigParameter, Vec<u8>, FontConfigFont)>,
        sysroot: Option<Vec<u8>>,
        openable: Vec<Vec<u8>>,
        queries: RefCell<Vec<(FontConfigParameter, Vec<u8>)>>,
    }

    impl FontConfigApi for FakeFontConfig {
        fn first_scalable_font(
            &self,
            parameter: FontConfigParameter,
            font_name: &[u8],
        ) -> Option<FontConfigFont> {
            self.queries
                .borrow_mut()
                .push((parameter, font_name.to_vec()));
            self.fonts
                .iter()
                .find(|(p, name, _)| *p == parameter && name == font_name)
                .map(|(_, _, font)| font.clone())
        }

        fn sysroot(&self) -> Option<Vec<u8>> {
            self.sysroot.clone()
        }

        fn can_open_file(&self, path: &[u8]) -> bool {
            self.openable.iter().any(|p| p == path)
        }
    }

    fn font(file: &str, index: Option<i32>) -> FontConfigFont {
        FontConfigFont {
            file: Some(file.as_bytes().to_vec()),
            index,
        }
    }

    #[test]
    fn postscript_name_is_tried_first() {
        let api = FakeFontConfig {
            fonts: vec![
                (
                    FontConfigParameter::PostScriptName,
                    b"Arial-Regular".to_vec(),
                    font("/fonts/arial.ttf", Some(0)),
                ),
                (
                    FontConfigParameter::FullName,
                    b"Arial-Regular".to_vec(),
                    font("/fonts/other.ttf", Some(0)),
                ),
            ],
            openable: vec![b"/fonts/arial.ttf".to_vec(), b"/fonts/other.ttf".to_vec()],
            ..Default::default()
        };
        let result = FontConfigLocalMatching::find_font_by_postscript_name_or_full_font_name(
            &api,
            b"Arial-Regular",
        );
        assert_eq!(
            result,
            Some(FontConfigMatchResult {
                file_path: PathBuf::from("/fonts/arial.ttf"),
                ttc_index: 0,
            })
        );
        // Only the PostScript name was queried.
        assert_eq!(
            *api.queries.borrow(),
            vec![(
                FontConfigParameter::PostScriptName,
                b"Arial-Regular".to_vec()
            )]
        );
    }

    #[test]
    fn falls_back_to_full_name() {
        let api = FakeFontConfig {
            fonts: vec![(
                FontConfigParameter::FullName,
                b"Arial Bold".to_vec(),
                font("/f/arialbd.otf", Some(2)),
            )],
            openable: vec![b"/f/arialbd.otf".to_vec()],
            ..Default::default()
        };
        let result = FontConfigLocalMatching::find_font_by_postscript_name_or_full_font_name(
            &api,
            b"Arial Bold",
        );
        assert_eq!(
            result,
            Some(FontConfigMatchResult {
                file_path: PathBuf::from("/f/arialbd.otf"),
                ttc_index: 2,
            })
        );
        assert_eq!(api.queries.borrow().len(), 2);
    }

    #[test]
    fn sysroot_is_prepended() {
        let api = FakeFontConfig {
            sysroot: Some(b"/sysroot".to_vec()),
            fonts: vec![(
                FontConfigParameter::FullName,
                b"Font".to_vec(),
                font("/usr/font.ttc", None),
            )],
            openable: vec![b"/sysroot/usr/font.ttc".to_vec()],
            ..Default::default()
        };
        let result =
            FontConfigLocalMatching::find_font_by_postscript_name_or_full_font_name(&api, b"Font");
        assert_eq!(
            result,
            Some(FontConfigMatchResult {
                file_path: PathBuf::from("/sysroot/usr/font.ttc"),
                ttc_index: 0,
            })
        );
    }

    #[test]
    fn non_utf8_name_is_refused_without_a_query() {
        let api = FakeFontConfig::default();
        let result = FontConfigLocalMatching::find_font_by_postscript_name_or_full_font_name(
            &api,
            &[0xff, 0xfe],
        );
        assert!(result.is_none());
        assert!(api.queries.borrow().is_empty());
    }

    #[test]
    fn missing_file_attribute_is_no_match() {
        let api = FakeFontConfig {
            fonts: vec![(
                FontConfigParameter::PostScriptName,
                b"X".to_vec(),
                FontConfigFont {
                    file: None,
                    index: Some(0),
                },
            )],
            ..Default::default()
        };
        assert!(
            FontConfigLocalMatching::find_font_by_postscript_name_or_full_font_name(&api, b"X")
                .is_none()
        );
    }

    #[test]
    fn non_sfnt_extension_is_refused() {
        let api = FakeFontConfig {
            fonts: vec![(
                FontConfigParameter::PostScriptName,
                b"Pcf".to_vec(),
                font("/f/font.pcf", Some(0)),
            )],
            openable: vec![b"/f/font.pcf".to_vec()],
            ..Default::default()
        };
        assert!(
            FontConfigLocalMatching::find_font_by_postscript_name_or_full_font_name(&api, b"Pcf")
                .is_none()
        );
    }

    #[test]
    fn uppercase_extensions_are_accepted_but_mixed_case_is_not() {
        let api = FakeFontConfig {
            fonts: vec![
                (
                    FontConfigParameter::PostScriptName,
                    b"Upper".to_vec(),
                    font("/f/UP.TTF", Some(0)),
                ),
                (
                    FontConfigParameter::PostScriptName,
                    b"Mixed".to_vec(),
                    font("/f/Mix.Ttf", Some(0)),
                ),
            ],
            openable: vec![b"/f/UP.TTF".to_vec(), b"/f/Mix.Ttf".to_vec()],
            ..Default::default()
        };
        assert!(
            FontConfigLocalMatching::find_font_by_postscript_name_or_full_font_name(&api, b"Upper")
                .is_some()
        );
        assert!(
            FontConfigLocalMatching::find_font_by_postscript_name_or_full_font_name(&api, b"Mixed")
                .is_none()
        );
    }

    #[test]
    fn unopenable_file_is_refused() {
        let api = FakeFontConfig {
            fonts: vec![(
                FontConfigParameter::PostScriptName,
                b"Gone".to_vec(),
                font("/f/gone.ttf", Some(0)),
            )],
            ..Default::default()
        };
        assert!(
            FontConfigLocalMatching::find_font_by_postscript_name_or_full_font_name(&api, b"Gone")
                .is_none()
        );
    }

    #[test]
    fn negative_index_is_refused() {
        let api = FakeFontConfig {
            fonts: vec![(
                FontConfigParameter::PostScriptName,
                b"Neg".to_vec(),
                font("/f/neg.ttc", Some(-1)),
            )],
            openable: vec![b"/f/neg.ttc".to_vec()],
            ..Default::default()
        };
        assert!(
            FontConfigLocalMatching::find_font_by_postscript_name_or_full_font_name(&api, b"Neg")
                .is_none()
        );
    }

    #[test]
    fn no_font_is_no_match() {
        let api = FakeFontConfig::default();
        assert!(
            FontConfigLocalMatching::find_font_by_postscript_name_or_full_font_name(
                &api, b"Nothing"
            )
            .is_none()
        );
    }
}
