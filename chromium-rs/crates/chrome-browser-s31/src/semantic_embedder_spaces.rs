// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ai/semantic_embedder_spaces.{h,cc}`.

use chromium_base::time::Time;

/// `semantic_embedder::EmbeddingSpaceInfo`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EmbeddingSpaceInfo {
    pub name: &'static str,
    /// When the browser may stop serving this space. `None` if not scheduled.
    pub shutdown_date: Option<Time>,
}

/// `kEmbeddingGemmaV1Space`.
pub const EMBEDDING_GEMMA_V1_SPACE: &str = "embeddinggemma-300m";

const SUPPORTED_EMBEDDING_SPACES: [EmbeddingSpaceInfo; 1] = [EmbeddingSpaceInfo {
    name: EMBEDDING_GEMMA_V1_SPACE,
    shutdown_date: None,
}];

/// `GetSupportedEmbeddingSpaces`: every space, in table order.
pub fn get_supported_embedding_spaces() -> &'static [EmbeddingSpaceInfo] {
    &SUPPORTED_EMBEDDING_SPACES
}

/// `SupportsEmbeddingSpace`: whether `embedding_space` is one of the listed
/// spaces.
pub fn supports_embedding_space(embedding_space: &str) -> bool {
    get_supported_embedding_spaces()
        .iter()
        .any(|space| space.name == embedding_space)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn supports_embedding_space_derives_from_table() {
        // Every listed space is supported, and nothing else is.
        let spaces = get_supported_embedding_spaces();
        assert!(!spaces.is_empty());
        for space in spaces {
            assert!(supports_embedding_space(space.name), "{}", space.name);
        }
        assert!(supports_embedding_space(EMBEDDING_GEMMA_V1_SPACE));
        assert!(!supports_embedding_space("other"));
        assert!(!supports_embedding_space(""));
    }

    #[test]
    fn names_are_unique() {
        // The table lists every entry, so a space must not appear twice.
        let mut names = BTreeSet::new();
        for space in get_supported_embedding_spaces() {
            assert!(names.insert(space.name), "{}", space.name);
        }
    }
}
