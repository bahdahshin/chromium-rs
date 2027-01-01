// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/profiles/profile_downloader_delegate.h`.
//!
//! `signin::IdentityManager`, `network::mojom::URLLoaderFactory` and
//! `ProfileDownloader` are in other crates or in no crate of this tree. They
//! are associated types of the trait. The C++ pointers are references here, so
//! they cannot be null.

use url_s2::gurl::GURL;

/// `ProfileDownloaderDelegate::FailureReason`: the error codes that
/// `OnProfileDownloadFailure` receives.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FailureReason {
    /// Cannot fetch OAuth2 token.
    TokenError,
    /// Network failure while downloading profile.
    NetworkError,
    /// Service returned an error or malformed reply.
    ServiceError,
    /// Cannot decode fetched image.
    ImageDecodeFailed,
    /// The profile picture URL is invalid.
    InvalidProfilePictureUrl,
}

/// `ProfileDownloaderDelegate`: the calls that a profile downloader makes on its
/// delegate.
pub trait ProfileDownloaderDelegate {
    /// `signin::IdentityManager`.
    type IdentityManager: ?Sized;
    /// `network::mojom::URLLoaderFactory`.
    type UrlLoaderFactory: ?Sized;
    /// `ProfileDownloader`.
    type ProfileDownloader: ?Sized;

    /// Whether the delegate needs the profile picture to be downloaded.
    fn needs_profile_picture(&self) -> bool;

    /// The desired side length of the profile image. If 0, the image of the
    /// originally uploaded size is returned.
    fn get_desired_image_side_length(&self) -> i32;

    /// The cached URL. If the cached URL matches the new image URL the image
    /// is not downloaded. An empty URL means there is no cached URL.
    fn get_cached_picture_url(&self) -> &GURL;

    /// The identity manager associated with this download request.
    fn get_identity_manager(&mut self) -> &mut Self::IdentityManager;

    /// The URL loader factory to use for this download request.
    fn get_url_loader_factory(&mut self) -> &mut Self::UrlLoaderFactory;

    /// Called when the profile download has completed successfully. The
    /// delegate can query the downloader for the picture and the full name.
    fn on_profile_download_success(&mut self, downloader: &mut Self::ProfileDownloader);

    /// Called when the profile download has failed.
    fn on_profile_download_failure(
        &mut self,
        downloader: &mut Self::ProfileDownloader,
        reason: FailureReason,
    );
}
