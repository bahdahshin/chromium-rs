// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/browser/background_fetch/background_fetch_request_match_params.{h,cc}`.

use chromium_mojom::third_party::blink::public::mojom::cache_storage::cache_storage::CacheQueryOptions;
use chromium_mojom::third_party::blink::public::mojom::fetch::fetch_api_request::FetchAPIRequest;

/// `content::BackgroundFetchRequestMatchParams`.
#[derive(Debug, Default)]
pub struct BackgroundFetchRequestMatchParams {
    request_to_match: Option<FetchAPIRequest>,
    cache_query_options: Option<CacheQueryOptions>,
    match_all: bool,
}

impl BackgroundFetchRequestMatchParams {
    /// `BackgroundFetchRequestMatchParams(request, options, match_all)`.
    pub fn new(
        request_to_match: Option<FetchAPIRequest>,
        cache_query_options: Option<CacheQueryOptions>,
        match_all: bool,
    ) -> Self {
        Self {
            request_to_match,
            cache_query_options,
            match_all,
        }
    }

    /// `FilterByRequest()`: true when a request to match is present.
    pub fn filter_by_request(&self) -> bool {
        self.request_to_match.is_some()
    }

    /// `request_to_match()`.
    ///
    /// # Panics
    ///
    /// Panics when no request to match was given (`CHECK` in the C++).
    pub fn request_to_match(&self) -> &FetchAPIRequest {
        match &self.request_to_match {
            Some(request) => request,
            None => panic!("CHECK failed: no request to match"),
        }
    }

    /// `cache_query_options()`.
    pub fn cache_query_options(&self) -> Option<&CacheQueryOptions> {
        self.cache_query_options.as_ref()
    }

    /// `cloned_cache_query_options()`: a copy of the options, or `None`.
    pub fn cloned_cache_query_options(&self) -> Option<CacheQueryOptions> {
        self.cache_query_options.clone()
    }

    /// `match_all()`.
    pub fn match_all(&self) -> bool {
        self.match_all
    }
}
