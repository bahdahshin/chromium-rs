// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/webid/native_idp_fetcher.{h,cc}`.

use std::collections::BTreeMap;

use url_s2::gurl::GURL;

/// `NativeIdpFetcher::RequestParams`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RequestParams {
    pub url: GURL,
    pub body: Option<String>,
    pub headers: BTreeMap<String, String>,
}

/// `NativeIdpFetcher::FetchError`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FetchError {
    NoServiceFound,
    ConnectionFailed,
    FetchFailed,
}

/// `NativeIdpFetcher::FetchResult`: `base::expected<std::string, FetchError>`.
/// The body is kept as bytes, since a `std::string` holds any bytes.
pub type FetchResult = Result<Vec<u8>, FetchError>;

/// `content::NativeIdpFetcher`.
pub trait NativeIdpFetcher {
    fn fetch(&mut self, params: &RequestParams, callback: Box<dyn FnOnce(FetchResult)>);
}
