// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/formats/hls/security_metadata.{h,cc}`.

use std::collections::BTreeSet;

use url_parse_s1::{gurl, Url};
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

/// `media::hls::SecurityMetadata`: what the network data of a stream says about
/// its origin, redirects and range requests.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SecurityMetadata {
    /// `would_taint_origin`.
    pub would_taint_origin: bool,
    /// `did_redirect`.
    pub did_redirect: bool,
    /// `has_range_request`.
    pub has_range_request: bool,
    /// `response_origins`: all the origins, after redirects, of the data.
    pub response_origins: BTreeSet<Origin>,
}

impl SecurityMetadata {
    /// `HasIncompatibleRangeAndOrigin`: a range request with a tainted origin.
    pub fn has_incompatible_range_and_origin(&self) -> bool {
        self.would_taint_origin && self.has_range_request
    }

    /// `IsSafeLoadFromManifestOrigin`: whether all the data came from `origin`,
    /// and from no other origin.
    pub fn is_safe_load_from_manifest_origin(&self, origin: &Origin) -> bool {
        if self.response_origins.len() != 1 {
            return false;
        }
        self.response_origins.first() == Some(origin)
    }

    /// `MergeFrom`: adds the flags and origins of `other`.
    pub fn merge_from(&mut self, other: &SecurityMetadata) {
        self.would_taint_origin |= other.would_taint_origin;
        self.did_redirect |= other.did_redirect;
        self.has_range_request |= other.has_range_request;
        self.response_origins
            .extend(other.response_origins.iter().cloned());
    }

    /// `CreateForTesting(std::string url, ...)`: the origin of `url`, which is
    /// parsed as a GURL.
    pub fn create_for_testing(url: &str, would_taint_origin: bool, did_redirect: bool) -> Self {
        Self::create_for_testing_gurl(&gurl(url), would_taint_origin, did_redirect)
    }

    /// `CreateForTesting(const GURL& url, ...)`.
    pub fn create_for_testing_gurl(
        url: &GURL,
        would_taint_origin: bool,
        did_redirect: bool,
    ) -> Self {
        let origin = Origin::create(&Url::default(), url);
        Self {
            would_taint_origin,
            did_redirect,
            has_range_request: false,
            response_origins: BTreeSet::from([origin]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_load_needs_exactly_one_matching_origin() {
        let metadata =
            SecurityMetadata::create_for_testing("https://example.com/a.m3u8", false, false);
        let example = Origin::create(&Url::default(), &gurl("https://example.com/"));
        let other = Origin::create(&Url::default(), &gurl("https://other.example/"));
        assert!(metadata.is_safe_load_from_manifest_origin(&example));
        assert!(!metadata.is_safe_load_from_manifest_origin(&other));
    }

    #[test]
    fn merge_combines_flags_and_origins() {
        let mut merged = SecurityMetadata::create_for_testing("https://a.example/", true, false);
        let mut other = SecurityMetadata::create_for_testing("https://b.example/", false, true);
        other.has_range_request = true;
        merged.merge_from(&other);
        assert!(merged.would_taint_origin);
        assert!(merged.did_redirect);
        assert!(merged.has_range_request);
        assert_eq!(merged.response_origins.len(), 2);
        assert!(merged.has_incompatible_range_and_origin());
    }
}
