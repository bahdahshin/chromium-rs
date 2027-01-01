// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/page_content_annotations/core/page_content_extraction_types.h`
//! and `.cc`.

use std::rc::Rc;

use chromium_base::time::Time;
use chromium_proto::components::optimization_guide::proto::features::common_quality_data::AnnotatedPageContent;

/// `base::RefCountedData<AnnotatedPageContent>`: a shared, immutable page
/// content proto.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RefCountedAnnotatedPageContent {
    pub data: AnnotatedPageContent,
}

/// `page_content_annotations::ExtractedPageContentResult`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ExtractedPageContentResult {
    /// The AnnotatedPageContent proto that represents the page content. `None`
    /// is the null `scoped_refptr`.
    pub page_content: Option<Rc<RefCountedAnnotatedPageContent>>,
    /// The timestamp when the extraction is triggered.
    pub extraction_timestamp: Time,
    /// Whether the content is eligible for server upload.
    pub is_eligible_for_server_upload: bool,
    pub screenshot_data: Vec<u8>,
}

impl ExtractedPageContentResult {
    /// `ExtractedPageContentResult(scoped_refptr<...>, base::Time, bool,
    /// std::vector<uint8_t>)`.
    pub fn new(
        page_content: Option<Rc<RefCountedAnnotatedPageContent>>,
        extraction_timestamp: Time,
        is_eligible_for_server_upload: bool,
        screenshot_data: Vec<u8>,
    ) -> Self {
        Self {
            page_content,
            extraction_timestamp,
            is_eligible_for_server_upload,
            screenshot_data,
        }
    }
}
