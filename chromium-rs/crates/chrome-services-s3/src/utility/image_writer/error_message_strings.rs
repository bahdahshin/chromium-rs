// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/utility/image_writer/error_message_strings.{h,cc}`.
//!
//! The C++ `extern const char[]` arrays are `&str` constants. `kUnmountVolumes`
//! is compiled only for macOS (`BUILDFLAG(IS_MAC)`), so it is not ported here.

/// `image_writer::error::kInvalidDevice`.
pub const INVALID_DEVICE: &str = "Invalid device path.";
/// `image_writer::error::kOpenDevice`.
pub const OPEN_DEVICE: &str = "Failed to open device.";
/// `image_writer::error::kOpenImage`.
pub const OPEN_IMAGE: &str = "Failed to open image.";
/// `image_writer::error::kOperationAlreadyInProgress`.
pub const OPERATION_ALREADY_IN_PROGRESS: &str = "Operation already in progress.";
/// `image_writer::error::kReadDevice`.
pub const READ_DEVICE: &str = "Failed to read device.";
/// `image_writer::error::kReadImage`.
pub const READ_IMAGE: &str = "Failed to read image.";
/// `image_writer::error::kWriteImage`.
pub const WRITE_IMAGE: &str = "Writing image to device failed.";
/// `image_writer::error::kVerificationFailed`.
pub const VERIFICATION_FAILED: &str = "Verification failed.";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_are_the_chromium_strings() {
        assert_eq!(INVALID_DEVICE, "Invalid device path.");
        assert_eq!(OPEN_DEVICE, "Failed to open device.");
        assert_eq!(OPEN_IMAGE, "Failed to open image.");
        assert_eq!(
            OPERATION_ALREADY_IN_PROGRESS,
            "Operation already in progress."
        );
        assert_eq!(READ_DEVICE, "Failed to read device.");
        assert_eq!(READ_IMAGE, "Failed to read image.");
        assert_eq!(WRITE_IMAGE, "Writing image to device failed.");
        assert_eq!(VERIFICATION_FAILED, "Verification failed.");
    }
}
