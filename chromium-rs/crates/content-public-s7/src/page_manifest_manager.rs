// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/page_manifest_manager.h`.
//!
//! The manifest type and the error type of a manifest request are associated
//! types: the `blink::Manifest` and `blink::mojom::RequestManifestError` of the
//! C++ are generated and defined in the renderer code, not in this slice.
//! `PageManifestManager::GetOrCreate` is not here: it takes the `Page`, which is
//! defined outside this slice.

use chromium_base::observers::Subscription;
use url_s2::gurl::GURL;

/// `PageManifestManager::ManifestCallbackList::CallbackType`: a one-shot callback for a manifest result.
pub type ManifestCallback<R> = Box<dyn FnOnce(&R)>;

/// `PageManifestManager::AllManifestsCallbackList::CallbackType`: a callback for every manifest result.
pub type ManifestSubscriber<R> = Box<dyn Fn(&R)>;

/// `content::PageManifestManager`: returns the current or the next
/// developer-specified manifest of a page, without the subscriber waiting for
/// the manifest URL to be specified.
pub trait PageManifestManager {
    /// `blink::Manifest`.
    type Manifest;

    /// `blink::mojom::RequestManifestErrorPtr`.
    type RequestManifestError;

    /// `PageManifestManager::ManifestResult`: the manifest, or the error of the
    /// request.
    type ManifestResult;

    /// `PageManifestManager::GetSpecifiedManifest`: the current or next
    /// developer-specified manifest, called asynchronously. Subscribing gives a
    /// `Subscription`, which unsubscribes when dropped.
    fn get_specified_manifest(
        &self,
        callback: ManifestCallback<Self::ManifestResult>,
    ) -> Subscription;

    /// `PageManifestManager::GetAllSpecifiedManifests`: every developer-specified
    /// manifest of the page. The callback is called synchronously for the current
    /// manifest, and asynchronously for later ones. It is not called when the
    /// manifest URL is removed.
    fn get_all_specified_manifests(
        &self,
        callback: ManifestSubscriber<Self::ManifestResult>,
    ) -> Subscription;

    /// `PageManifestManager::ParseManifestFromString`: parses the manifest with
    /// the renderer of the page, and validates it against `document_url` and
    /// `manifest_url`. `callback` gets `None` if the manifest is invalid, or if
    /// `document_url` is invalid or has an opaque origin.
    fn parse_manifest_from_string(
        &self,
        document_url: &GURL,
        manifest_url: &GURL,
        manifest_contents: &[u8],
        callback: Box<dyn FnOnce(Option<Self::Manifest>)>,
    );
}
