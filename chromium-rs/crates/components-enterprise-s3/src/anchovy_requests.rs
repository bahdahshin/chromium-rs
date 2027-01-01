// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/manta/anchovy/anchovy_requests.{h,cc}`.

/// `kResultsByTagKey`: the key of the per-tag lists in a batched response.
pub const RESULTS_BY_TAG_KEY: &str = "results_by_tag";

/// `kMaxBatchSize`: the server's limit on images in one batched request.
pub const MAX_BATCH_SIZE: usize = 100;

pub const TYPE_PRIMARY_CAPTION: &str = "PRIMARY_CAPTION";
pub const TYPE_SECONDARY_CAPTION: &str = "SECONDARY_CAPTION";
pub const TYPE_CAPTION: &str = "CAPTION";
pub const TYPE_LABEL: &str = "LABEL";
pub const TYPE_OCR: &str = "OCR";
pub const TYPE_ICON: &str = "ICON";

/// One tagged image of a batched description request. The image bytes are
/// borrowed: they must outlive the serialization of the request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImageDescriptionBatchEntry<'a> {
    pub tag: String,
    pub image_bytes: &'a [u8],
}

impl<'a> ImageDescriptionBatchEntry<'a> {
    pub fn new(tag: String, image_bytes: &'a [u8]) -> Self {
        Self { tag, image_bytes }
    }
}

/// Groups images that share one `lang_tag` into one request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImageDescriptionBatchRequest<'a> {
    pub lang_tag: String,
    pub images: Vec<ImageDescriptionBatchEntry<'a>>,
}

impl ImageDescriptionBatchRequest<'_> {
    pub fn new(lang_tag: String) -> Self {
        Self {
            lang_tag,
            images: Vec::new(),
        }
    }
}
