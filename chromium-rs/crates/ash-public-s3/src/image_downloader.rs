// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/public/cpp/image_downloader.h` and `.cc`.

use components_user_manager_s1::account_id::AccountId;
use net_http_s1::http_request_headers::HttpRequestHeaders;
use net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag;
use ui_gfx_s1::image_skia::ImageSkia;
use url_s2::gurl::GURL;

/// `ImageDownloader::DownloadCallback`. It runs with the downloaded image, or
/// with an empty image when the download fails.
pub type DownloadCallback = Box<dyn FnOnce(&ImageSkia)>;

/// Downloads images in ash. The implementation registers itself with
/// `register()` and calls `unregister()` when it is dropped.
pub trait ImageDownloader {
    /// Downloads the image found at `url` for the primary profile. When it
    /// is done, `callback` runs with the image.
    fn download(
        &self,
        url: &GURL,
        annotation_tag: &NetworkTrafficAnnotationTag,
        account_id: &AccountId,
        callback: DownloadCallback,
    );

    /// Like `download`, and sends `additional_headers` with the request.
    fn download_with_headers(
        &self,
        url: &GURL,
        annotation_tag: &NetworkTrafficAnnotationTag,
        account_id: &AccountId,
        additional_headers: &HttpRequestHeaders,
        callback: DownloadCallback,
    );
}

interface_singleton!(ImageDownloader, INSTANCE, debug_assert);
