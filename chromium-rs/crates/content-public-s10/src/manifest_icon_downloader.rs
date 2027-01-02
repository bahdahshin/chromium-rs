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
/// static functions are declared here. `IsUsableIconSize` has its body here.
/// `Download` and `PadIconToSquare` are in a `.cc` file outside this slice, and
/// the embedder implements them.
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
    /// `IsUsableIconSize(size, minimum_icon_size_in_px, pad_to_square)`. A
    /// square icon of `longest_side` is usable when the longest side is at least
    /// the minimum. Otherwise the shortest side must be, and the ratio of the sides
    /// must not be more than [`MAX_WIDTH_TO_HEIGHT_RATIO`].
    fn is_usable_icon_size(size: &Size, minimum_icon_size_in_px: i32, pad_to_square: bool) -> bool {
        let longest_side = size.width().max(size.height());
        let shortest_side = size.width().min(size.height());
        if shortest_side <= 0 {
            return false;
        }
        // A padded icon ends up as `longest_side` x `longest_side`.
        let checked_side = if pad_to_square {
            longest_side
        } else {
            shortest_side
        };
        if checked_side < minimum_icon_size_in_px {
            return false;
        }
        (longest_side as f32 / shortest_side as f32) <= MAX_WIDTH_TO_HEIGHT_RATIO as f32
    }
}
