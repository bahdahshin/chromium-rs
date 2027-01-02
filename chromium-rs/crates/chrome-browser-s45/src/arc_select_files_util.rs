// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/arc/fileapi/arc_select_files_util.{h,cc}`.

use storage_browser_s1::file_path::FilePath;

/// The Android file pickers that are left out.
const PACKAGES_TO_EXCLUDE: [&str; 2] = [
    // Default Android file picker.
    "com.android.documentsui",
    // Google Drive picker.
    "com.google.android.apps.docs",
];

/// The root of the file paths that stand for Android activities.
const ANDROID_ACTIVITY_FILE_PATH_ROOT: &str = "/special/android-activity";

/// `arc::IsPickerPackageToExclude`: whether `picker_package` is one of the
/// packages to leave out, ignoring ASCII case.
#[must_use]
pub fn is_picker_package_to_exclude(picker_package: &str) -> bool {
    PACKAGES_TO_EXCLUDE
        .iter()
        .any(|package| picker_package.eq_ignore_ascii_case(package))
}

/// `RE2::FullMatch(text, "[a-zA-Z0-9_.]+[a-zA-Z0-9_]")`: at least two
/// characters of the class, and the last one is not a dot.
fn is_activity_name_sane(text: &str) -> bool {
    let bytes = text.as_bytes();
    let in_class = |b: u8| b.is_ascii_alphanumeric() || b == b'_' || b == b'.';
    match bytes.split_last() {
        Some((&last, rest)) => {
            !rest.is_empty() && last != b'.' && rest.iter().all(|&b| in_class(b)) && in_class(last)
        }
        None => false,
    }
}

/// `arc::ConvertAndroidActivityToFilePath`. Returns an empty path if either
/// name is not sane.
#[must_use]
pub fn convert_android_activity_to_file_path(package_name: &str, activity_name: &str) -> FilePath {
    if !is_activity_name_sane(package_name) {
        eprintln!("Invalid package name: {package_name}");
        return FilePath::new();
    }
    if !is_activity_name_sane(activity_name) {
        eprintln!("Invalid activity name: {activity_name}");
        return FilePath::new();
    }
    FilePath::from_utf8_unsafe(ANDROID_ACTIVITY_FILE_PATH_ROOT)
        .append(package_name.as_bytes())
        .append(activity_name.as_bytes())
}

/// `arc::ConvertFilePathToAndroidActivity`: the part of `file_path` below the
/// activity root, such as `package/.Activity`. Empty when `file_path` is not
/// below the root.
#[must_use]
pub fn convert_file_path_to_android_activity(file_path: &FilePath) -> Vec<u8> {
    let root = FilePath::from_utf8_unsafe(ANDROID_ACTIVITY_FILE_PATH_ROOT);
    if !root.is_parent(file_path) {
        return Vec::new();
    }
    let root_depth = root.get_components().len();
    let mut result = FilePath::new();
    for component in file_path.get_components().iter().skip(root_depth) {
        result = result.append(component);
    }
    result.value().to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_picker_package_to_exclude_cases() {
        assert!(is_picker_package_to_exclude("com.android.documentsui"));
        assert!(is_picker_package_to_exclude("com.google.android.apps.docs"));
        assert!(is_picker_package_to_exclude("COM.ANDROID.DOCUMENTSUI"));
        assert!(!is_picker_package_to_exclude("com.google.photos"));
    }

    #[test]
    fn convert_android_activity_to_file_path_cases() {
        assert_eq!(
            convert_android_activity_to_file_path("com.google.photos", ".PickerActivity").value(),
            b"/special/android-activity/com.google.photos/.PickerActivity"
        );
        // Invalid inputs.
        assert!(convert_android_activity_to_file_path(".", ".").is_empty());
        assert!(convert_android_activity_to_file_path("..", "..").is_empty());
        assert!(
            convert_android_activity_to_file_path("contains/slash", "contains/slash").is_empty()
        );
        assert!(convert_android_activity_to_file_path("com.google.photos", "a.").is_empty());
        assert!(convert_android_activity_to_file_path("com.google.photos", "").is_empty());
    }

    #[test]
    fn convert_file_path_to_android_activity_cases() {
        assert_eq!(
            convert_file_path_to_android_activity(&FilePath::from_utf8_unsafe(
                "/special/android-activity/com.google.photos/.PickerActivity"
            )),
            b"com.google.photos/.PickerActivity"
        );
        assert!(
            convert_file_path_to_android_activity(&FilePath::from_utf8_unsafe(
                "/com.google.photos/.PickerActivity"
            ))
            .is_empty()
        );
    }
}
