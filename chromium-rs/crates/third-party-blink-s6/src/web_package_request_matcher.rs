// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/web_package/web_package_request_matcher.h`.
//!
//! The class is declared in the header and its definitions are in a `.cc` file
//! that is in no slice. The interface is a trait here, which the implementation
//! supplies. The matching of request and response headers is not in this file.

use std::collections::BTreeMap;

/// The headers of a response, by name.
pub type HeaderMap = BTreeMap<String, String>;

/// `WebPackageRequestMatcher`: matches a request against the `Variants` of a
/// response in a web bundle.
pub trait WebPackageRequestMatcher {
    /// `MatchRequest(const HeaderMap&)`: whether the response headers match
    /// the request headers of this matcher.
    fn match_request(&self, response_headers: &HeaderMap) -> bool;

    /// `FindBestMatchingVariantKey`: the best key of `variant_keys_list` for
    /// `variants`. `None` where C++ returns the end iterator.
    fn find_best_matching_variant_key<'a>(
        &self,
        variants: &str,
        variant_keys_list: &'a [String],
    ) -> Option<&'a String>;

    /// `FindBestMatchingIndex`: the index of the best match of `variants`.
    fn find_best_matching_index(&self, variants: &str) -> Option<usize>;
}
