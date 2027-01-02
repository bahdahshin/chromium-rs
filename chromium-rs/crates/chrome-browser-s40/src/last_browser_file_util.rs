// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/web_applications/chrome_pwa_launcher/last_browser_file_util.{h,cc}`,
//! with its unit test that does not need a profile.
//!
//! The "Last Browser" file holds the path of the last Chrome executable that
//! used a User Data directory. C++ writes the raw `FilePath::StringType` bytes,
//! which are UTF-16 on Windows. This port writes and reads UTF-16LE explicitly,
//! so the bytes match Windows on every platform. A path that is not valid
//! UTF-16 is decoded with replacement characters.

use std::fs;
use std::path::{Path, PathBuf};

/// `kLastBrowserFilename`: the name of the "Last Browser" file.
pub const LAST_BROWSER_FILENAME: &str = "Last Browser";

/// `MAX_PATH * sizeof(base::FilePath::CharType)` on Windows: `MAX_PATH` is 260
/// and a `CharType` is a UTF-16 unit.
const MAX_LAST_BROWSER_FILE_SIZE: u64 = 260 * 2;

/// `base::TrimString(path, " \n", TRIM_ALL)`.
fn trim_path(text: &str) -> &str {
    text.trim_matches(|c| c == ' ' || c == '\n')
}

/// `ReadChromePathFromLastBrowserFile(last_browser_file)`: reads the path of
/// the file. Returns an empty path if the file cannot be read, or is larger
/// than the maximum size.
pub fn read_chrome_path_from_last_browser_file(last_browser_file: &Path) -> PathBuf {
    let Ok(metadata) = fs::metadata(last_browser_file) else {
        return PathBuf::new();
    };
    if metadata.len() > MAX_LAST_BROWSER_FILE_SIZE {
        return PathBuf::new();
    }
    let Ok(data) = fs::read(last_browser_file) else {
        return PathBuf::new();
    };

    // Each pair of bytes is one UTF-16 unit. A trailing odd byte is dropped, as
    // `size / sizeof(CharType)` drops it.
    let units: Vec<u16> = data
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    let chrome_path = String::from_utf16_lossy(&units);
    PathBuf::from(trim_path(&chrome_path))
}

/// `WriteChromePathToLastBrowserFile(user_data_dir)`: writes the current
/// executable path to the Last Browser file in `user_data_dir`. Does nothing if
/// the executable path is unknown.
///
/// # Panics
///
/// Panics if `user_data_dir` is empty, or if the executable path is empty, as
/// the C++ `CHECK`s do.
pub fn write_chrome_path_to_last_browser_file(user_data_dir: &Path) {
    assert!(!user_data_dir.as_os_str().is_empty());
    let Ok(chrome_path) = std::env::current_exe() else {
        return;
    };
    let chrome_path_str = chrome_path.to_string_lossy();
    assert!(!chrome_path_str.is_empty());

    let bytes: Vec<u8> = chrome_path_str
        .encode_utf16()
        .flat_map(|unit| unit.to_le_bytes())
        .collect();
    // `base::WriteFile` returns nothing that the caller uses.
    let _ = fs::write(user_data_dir.join(LAST_BROWSER_FILENAME), bytes);
}

/// `GetLastBrowserFileFromWebAppDir(web_app_dir)`: the Last Browser file in the
/// great-grandparent directory of `web_app_dir`.
pub fn get_last_browser_file_from_web_app_dir(web_app_dir: &Path) -> PathBuf {
    dir_name(&dir_name(&dir_name(web_app_dir))).join(LAST_BROWSER_FILENAME)
}

/// `base::FilePath::DirName`: the parent of `path`. A path without a separator
/// gives `.`, and a root gives itself.
fn dir_name(path: &Path) -> PathBuf {
    if path.as_os_str().is_empty() {
        return PathBuf::from(".");
    }
    match path.parent() {
        Some(parent) if parent.as_os_str().is_empty() => PathBuf::from("."),
        Some(parent) => parent.to_path_buf(),
        None => path.to_path_buf(),
    }
}

#[cfg(test)]
mod tests {
    //! Port of `last_browser_file_util_unittest.cc`. The profile of the C++
    //! tests is a directory of its own here.

    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    use super::*;

    static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

    /// A directory under the temporary directory, removed when dropped. It
    /// stands in for `DIR_USER_DATA`, which the C++ test overrides.
    struct ScopedUserDataDir {
        path: PathBuf,
    }

    impl ScopedUserDataDir {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "chrome_browser_s40_last_browser_{}_{}",
                std::process::id(),
                NEXT_DIR.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir(&path).expect("create the user data directory");
            Self { path }
        }
    }

    impl Drop for ScopedUserDataDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    #[test]
    fn write_chrome_path_to_last_browser_file() {
        let user_data_dir = ScopedUserDataDir::new();
        super::write_chrome_path_to_last_browser_file(&user_data_dir.path);

        // The Last Browser file should contain the current executable path.
        let current_path = std::env::current_exe().expect("the executable path");
        assert_eq!(
            read_chrome_path_from_last_browser_file(&user_data_dir.path.join("Last Browser")),
            current_path
        );
    }

    #[test]
    fn read_returns_empty_path_for_missing_or_oversized_file() {
        let user_data_dir = ScopedUserDataDir::new();
        let missing = user_data_dir.path.join(LAST_BROWSER_FILENAME);
        assert_eq!(
            read_chrome_path_from_last_browser_file(&missing),
            PathBuf::new()
        );

        let oversized = user_data_dir.path.join("oversized");
        fs::write(
            &oversized,
            vec![b'a'; MAX_LAST_BROWSER_FILE_SIZE as usize + 1],
        )
        .expect("write the file");
        assert_eq!(
            read_chrome_path_from_last_browser_file(&oversized),
            PathBuf::new()
        );
    }

    #[test]
    fn get_last_browser_file_from_web_app_dir_goes_up_three_levels() {
        let web_app_dir = Path::new("User Data/Default/Web Applications/app_id");
        assert_eq!(
            get_last_browser_file_from_web_app_dir(web_app_dir),
            Path::new("User Data").join(LAST_BROWSER_FILENAME)
        );
    }

    /// Port of `WebAppDirHierarchyAsExpected`. The profile is a directory of its
    /// own, in place of `TestingProfile`. The web app directory of an app with an
    /// id is `<profile>/Web Applications/<name>`, where `<name>` is the
    /// `GenerateApplicationNameFromAppId` name `_crx_` followed by the id, as in
    /// `GetOsIntegrationResourcesDirectoryForApp`. The test checks that the app
    /// directory is two levels below the profile directory.
    #[test]
    fn web_app_dir_hierarchy_as_expected() {
        let profile = ScopedUserDataDir::new();
        let web_app_dir = profile.path.join("Web Applications").join("_crx_test");
        assert_eq!(dir_name(&dir_name(&web_app_dir)), profile.path);
    }

    #[test]
    fn get_last_browser_file_from_short_paths_as_base_dirname() {
        // `DirName` of a name without a separator is ".", and of "." is ".".
        assert_eq!(
            get_last_browser_file_from_web_app_dir(Path::new("app_id")),
            Path::new(".").join(LAST_BROWSER_FILENAME)
        );
        assert_eq!(
            get_last_browser_file_from_web_app_dir(Path::new("a/b")),
            Path::new(".").join(LAST_BROWSER_FILENAME)
        );
    }
}
