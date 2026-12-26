// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Search engine checks, from `components/search/search.h` and `.cc`.
//!
//! `TemplateURL`, `TemplateURLService` and `SearchTermsData` are in other code
//! that is not ported. The traits here are the calls that these functions need.

/// The calls of `TemplateURL` that [`template_url_is_google`] needs.
pub trait TemplateUrl {
    /// The search terms data that the template URL is checked with.
    type SearchTermsData;
    /// `TemplateURL::IsTrustedGoogleEngine()`.
    fn is_trusted_google_engine(&self, search_terms_data: &Self::SearchTermsData) -> bool;
}

/// The calls of `TemplateURLService` that [`default_search_provider_is_google`]
/// needs.
pub trait TemplateUrlService {
    /// The template URL type of this service.
    type Url: TemplateUrl;
    /// `TemplateURLService::GetDefaultSearchProvider()`.
    fn default_search_provider(&self) -> Option<&Self::Url>;
    /// `TemplateURLService::search_terms_data()`.
    fn search_terms_data(&self) -> &<Self::Url as TemplateUrl>::SearchTermsData;
}

/// `search::IsInstantExtendedAPIEnabled()` for the Linux and ChromeOS builds,
/// where it is always true. The C++ Android branches are not here.
pub fn is_instant_extended_api_enabled() -> bool {
    true
}

/// `search::DefaultSearchProviderIsGoogle()`: false when there is no service.
pub fn default_search_provider_is_google<S: TemplateUrlService>(
    template_url_service: Option<&S>,
) -> bool {
    let Some(service) = template_url_service else {
        return false;
    };
    template_url_is_google(
        service.default_search_provider(),
        service.search_terms_data(),
    )
}

/// `search::TemplateURLIsGoogle()`: false for no template URL. Otherwise the
/// template URL must be a trusted Google engine.
pub fn template_url_is_google<U: TemplateUrl>(
    template_url: Option<&U>,
    search_terms_data: &U::SearchTermsData,
) -> bool {
    template_url.is_some_and(|url| url.is_trusted_google_engine(search_terms_data))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instant_extended_api_is_enabled_on_linux() {
        assert!(is_instant_extended_api_enabled());
    }
}
