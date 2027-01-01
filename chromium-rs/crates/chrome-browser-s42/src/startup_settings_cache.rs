// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of chrome/browser/ash/locale/startup_settings_cache.{h,cc}.
//!
//! The C++ finds the directory through `ash::DIR_USER_DATA`. Here the caller
//! passes that directory.

use std::fs;
use std::path::{Path, PathBuf};

use chromium_base::value::{JsonOptions, Value};

const CACHE_FILENAME: &str = "startup_settings_cache.json";
const APP_LOCALE_KEY: &str = "app_locale";

/// `GetCacheFilePath`: the cache file in the user data directory.
fn cache_file_path(user_data_dir: &Path) -> PathBuf {
    user_data_dir.join(CACHE_FILENAME)
}

/// Returns the app locale that was cached in `user_data_dir`. Returns the empty
/// string when the file is missing, cannot be read or parsed, or has no string
/// under the key. A top-level value that is not a dictionary is also read as
/// empty.
pub fn read_app_locale(user_data_dir: &Path) -> String {
    let Ok(bytes) = fs::read(cache_file_path(user_data_dir)) else {
        return String::new();
    };
    let Ok(input) = String::from_utf8(bytes) else {
        return String::new();
    };
    let Some(settings) = Value::from_json_with(&input, JsonOptions::CHROMIUM_EXTENSIONS) else {
        return String::new();
    };
    // The locale is already an "actual locale", so it is not converted again.
    settings
        .as_dict()
        .and_then(|dict| dict.get(APP_LOCALE_KEY))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

/// Caches `app_locale` in `user_data_dir`. Errors are ignored, as the C++ does
/// while the browser shuts down.
pub fn write_app_locale(user_data_dir: &Path, app_locale: &str) {
    let settings = Value::Dict(
        [(APP_LOCALE_KEY.to_owned(), Value::from(app_locale))]
            .into_iter()
            .collect(),
    );
    let _ = fs::write(cache_file_path(user_data_dir), settings.to_json());
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// A fresh directory for one test. Tests run on several threads, so each
    /// one has its own name.
    fn test_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "startup_settings_cache_{}_{name}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::create_dir_all(&dir);
        dir
    }

    #[test]
    fn round_trip() {
        let dir = test_dir("round_trip");
        write_app_locale(&dir, "foo");
        assert_eq!("foo", read_app_locale(&dir));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_file_reads_empty() {
        let dir = test_dir("missing_file");
        assert_eq!("", read_app_locale(&dir));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn reads_file_with_comments_and_trailing_text() {
        let dir = test_dir("comments");
        let text = "// cached by the browser\n{\"app_locale\": \"en-US\"}";
        assert!(fs::write(dir.join(CACHE_FILENAME), text).is_ok());
        assert_eq!("en-US", read_app_locale(&dir));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn unparseable_or_wrong_type_reads_empty() {
        let dir = test_dir("wrong_type");
        assert!(fs::write(dir.join(CACHE_FILENAME), "{\"app_locale\": 5").is_ok());
        assert_eq!("", read_app_locale(&dir));
        assert!(fs::write(dir.join(CACHE_FILENAME), "{\"app_locale\": 5}").is_ok());
        assert_eq!("", read_app_locale(&dir));
        assert!(fs::write(dir.join(CACHE_FILENAME), "[\"app_locale\"]").is_ok());
        assert_eq!("", read_app_locale(&dir));
        let _ = fs::remove_dir_all(&dir);
    }
}
