// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/affiliations/core/browser/affiliation_fetcher_interface.{h,cc}`.

use components_regional_capabilities_s1::affiliation_utils::{
    AffiliatedFacets, FacetUri, GroupedFacets,
};
use net_http_s1::http_status_code::HttpStatusCode;

/// `AffiliationFetcherInterface::ParsedFetchResponse`.
#[derive(Clone, Debug, Default)]
pub struct ParsedFetchResponse {
    /// `affiliations`.
    pub affiliations: Vec<AffiliatedFacets>,
    /// `groupings`.
    pub groupings: Vec<GroupedFacets>,
    /// `psl_extensions`: the domains as bytes, as a `std::string` holds them.
    pub psl_extensions: Vec<Vec<u8>>,
}

/// `AffiliationFetcherInterface::FetchResult`: the result of a fetch over the network.
#[derive(Clone, Debug, Default)]
pub struct FetchResult {
    /// `data`: the parsed response, when there is one.
    pub data: Option<ParsedFetchResponse>,
    /// `network_status`, 0 until a fetch sets it.
    pub network_status: i32,
    /// `http_status_code`.
    pub http_status_code: Option<HttpStatusCode>,
}

impl FetchResult {
    /// `IsSuccessful()`: the status is `HTTP_OK` and there is data.
    pub fn is_successful(&self) -> bool {
        self.http_status_code == Some(HttpStatusCode::HTTP_OK) && self.data.is_some()
    }
}

/// `AffiliationFetcherInterface::RequestInfo`: which parts of the response to request.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RequestInfo {
    /// `branding_info`.
    pub branding_info: bool,
    /// `change_password_info`.
    pub change_password_info: bool,
    /// `psl_extension_list`.
    pub psl_extension_list: bool,
    /// `fetch_patterns`.
    pub fetch_patterns: bool,
}

/// `affiliations::AffiliationFetcherInterface`.
pub trait AffiliationFetcherInterface {
    /// `StartRequest`: starts the request for each facet in `facet_uris`. The
    /// `result_callback` runs on a successful or a failed fetch, including when the
    /// fetcher was destroyed before its fetch finished.
    fn start_request(
        &mut self,
        facet_uris: &[FacetUri],
        request_info: RequestInfo,
        result_callback: Box<dyn FnOnce(FetchResult)>,
    );

    /// `GetRequestedFacetURIs()`: the facet uris that were requested.
    fn get_requested_facet_uris(&self) -> &[FacetUri];
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_successful_needs_ok_and_data() {
        let mut result = FetchResult::default();
        assert!(!result.is_successful());
        result.http_status_code = Some(HttpStatusCode::HTTP_OK);
        assert!(!result.is_successful());
        result.data = Some(ParsedFetchResponse::default());
        assert!(result.is_successful());
        result.http_status_code = Some(HttpStatusCode::HTTP_FORBIDDEN);
        assert!(!result.is_successful());
    }

    #[test]
    fn request_info_defaults_to_nothing() {
        let info = RequestInfo::default();
        assert!(!info.branding_info);
        assert!(!info.change_password_info);
        assert!(!info.psl_extension_list);
        assert!(!info.fetch_patterns);
        assert_eq!(info, RequestInfo::default());
    }
}
