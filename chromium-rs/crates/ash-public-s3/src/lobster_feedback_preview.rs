// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/public/cpp/lobster/lobster_feedback_preview.h` and `.cc`.

use std::collections::BTreeMap;

/// `ash::LobsterFeedbackPreview`: the fields of a feedback report and the
/// preview image.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LobsterFeedbackPreview {
    /// The fields, in key order, as `std::map` keeps them.
    pub fields: BTreeMap<String, String>,
    /// The image bytes. They are binary, so they are not text.
    pub preview_image_bytes: Vec<u8>,
}

impl LobsterFeedbackPreview {
    pub fn new(fields: BTreeMap<String, String>, preview_image_bytes: Vec<u8>) -> Self {
        Self {
            fields,
            preview_image_bytes,
        }
    }
}

/// The response: the preview, or the error text.
pub type LobsterFeedbackPreviewResponse = Result<LobsterFeedbackPreview, String>;

/// Runs with the response of the feedback preview request.
pub type LobsterPreviewFeedbackCallback = Box<dyn FnOnce(&LobsterFeedbackPreviewResponse)>;
