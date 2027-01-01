// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/extensions/api/image_writer_private/error_constants.{h,cc}`:
//! the error strings that the image writer API sends to extensions.

// General operation messages.
pub const ABORTED: &str = "ABORTED";
pub const NO_OPERATION_IN_PROGRESS: &str = "NO_OPERATION_IN_PROGRESS";
pub const OPERATION_ALREADY_IN_PROGRESS: &str = "OPERATION_ALREADY_IN_PROGRESS";
pub const UNSUPPORTED_OPERATION: &str = "UNSUPPORTED_OPERATION";

// Device listing errors
pub const DEVICE_LIST_ERROR: &str = "DEVICE_LIST_ERROR";

// File errors
pub const INVALID_FILE_ENTRY: &str = "FILE_INVALID";

// Download errors
pub const DOWNLOAD_CANCELLED: &str = "DOWNLOAD_CANCELLED";
pub const DOWNLOAD_HASH_ERROR: &str = "DOWNLOAD_HASH_MISMATCH";
pub const DOWNLOAD_INTERRUPTED: &str = "DOWNLOAD_INTERRUPTED";
pub const TEMP_DIR_ERROR: &str = "TEMP_DIR_CREATION_ERROR";
pub const TEMP_FILE_ERROR: &str = "TEMP_FILE_CREATION_ERROR";
pub const URL_INVALID: &str = "URL_INVALID";

// Unzip errors
pub const UNZIP_GENERIC_ERROR: &str = "UNZIP_ERROR";
pub const UNZIP_INVALID_ARCHIVE: &str = "UNZIP_INVALID_ARCHIVE";

// Write errors
pub const DEVICE_CLOSE_ERROR: &str = "DEVICE_CLOSE_FAILED";
pub const DEVICE_INVALID: &str = "DEVICE_INVALID";
pub const DEVICE_HASH_ERROR: &str = "DEVICE_HASH_ERROR";
pub const DEVICE_OPEN_ERROR: &str = "DEVICE_OPEN_ERROR";
pub const DEVICE_WRITE_ERROR: &str = "DEVICE_WRITE_ERROR";
pub const IMAGE_CLOSE_ERROR: &str = "IMAGE_CLOSE_FAILED";
pub const IMAGE_INVALID: &str = "IMAGE_INVALID";
pub const IMAGE_HASH_ERROR: &str = "IMAGE_HASH_ERROR";
pub const IMAGE_NOT_FOUND: &str = "IMAGE_NOT_FOUND";
pub const IMAGE_OPEN_ERROR: &str = "IMAGE_OPEN_ERROR";
pub const IMAGE_READ_ERROR: &str = "IMAGE_READ_ERROR";
pub const IMAGE_SIZE_ERROR: &str = "IMAGE_STAT_ERROR";
pub const UNMOUNT_VOLUMES_ERROR: &str = "UNMOUNT_VOLUMES_ERROR";

// Verification Errors
pub const HASH_READ_ERROR: &str = "HASH_READ_ERROR";
pub const VERIFICATION_FAILED: &str = "VERIFICATION_FAILED";

// Image burner catchall
pub const CHROMEOS_IMAGE_BURNER_ERROR: &str = "CHROMEOS_IMAGE_BURNER_ERROR";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_match_the_cpp_strings() {
        assert_eq!(ABORTED, "ABORTED");
        assert_eq!(NO_OPERATION_IN_PROGRESS, "NO_OPERATION_IN_PROGRESS");
        assert_eq!(
            OPERATION_ALREADY_IN_PROGRESS,
            "OPERATION_ALREADY_IN_PROGRESS"
        );
        assert_eq!(UNSUPPORTED_OPERATION, "UNSUPPORTED_OPERATION");
        assert_eq!(DEVICE_LIST_ERROR, "DEVICE_LIST_ERROR");
        assert_eq!(INVALID_FILE_ENTRY, "FILE_INVALID");
        assert_eq!(DOWNLOAD_CANCELLED, "DOWNLOAD_CANCELLED");
        assert_eq!(DOWNLOAD_HASH_ERROR, "DOWNLOAD_HASH_MISMATCH");
        assert_eq!(DOWNLOAD_INTERRUPTED, "DOWNLOAD_INTERRUPTED");
        assert_eq!(TEMP_DIR_ERROR, "TEMP_DIR_CREATION_ERROR");
        assert_eq!(TEMP_FILE_ERROR, "TEMP_FILE_CREATION_ERROR");
        assert_eq!(URL_INVALID, "URL_INVALID");
        assert_eq!(UNZIP_GENERIC_ERROR, "UNZIP_ERROR");
        assert_eq!(UNZIP_INVALID_ARCHIVE, "UNZIP_INVALID_ARCHIVE");
        assert_eq!(DEVICE_CLOSE_ERROR, "DEVICE_CLOSE_FAILED");
        assert_eq!(DEVICE_INVALID, "DEVICE_INVALID");
        assert_eq!(DEVICE_HASH_ERROR, "DEVICE_HASH_ERROR");
        assert_eq!(DEVICE_OPEN_ERROR, "DEVICE_OPEN_ERROR");
        assert_eq!(DEVICE_WRITE_ERROR, "DEVICE_WRITE_ERROR");
        assert_eq!(IMAGE_CLOSE_ERROR, "IMAGE_CLOSE_FAILED");
        assert_eq!(IMAGE_INVALID, "IMAGE_INVALID");
        assert_eq!(IMAGE_HASH_ERROR, "IMAGE_HASH_ERROR");
        assert_eq!(IMAGE_NOT_FOUND, "IMAGE_NOT_FOUND");
        assert_eq!(IMAGE_OPEN_ERROR, "IMAGE_OPEN_ERROR");
        assert_eq!(IMAGE_READ_ERROR, "IMAGE_READ_ERROR");
        assert_eq!(IMAGE_SIZE_ERROR, "IMAGE_STAT_ERROR");
        assert_eq!(UNMOUNT_VOLUMES_ERROR, "UNMOUNT_VOLUMES_ERROR");
        assert_eq!(HASH_READ_ERROR, "HASH_READ_ERROR");
        assert_eq!(VERIFICATION_FAILED, "VERIFICATION_FAILED");
        assert_eq!(CHROMEOS_IMAGE_BURNER_ERROR, "CHROMEOS_IMAGE_BURNER_ERROR");
    }
}
