// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/manifest_icon_downloader.h`.

use std::rc::Rc;

use content_public_s1::global_routing_id::GlobalRenderFrameHostId;
use ui_gfx_s1::geometry::size::Size;
use url_s2::gurl::GURL;

/// `ManifestIconDownloader::Result`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum ManifestIconResult {
    /// `kNoImageFound` (`kMinValue`).
    NoImageFound = 0,
    /// `kIncorrectSize`.
    IncorrectSize = 1,
    /// `kSuccess` (`kMaxValue`).
    Success = 2,
}

/// `ManifestIconDownloader::kMinValue`.
pub const MIN_VALUE: ManifestIconResult = ManifestIconResult::NoImageFound;
/// `ManifestIconDownloader::kMaxValue`.
pub const MAX_VALUE: ManifestIconResult = ManifestIconResult::Success;

/// `ManifestIconDownloader::kMaxWidthToHeightRatio`.
pub const MAX_WIDTH_TO_HEIGHT_RATIO: i32 = 5;

/// `ManifestIconDownloader::IconFetchCallback`: a `base::OnceCallback` that gets
/// the fetched icon.
pub type IconFetchCallback<B> = Box<dyn FnOnce(&B)>;

/// `ManifestIconDownloader`. The class is not instantiated (`= delete`), and its
/// static functions are declared here. Their bodies are in a `.cc` file outside
/// this slice.
pub trait ManifestIconDownloader {
    /// `SkBitmap`. The decoded icon type of the embedder.
    type Bitmap;
    /// `content::WebContents`.
    type WebContents: ?Sized;

    /// `Download(web_contents, icon_url, ideal, minimum, maximum, callback,
    /// square_only, initiator, suppress_warnings)`.
    #[allow(clippy::too_many_arguments)]
    fn download(
        web_contents: Option<Rc<Self::WebContents>>,
        icon_url: &GURL,
        ideal_icon_size_in_px: i32,
        minimum_icon_size_in_px: i32,
        maximum_icon_size_in_px: i32,
        callback: IconFetchCallback<Self::Bitmap>,
        square_only: bool,
        initiator_frame_routing_id: GlobalRenderFrameHostId,
        suppress_warnings: bool,
    ) -> bool;
    /// `PadIconToSquare(icon, square_size)`.
    fn pad_icon_to_square(icon: &Self::Bitmap, square_size: i32) -> Self::Bitmap;
    /// `IsUsableIconSize(size, minimum_icon_size_in_px, pad_to_square)`.
    fn is_usable_icon_size(size: &Size, minimum_icon_size_in_px: i32, pad_to_square: bool) -> bool;
}
