// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/search_engines/template_url_service_client.h`.

use url_parse_s1::GURL;

use super::template_url_id::TemplateUrlId;

/// `TemplateURLService`, the owner of a client. No crate has the class yet, so
/// the client refers to it through this marker trait. The methods of the
/// class that the client needs are not ported.
pub trait TemplateUrlService {}

/// `TemplateURLServiceClient`: the platform side of the template URL service.
pub trait TemplateUrlServiceClient {
    /// Called by `TemplateURLService::Shutdown` as part of the two phase
    /// shutdown of the KeyedService.
    fn shutdown(&self);

    /// Sets the pointer to the owner of this object. `None` clears it, as a
    /// null C++ pointer does.
    fn set_owner(&self, owner: Option<&dyn TemplateUrlService>);

    /// Deletes all search terms for the specified keyword.
    fn delete_all_search_terms_for_keyword(&self, id: TemplateUrlId);

    /// Sets the search terms for the specified URL and keyword. `term` is
    /// UTF-16, as the C++ `std::u16string`, so it may hold unpaired surrogates.
    fn set_keyword_search_terms_for_url(&self, url: &GURL, id: TemplateUrlId, term: &[u16]);

    /// Adds the given URL to history as a keyword generated visit.
    fn add_keyword_generated_visit(&self, url: &GURL);
}
