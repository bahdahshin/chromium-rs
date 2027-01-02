// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui::clipboard_util`: helpers for writing clipboard data.
//!
//! The C++ functions use the global PNG codec and the global feature list. The
//! Rust functions take the codec backend and the feature list as arguments.

use chromium_base::feature::FeatureList;
use ui_base_s1::ui_base_features::WRITE_BOOKMARK_WITHOUT_TITLE;
use ui_gfx_codec_s1::png_codec::PngCodec;
use ui_gfx_codec_s1::skia::{SkBitmap, SkiaCodecs};

/// `ui::clipboard_util::BookmarkData`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BookmarkData {
    /// The title, as UTF-16 code units.
    pub title: Vec<u16>,
    /// The URL.
    pub url: String,
}

/// `EncodeBitmapToPng(bitmap)`: encodes `bitmap` to a PNG, with the fast
/// encoder. The result is empty when the encoder fails. This is an expensive
/// call: the caller must be on a sequence that allows long CPU work, which the
/// C++ `base::AssertLongCPUWorkAllowed()` checks and Rust does not.
pub fn encode_bitmap_to_png<B: SkiaCodecs>(backend: &B, bitmap: &SkBitmap) -> Vec<u8> {
    encode_bitmap_to_png_impl(backend, bitmap)
}

/// `EncodeBitmapToPngAcceptJank(bitmap)`: the same as [`encode_bitmap_to_png`]
/// without the long-CPU-work check. Use it only where jank is acceptable, such
/// as when writing to the clipboard from the UI thread.
pub fn encode_bitmap_to_png_accept_jank<B: SkiaCodecs>(backend: &B, bitmap: &SkBitmap) -> Vec<u8> {
    encode_bitmap_to_png_impl(backend, bitmap)
}

/// `EncodeBitmapToPngImpl`: the fast encoder keeps the transparency.
fn encode_bitmap_to_png_impl<B: SkiaCodecs>(backend: &B, bitmap: &SkBitmap) -> Vec<u8> {
    PngCodec::fast_encode_bgra_sk_bitmap(backend, bitmap, /*discard_transparency=*/ false)
        .unwrap_or_default()
}

/// `ShouldSkipBookmark(title, url)`: true when a bookmark with this title and
/// URL must not be written. A bookmark with no URL is always skipped. A bookmark
/// with no title is skipped unless `WriteBookmarkWithoutTitle` is enabled in
/// `features`.
pub fn should_skip_bookmark(features: &FeatureList, title: &[u16], url: &str) -> bool {
    url.is_empty() || (!features.is_enabled(&WRITE_BOOKMARK_WITHOUT_TITLE) && title.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bookmark_without_a_url_is_always_skipped() {
        let mut features = FeatureList::default();
        features.set_enabled(&WRITE_BOOKMARK_WITHOUT_TITLE, true);
        let title: Vec<u16> = "title".encode_utf16().collect();
        assert!(should_skip_bookmark(&features, &title, ""));
    }

    #[test]
    fn a_title_is_needed_unless_the_feature_is_on() {
        let title: Vec<u16> = "title".encode_utf16().collect();
        let mut features = FeatureList::default();
        features.set_enabled(&WRITE_BOOKMARK_WITHOUT_TITLE, false);
        assert!(should_skip_bookmark(&features, &[], "https://example.com"));
        assert!(!should_skip_bookmark(
            &features,
            &title,
            "https://example.com"
        ));
        features.set_enabled(&WRITE_BOOKMARK_WITHOUT_TITLE, true);
        assert!(!should_skip_bookmark(&features, &[], "https://example.com"));
    }
}
