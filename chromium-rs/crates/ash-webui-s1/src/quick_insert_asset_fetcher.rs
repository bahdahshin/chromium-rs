// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/quick_insert/quick_insert_asset_fetcher.h`: the interface.
//! The header has no `.cc`.
//!
//! The types that the C++ names and no crate has are associated types:
//! `network::SimpleURLLoader` ([`QuickInsertAssetFetcher::Loader`]),
//! `image_util::AnimationFrame` ([`QuickInsertAssetFetcher::Frame`]), `SkBitmap`
//! ([`QuickInsertAssetFetcher::Bitmap`]) and `base::File::Error`
//! ([`QuickInsertAssetFetcher::FileError`]).

use std::path::Path;

use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s1::image_skia::ImageSkia;
use url_s2::gurl::GURL;

/// `FetchFileThumbnailCallback`: gets the bitmap, which may be null, and the
/// error.
pub type FetchFileThumbnailCallback<B, E> = Box<dyn for<'a> FnOnce(Option<&'a B>, E)>;

/// `ash::QuickInsertAssetFetcher`.
pub trait QuickInsertAssetFetcher {
    /// `network::SimpleURLLoader`. Dropping it cancels its request.
    type Loader;
    /// `image_util::AnimationFrame`.
    type Frame;
    /// `SkBitmap`.
    type Bitmap: ?Sized;
    /// `base::File::Error`.
    type FileError;

    /// `FetchGifFromUrl`: fetches and decodes a gif from `url`. On success the
    /// decoded frames are passed to `callback`; otherwise `callback` gets an
    /// empty vector. `rank` is the index of the GIF in the results: the lower
    /// the rank, the higher its priority. If the returned loader is dropped
    /// before the request completes, the request is canceled and `callback` is
    /// not called.
    #[must_use]
    fn fetch_gif_from_url(
        &self,
        url: &GURL,
        rank: usize,
        callback: Box<dyn FnOnce(Vec<Self::Frame>)>,
    ) -> Option<Self::Loader>;

    /// `FetchGifPreviewImageFromUrl`: fetches and decodes the preview image of a
    /// gif from `url`. On success the image is passed to `callback`; otherwise
    /// `callback` gets an empty image. `rank` and cancellation work as in
    /// [`Self::fetch_gif_from_url`].
    #[must_use]
    fn fetch_gif_preview_image_from_url(
        &self,
        url: &GURL,
        rank: usize,
        callback: Box<dyn FnOnce(&ImageSkia)>,
    ) -> Option<Self::Loader>;

    /// `FetchFileThumbnail`: fetches the thumbnail of the file at `path` and
    /// calls `callback` with the result.
    fn fetch_file_thumbnail(
        &self,
        path: &Path,
        size: Size,
        callback: FetchFileThumbnailCallback<Self::Bitmap, Self::FileError>,
    );
}
