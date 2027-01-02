// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/page_content_annotations/core/page_embeddings_common.h`
//! and `.cc`.

use components_enterprise_s1::passage_embeddings_types::Embedding;

/// `page_content_annotations::EmbeddingPassageType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EmbeddingPassageType {
    /// `kPageContent`.
    PageContent,
    /// `kTitle`.
    Title,
    /// `kTitleAndUrl`.
    TitleAndUrl,
}

/// `page_content_annotations::PassageEmbedding`: a passage from a page along
/// with its computed embedding. The passage is the text of the page, which is
/// UTF-8 text.
#[derive(Clone, Debug, PartialEq)]
pub struct PassageEmbedding {
    /// The text of the passage and what kind of passage it is.
    pub passage: (String, EmbeddingPassageType),
    /// The embedding of the passage.
    pub embedding: Embedding,
}

impl PassageEmbedding {
    /// Creates a passage embedding from its parts.
    pub fn new(passage: (String, EmbeddingPassageType), embedding: Embedding) -> Self {
        Self { passage, embedding }
    }
}
