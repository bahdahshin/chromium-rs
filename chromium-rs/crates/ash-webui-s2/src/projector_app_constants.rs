// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/webui/projector_app/public/cpp/projector_app_constants.{h,cc}`.
//!
//! `base::FilePath::CharType` is `char` on Linux, so the file name constants
//! are `&str`.

/// `kChromeUIProjectorAppHost`.
pub const CHROME_UI_PROJECTOR_APP_HOST: &str = "projector";

/// `kChromeUIProjectorAnnotatorHost`.
pub const CHROME_UI_PROJECTOR_ANNOTATOR_HOST: &str = "projector-annotator";

/// `kChromeUIUntrustedProjectorUrl`.
pub const CHROME_UI_UNTRUSTED_PROJECTOR_URL: &str = "chrome-untrusted://projector/";

/// `kChromeUITrustedProjectorSwaAppIdDeprecated`.
pub const CHROME_UI_TRUSTED_PROJECTOR_SWA_APP_ID_DEPRECATED: &str =
    "nblbgfbmjfjaeonhjnbbkabkdploocij";

/// `kChromeUIUntrustedAnnotatorUrl`.
pub const CHROME_UI_UNTRUSTED_ANNOTATOR_URL: &str = "chrome-untrusted://projector-annotator/";

/// `kProjectorMetadataFileExtension`.
pub const PROJECTOR_METADATA_FILE_EXTENSION: &str = ".projector";

/// `kProjectorV2MetadataFileExtension`.
pub const PROJECTOR_V2_METADATA_FILE_EXTENSION: &str = ".screencast";

/// `kProjectorMediaFileExtension`.
pub const PROJECTOR_MEDIA_FILE_EXTENSION: &str = ".webm";

/// `kProjectorMediaMimeType`.
pub const PROJECTOR_MEDIA_MIME_TYPE: &str = "video/webm";

/// `kScreencastDefaultThumbnailFileName`.
pub const SCREENCAST_DEFAULT_THUMBNAIL_FILE_NAME: &str = "thumbnail.png";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_match_cpp() {
        assert_eq!(CHROME_UI_PROJECTOR_APP_HOST, "projector");
        assert_eq!(CHROME_UI_PROJECTOR_ANNOTATOR_HOST, "projector-annotator");
        assert_eq!(
            CHROME_UI_UNTRUSTED_PROJECTOR_URL,
            "chrome-untrusted://projector/"
        );
        assert_eq!(
            CHROME_UI_TRUSTED_PROJECTOR_SWA_APP_ID_DEPRECATED,
            "nblbgfbmjfjaeonhjnbbkabkdploocij"
        );
        assert_eq!(
            CHROME_UI_UNTRUSTED_ANNOTATOR_URL,
            "chrome-untrusted://projector-annotator/"
        );
        assert_eq!(PROJECTOR_METADATA_FILE_EXTENSION, ".projector");
        assert_eq!(PROJECTOR_V2_METADATA_FILE_EXTENSION, ".screencast");
        assert_eq!(PROJECTOR_MEDIA_FILE_EXTENSION, ".webm");
        assert_eq!(PROJECTOR_MEDIA_MIME_TYPE, "video/webm");
        assert_eq!(SCREENCAST_DEFAULT_THUMBNAIL_FILE_NAME, "thumbnail.png");
    }
}
