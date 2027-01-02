// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/history_clusters/core/similar_visit.h`.

use components_history_s2::history_types::ClusterVisit;

/// `history_clusters::SimilarVisit`: the title and the URLs of a visit, for
/// finding duplicates.
#[derive(Clone, Debug, Default)]
pub struct SimilarVisit {
    /// The title of the visit, as UTF-16.
    pub title: Vec<u16>,
    /// The URL used for de-duplication. GURL specs are ASCII.
    pub url_for_deduping: String,
    /// The normalized URL. GURL specs are ASCII.
    pub normalized_url: String,
}

impl SimilarVisit {
    /// `explicit SimilarVisit(const history::ClusterVisit& visit)`.
    pub fn from_cluster_visit(visit: &ClusterVisit) -> Self {
        Self {
            title: visit.annotated_visit.url_row.title().to_vec(),
            url_for_deduping: String::from_utf8_lossy(visit.url_for_deduping.spec()).into_owned(),
            normalized_url: String::from_utf8_lossy(visit.normalized_url.spec()).into_owned(),
        }
    }
}

/// `SimilarVisit::Hash`: every visit has the same hash, as in C++.
pub fn similar_visit_hash(_visit: &SimilarVisit) -> usize {
    0
}

/// `SimilarVisit::Equals`: two visits are equal when both the title and the
/// deduping URL match, or when the normalized URLs match.
pub fn similar_visit_equals(lhs: &SimilarVisit, rhs: &SimilarVisit) -> bool {
    if lhs.title == rhs.title && lhs.url_for_deduping == rhs.url_for_deduping {
        return true;
    }
    lhs.normalized_url == rhs.normalized_url
}

#[cfg(test)]
mod tests {
    use super::*;

    fn visit(title: &str, dedupe: &str, normalized: &str) -> SimilarVisit {
        SimilarVisit {
            title: title.encode_utf16().collect(),
            url_for_deduping: dedupe.to_string(),
            normalized_url: normalized.to_string(),
        }
    }

    #[test]
    fn equal_when_title_and_deduping_url_match() {
        assert!(similar_visit_equals(
            &visit("a", "u1", "n1"),
            &visit("a", "u1", "n2")
        ));
    }

    #[test]
    fn equal_when_normalized_urls_match() {
        assert!(similar_visit_equals(
            &visit("a", "u1", "n1"),
            &visit("b", "u2", "n1")
        ));
        assert!(!similar_visit_equals(
            &visit("a", "u1", "n1"),
            &visit("b", "u2", "n2")
        ));
    }

    #[test]
    fn every_visit_has_the_same_hash() {
        assert_eq!(similar_visit_hash(&visit("a", "u1", "n1")), 0);
        assert_eq!(similar_visit_hash(&visit("b", "u2", "n2")), 0);
    }
}
