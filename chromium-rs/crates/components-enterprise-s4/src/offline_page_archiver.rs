// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/offline_pages/core/offline_page_archiver.h` and `.cc`:
//! the interface of the classes that archive a page for offline use.
//!
//! The embedder implements [`OfflinePageArchiver`]. The C++ `WebContents` is
//! the associated type `WebContents`, because the content trait has its own
//! associated types.

use std::path::{Path, PathBuf};

use url_s2::gurl::GURL;

/// `OfflinePageArchiver::ArchiverResult`. The values follow the C++ order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArchiverResult {
    /// The archive was created.
    SuccessfullyCreated = 0,
    /// The archive cannot be saved: the device is full.
    ErrorDeviceFull = 1,
    /// The caller canceled the request.
    ErrorCanceled = 2,
    /// The content to archive is not available.
    ErrorContentUnavailable = 3,
    /// Creating the archive failed.
    ErrorArchiveCreationFailed = 4,
    /// The page should not be archived, such as an NTP or a file URL.
    ErrorSkipped = 5,
    /// The digest could not be computed.
    ErrorDigestCalculationFailed = 6,
}

/// `OfflinePageArchiver::CreateArchiveParams`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CreateArchiveParams {
    /// The offline page namespace of the archive to create.
    pub name_space: String,
    /// Whether to remove a popup overlay that hides the page content.
    pub remove_popup_overlay: bool,
}

impl CreateArchiveParams {
    /// The explicit constructor, with `remove_popup_overlay` false.
    pub fn new(name_space: &str) -> Self {
        Self {
            name_space: name_space.to_owned(),
            remove_popup_overlay: false,
        }
    }
}

/// `OfflinePageArchiver::CreateArchiveCallback`. The arguments after the
/// result are set only when the archive was created: URL, file path, title
/// (UTF-16, as `std::u16string`), file size and digest. The digest is binary.
pub type CreateArchiveCallback =
    Box<dyn FnOnce(ArchiverResult, GURL, PathBuf, Vec<u16>, i64, Vec<u8>)>;

/// `offline_pages::OfflinePageArchiver`.
pub trait OfflinePageArchiver {
    /// `content::WebContents` of the page to archive.
    type WebContents: ?Sized;

    /// Starts creating the archive in `archives_dir` with `create_archive_params`.
    /// `callback` runs with the result once the archive is created.
    fn create_archive(
        &self,
        archives_dir: &Path,
        create_archive_params: &CreateArchiveParams,
        web_contents: &Self::WebContents,
        callback: CreateArchiveCallback,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_archive_params_new_keeps_namespace_and_clears_popup_flag() {
        let params = CreateArchiveParams::new("ns");
        assert_eq!("ns", params.name_space);
        assert!(!params.remove_popup_overlay);
    }

    #[test]
    fn archiver_result_values_follow_the_cpp_order() {
        assert_eq!(0, ArchiverResult::SuccessfullyCreated as i32);
        assert_eq!(5, ArchiverResult::ErrorSkipped as i32);
        assert_eq!(6, ArchiverResult::ErrorDigestCalculationFailed as i32);
    }
}
