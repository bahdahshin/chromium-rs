// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/ime/constants.{h,cc}`.
//!
//! The C++ builds two paths from the macro `IME_DIR_STRING`, which is set in
//! the build files. Those are not in the source tree, so the directory name is
//! a parameter of the functions below instead of a constant. The C++ chooses
//! the language data directory by `GOOGLE_CHROME_BRANDING`, which is also a
//! parameter here.

/// `kInputMethodsDirName`: the value of `IME_DIR_STRING`.
pub fn input_methods_dir_name(ime_dir_string: &str) -> &str {
    ime_dir_string
}

/// `kBundledInputMethodsDirPath` in a Google Chrome build, where it is
/// `/usr/share/chromeos-assets/input_methods/input_tools`, and in a Chromium
/// build, where it is `/tmp/<IME_DIR_STRING>`.
pub fn bundled_input_methods_dir_path(
    google_chrome_branding: bool,
    ime_dir_string: &str,
) -> String {
    if google_chrome_branding {
        "/usr/share/chromeos-assets/input_methods/input_tools".to_owned()
    } else {
        format!("/tmp/{ime_dir_string}")
    }
}

/// `kUserInputMethodsDirPath` in a Google Chrome build, where it is
/// `/home/chronos/user/<IME_DIR_STRING>`, and in a Chromium build, where it is
/// `/tmp/<IME_DIR_STRING>`.
pub fn user_input_methods_dir_path(google_chrome_branding: bool, ime_dir_string: &str) -> String {
    if google_chrome_branding {
        format!("/home/chronos/user/{ime_dir_string}")
    } else {
        format!("/tmp/{ime_dir_string}")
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
            bundled_input_methods_dir_path(true, "ime"),
            "/usr/share/chromeos-assets/input_methods/input_tools"
        );
        assert_eq!(
            user_input_methods_dir_path(true, "ime"),
            "/home/chronos/user/ime"
        );
        assert_eq!(language_data_dir_name(true), "google");
    }

    #[test]
    fn chromium_paths() {
        assert_eq!(bundled_input_methods_dir_path(false, "ime"), "/tmp/ime");
        assert_eq!(user_input_methods_dir_path(false, "ime"), "/tmp/ime");
        assert_eq!(language_data_dir_name(false), "data");
        assert_eq!(input_methods_dir_name("ime"), "ime");
    }
}
