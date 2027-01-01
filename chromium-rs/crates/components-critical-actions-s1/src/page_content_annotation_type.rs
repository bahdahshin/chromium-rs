// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/page_content_annotations/core/page_content_annotation_type.h`
//! and `.cc`.

/// `page_content_annotations::AnnotationType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AnnotationType {
    #[default]
    Unknown,
    /// The input will be annotated for the visibility of the content.
    ContentVisibility,
    /// Deprecated, and not to be used.
    DeprecatedPageEntities,
    /// Deprecated, and not to be used.
    DeprecatedTextEmbedding,
    /// The input will be annotated for category classification.
    CategoryClassifier,
}

/// `AnnotationTypeToString`. `None` for the deprecated types, where the C++ has
/// `NOTREACHED()`.
pub fn annotation_type_to_string(annotation_type: AnnotationType) -> Option<&'static str> {
    match annotation_type {
        AnnotationType::Unknown => Some("Unknown"),
        AnnotationType::ContentVisibility => Some("ContentVisibility"),
        AnnotationType::CategoryClassifier => Some("CategoryClassifier"),
        AnnotationType::DeprecatedPageEntities | AnnotationType::DeprecatedTextEmbedding => None,
    }
}

/// `page_content_annotations::CategoryType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CategoryType {
    #[default]
    Education = 0,
    Shopping = 1,
    Travel = 2,
}

impl CategoryType {
    /// `CategoryType::kMaxValue`.
    pub const MAX_VALUE: CategoryType = CategoryType::Travel;
}

/// `page_content_annotations::Category`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Category {
    /// The classified category.
    pub category_type: CategoryType,
    /// A score from 0 to 1, inclusive. The higher, the more likely a piece of
    /// text is to be classified as the category type.
    pub score: f32,
}
