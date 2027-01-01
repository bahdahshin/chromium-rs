// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/ime/constants.{h,cc}`.
//!
//! The C++ file defines `IME_DIR_STRING` as `input_methods` itself. The
//! choice between the Google Chrome paths and the Chromium paths is the
//! `GOOGLE_CHROME_BRANDING` build flag, which is a parameter here, so that both
//! branches can be tested.

/// `IME_DIR_STRING`, the directory name of the input methods.
pub const IME_DIR_STRING: &str = "input_methods";

/// `kInputMethodsDirName`.
pub const INPUT_METHODS_DIR_NAME: &str = IME_DIR_STRING;

/// `kBundledInputMethodsDirPath` in a Google Chrome build, where it is
/// `/usr/share/chromeos-assets/input_methods/input_tools`, and in a Chromium
/// build, where it is `/tmp/input_methods`.
pub fn bundled_input_methods_dir_path(google_chrome_branding: bool) -> &'static str {
    if google_chrome_branding {
        "/usr/share/chromeos-assets/input_methods/input_tools"
    } else {
        "/tmp/input_methods"
    }
}

/// `kUserInputMethodsDirPath` in a Google Chrome build, where it is
/// `/home/chronos/user/input_methods`, and in a Chromium build, where it is
/// `/tmp/input_methods`.
pub fn user_input_methods_dir_path(google_chrome_branding: bool) -> &'static str {
    if google_chrome_branding {
        "/home/chronos/user/input_methods"
    } else {
        "/tmp/input_methods"
    }
}

/// `kLanguageDataDirName`: `google` in a Google Chrome build, `data` in a
/// Chromium build.
pub fn language_data_dir_name(google_chrome_branding: bool) -> &'static str {
    if google_chrome_branding {
        "google"
    } else {
        "data"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn google_chrome_paths() {
        assert_eq!(
            bundled_input_methods_dir_path(true),
            "/usr/share/chromeos-assets/input_methods/input_tools"
        );
        assert_eq!(
            user_input_methods_dir_path(true),
            "/home/chronos/user/input_methods"
        );
        assert_eq!(language_data_dir_name(true), "google");
    }

    #[test]
    fn chromium_paths() {
        assert_eq!(bundled_input_methods_dir_path(false), "/tmp/input_methods");
        assert_eq!(user_input_methods_dir_path(false), "/tmp/input_methods");
        assert_eq!(language_data_dir_name(false), "data");
    }

    #[test]
    fn input_methods_dir_name_is_the_define() {
        assert_eq!(INPUT_METHODS_DIR_NAME, "input_methods");
    }
}
