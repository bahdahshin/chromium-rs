// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/drive/file_system_core_util.{h,cc}`.
//!
//! The `.gdoc` files are small JSON files. `LOG(WARNING)` messages are not
//! ported.

use std::path::Path;

use chromium_base::value::{JsonOptions, Value};
use url_s2::gurl::GURL;

/// The local ID of the "drive" directory, which is fixed.
pub const DRIVE_GRAND_ROOT_LOCAL_ID: &str = "<drive>";
/// The local ID of the "drive/other" directory, which is fixed.
pub const DRIVE_OTHER_DIR_LOCAL_ID: &str = "<other>";
/// The local ID of the "drive/team_drives" directory, which is fixed.
pub const DRIVE_TEAM_DRIVES_DIR_LOCAL_ID: &str = "<team_drives>";
/// The local ID of the "drive/Computers" directory, which is fixed.
pub const DRIVE_COMPUTERS_DIR_LOCAL_ID: &str = "<computers>";
/// The local ID of the "drive/trash" directory, which is fixed.
pub const DRIVE_TRASH_DIR_LOCAL_ID: &str = "<trash>";

// The directory names of the Google Drive file system tree. The names are used
// in URLs of the file manager, so users see them.
pub const DRIVE_GRAND_ROOT_DIR_NAME: &str = "drive";
pub const DRIVE_MY_DRIVE_ROOT_DIR_NAME: &str = "root";
pub const DRIVE_OTHER_DIR_NAME: &str = "other";
pub const DRIVE_TEAM_DRIVES_DIR_NAME: &str = "team_drives";
pub const DRIVE_COMPUTERS_DIR_NAME: &str = "Computers";
pub const DRIVE_TRASH_DIR_NAME: &str = "trash";

/// The `team_drive_id` that stands for the default corpus of the user.
pub const TEAM_DRIVE_ID_DEFAULT_CORPUS: &str = "";

/// The largest `.gdoc` file that is read. A larger file is not a `.gdoc` file.
const MAX_GDOC_SIZE: u64 = 4096;

/// `GetDriveGrandRootPath()`: the top root of the pseudo tree.
pub fn get_drive_grand_root_path() -> &'static Path {
    Path::new(DRIVE_GRAND_ROOT_DIR_NAME)
}

/// `ConvertChangestampToStartPageToken(changestamp)`: the start page token that
/// follows the changestamp, which must not be negative.
pub fn convert_changestamp_to_start_page_token(changestamp: i64) -> String {
    debug_assert!(0 <= changestamp);
    changestamp.wrapping_add(1).to_string()
}

/// A type whose objects must be destroyed by `destroy()` before they are dropped.
pub trait Destroy {
    /// `Destroy()`.
    fn destroy(&mut self);
}

/// `DestroyHelper::operator()`: calls `destroy()` on an object that is not null.
pub fn destroy_helper<T: Destroy>(object: Option<&mut T>) {
    if let Some(object) = object {
        object.destroy();
    }
}

/// Reads the string stored under `key` in a `.gdoc` file, which is a JSON object.
/// Returns an empty string if the file is missing, is too large, is not a JSON
/// object, or has no string under `key`.
fn read_string_from_gdoc_file(file_path: &Path, key: &str) -> String {
    // The size is checked before the file is read.
    let Ok(metadata) = std::fs::metadata(file_path) else {
        return String::new();
    };
    if metadata.len() > MAX_GDOC_SIZE {
        return String::new();
    }
    let Ok(bytes) = std::fs::read(file_path) else {
        return String::new();
    };
    // The JSON reader accepts only valid UTF-8.
    let Ok(text) = std::str::from_utf8(&bytes) else {
        return String::new();
    };
    let Some(root_value) = Value::from_json_with(text, JsonOptions::CHROMIUM_EXTENSIONS) else {
        return String::new();
    };
    root_value
        .as_dict()
        .and_then(|dict| dict.get(key))
        .and_then(Value::as_str)
        .map(str::to_owned)
        .unwrap_or_default()
}

/// `ReadUrlFromGDocFile(file_path)`: the URL stored in a `.gdoc` file. An empty
/// string is read if there is none, which gives an invalid URL.
pub fn read_url_from_gdoc_file(file_path: &Path) -> GURL {
    url_parse_s1::gurl(&read_string_from_gdoc_file(file_path, "url"))
}

/// `ReadResourceIdFromGDocFile(file_path)`: the resource ID stored in a `.gdoc`
/// file, or an empty string.
pub fn read_resource_id_from_gdoc_file(file_path: &Path) -> String {
    read_string_from_gdoc_file(file_path, "resource_id")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file in the temporary folder, removed when the test ends.
    struct TempFile(std::path::PathBuf);

    impl TempFile {
        fn new(name: &str, content: &[u8]) -> Self {
            let path = std::env::temp_dir().join(format!(
                "components_mirroring_s1_gdoc_{}_{}",
                std::process::id(),
                name
            ));
            std::fs::write(&path, content).expect("write the test file");
            Self(path)
        }
    }

    impl Drop for TempFile {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    struct Counter {
        destroyed: u32,
    }

    impl Destroy for Counter {
        fn destroy(&mut self) {
            self.destroyed += 1;
        }
    }

    #[test]
    fn grand_root_path_is_drive() {
        assert_eq!(Path::new("drive"), get_drive_grand_root_path());
    }

    #[test]
    fn changestamp_converts_to_the_next_token() {
        assert_eq!("1", convert_changestamp_to_start_page_token(0));
        assert_eq!("1235", convert_changestamp_to_start_page_token(1234));
    }

    #[test]
    fn destroy_helper_destroys_only_objects_that_exist() {
        let mut counter = Counter { destroyed: 0 };
        destroy_helper(Some(&mut counter));
        destroy_helper::<Counter>(None);
        assert_eq!(1, counter.destroyed);
    }

    #[test]
    fn reads_url_and_resource_id_from_a_gdoc_file() {
        let file = TempFile::new(
            "good.gdoc",
            br#"{"url": "https://docs.example/d/abc", "resource_id": "document:abc"}"#,
        );
        assert_eq!(
            b"https://docs.example/d/abc".as_slice(),
            read_url_from_gdoc_file(&file.0).spec()
        );
        assert_eq!("document:abc", read_resource_id_from_gdoc_file(&file.0));
    }

    #[test]
    fn reads_a_gdoc_file_with_chromium_json_extensions() {
        // The C++ deserializer uses JSON_PARSE_CHROMIUM_EXTENSIONS, which allows
        // comments.
        let file = TempFile::new(
            "comment.gdoc",
            b"/* written by the client */ {\"resource_id\": \"document:abc\"}",
        );
        assert_eq!("document:abc", read_resource_id_from_gdoc_file(&file.0));
    }

    #[test]
    fn missing_keys_give_empty_values() {
        let file = TempFile::new("no_keys.gdoc", br#"{"other": "x", "resource_id": 7}"#);
        assert_eq!("", read_resource_id_from_gdoc_file(&file.0));
        assert!(!read_url_from_gdoc_file(&file.0).is_valid());
    }

    #[test]
    fn a_file_that_is_not_a_json_object_gives_empty_values() {
        let file = TempFile::new("list.gdoc", br#"["url", "x"]"#);
        assert_eq!("", read_resource_id_from_gdoc_file(&file.0));
        let invalid = TempFile::new("broken.gdoc", b"{\"resource_id\": ");
        assert_eq!("", read_resource_id_from_gdoc_file(&invalid.0));
        let not_utf8 = TempFile::new("bytes.gdoc", b"{\"resource_id\": \"\xff\"}");
        assert_eq!("", read_resource_id_from_gdoc_file(&not_utf8.0));
    }

    #[test]
    fn a_file_larger_than_the_limit_is_not_read() {
        let mut content = br#"{"resource_id": "abc", "pad": ""#.to_vec();
        content.extend(std::iter::repeat_n(b' ', 4096));
        content.extend_from_slice(b"\"}");
        let file = TempFile::new("large.gdoc", &content);
        assert_eq!("", read_resource_id_from_gdoc_file(&file.0));
    }

    #[test]
    fn a_missing_file_gives_empty_values() {
        let path = std::env::temp_dir().join("components_mirroring_s1_no_such_gdoc");
        assert_eq!("", read_resource_id_from_gdoc_file(&path));
        assert!(!read_url_from_gdoc_file(&path).is_valid());
    }
}
