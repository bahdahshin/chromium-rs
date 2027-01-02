// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `extensions/browser/webstore_data_fetcher_delegate.h` and `.cc`: the
//! interface that receives the results of fetching an extension's data from
//! the Chrome Web Store.
//!
//! The `static_assert` on `ENABLE_EXTENSIONS_CORE` is a build check and is not
//! ported. The `FetchItemSnippetResponse` protocol message is not in
//! `chromium-proto`, so the delegate takes it as the associated type
//! [`WebstoreDataFetcherDelegate::ItemSnippet`].

/// The keys and the error string of the web store data, as in
/// `WebstoreDataFetcherDelegate`.
pub struct WebstoreDataFetcherDelegateKeys;

impl WebstoreDataFetcherDelegateKeys {
    /// `kAverageRatingKey`.
    pub const AVERAGE_RATING_KEY: &'static str = "average_rating";
    /// `kIconUrlKey`.
    pub const ICON_URL_KEY: &'static str = "icon_url";
    /// `kIdKey`.
    pub const ID_KEY: &'static str = "id";
    /// `kLocalizedDescriptionKey`.
    pub const LOCALIZED_DESCRIPTION_KEY: &'static str = "localized_description";
    /// `kLocalizedNameKey`.
    pub const LOCALIZED_NAME_KEY: &'static str = "localized_name";
    /// `kManifestKey`.
    pub const MANIFEST_KEY: &'static str = "manifest";
    /// `kRatingCountKey`.
    pub const RATING_COUNT_KEY: &'static str = "rating_count";
    /// `kShowUserCountKey`.
    pub const SHOW_USER_COUNT_KEY: &'static str = "show_user_count";
    /// `kUsersKey`.
    pub const USERS_KEY: &'static str = "users";
    /// `kInvalidWebstoreResponseError`.
    pub const INVALID_WEBSTORE_RESPONSE_ERROR: &'static str = "Invalid Chrome Web Store response";
}

/// `WebstoreDataFetcherDelegate`: receives the outcome of a web store data
/// request. The C++ protected virtual destructor has no counterpart.
pub trait WebstoreDataFetcherDelegate {
    /// The parsed item snippet response, `FetchItemSnippetResponse` in C++.
    type ItemSnippet;

    /// Invoked when the web store data request failed.
    fn on_webstore_request_failure(&mut self, extension_id: &str);

    /// Invoked when the web store response parsing is successful after the new
    /// item snippet API is called to retrieve the extension's webstore data.
    /// Only one of `OnWebstoreItemJSONAPIResponseParseSuccess` or this method
    /// is called, depending on the `kUseItemSnippetsAPI` feature flag.
    fn on_fetch_item_snippet_parse_success(
        &mut self,
        extension_id: &str,
        item_snippet: Self::ItemSnippet,
    );

    /// Invoked when the web store response parsing failed.
    fn on_webstore_response_parse_failure(&mut self, extension_id: &str, error: &[u8]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_and_error_text() {
        assert_eq!(
            WebstoreDataFetcherDelegateKeys::AVERAGE_RATING_KEY,
            "average_rating"
        );
        assert_eq!(WebstoreDataFetcherDelegateKeys::ICON_URL_KEY, "icon_url");
        assert_eq!(WebstoreDataFetcherDelegateKeys::ID_KEY, "id");
        assert_eq!(
            WebstoreDataFetcherDelegateKeys::LOCALIZED_DESCRIPTION_KEY,
            "localized_description"
        );
        assert_eq!(
            WebstoreDataFetcherDelegateKeys::LOCALIZED_NAME_KEY,
            "localized_name"
        );
        assert_eq!(WebstoreDataFetcherDelegateKeys::MANIFEST_KEY, "manifest");
        assert_eq!(
            WebstoreDataFetcherDelegateKeys::RATING_COUNT_KEY,
            "rating_count"
        );
        assert_eq!(
            WebstoreDataFetcherDelegateKeys::SHOW_USER_COUNT_KEY,
            "show_user_count"
        );
        assert_eq!(WebstoreDataFetcherDelegateKeys::USERS_KEY, "users");
        assert_eq!(
            WebstoreDataFetcherDelegateKeys::INVALID_WEBSTORE_RESPONSE_ERROR,
            "Invalid Chrome Web Store response"
        );
    }
}
