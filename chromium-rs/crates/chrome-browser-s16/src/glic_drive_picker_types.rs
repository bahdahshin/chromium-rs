// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/glic/host/glic_drive_picker_types.{h,cc}`.

/// `glic::GlicDrivePickerError`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GlicDrivePickerError {
    Unknown,
    WebSessionSignedOut,
    ChromeSignInRequired,
    AccountMismatch,
    AlreadyActive,
    NoAnchorWindow,
    LoadFailed,
    DisabledByPolicy,
    Unsupported,
}

/// `glic::GlicDriveFileSelection`. The special members of C++ are the
/// defaults of Rust.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GlicDriveFileSelection {
    pub id: String,
    pub title: String,
    pub mime_type: String,
    pub size_bytes: u64,
    pub resource_key: Option<String>,
    pub video_duration_sec: Option<f64>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_selection_is_empty() {
        let selection = GlicDriveFileSelection::default();
        assert_eq!(selection.size_bytes, 0);
        assert_eq!(selection.resource_key, None);
        assert_eq!(selection.video_duration_sec, None);
        assert_eq!(selection, selection.clone());
    }
}
