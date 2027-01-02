// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/proxy_resolution/pac_file_fetcher.h` and
//! `net/proxy_resolution/pac_file_fetcher.cc`.

use net_base_s1::registry_controlled_domain::RuleList;
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s4::isolation_info::IsolationInfo;
use net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag;
use net_url_request_s1::url_request_context::URLRequestContext;
use url_parse_s1::Url;
use url_s2::gurl::GURL;

/// The state that every `PacFileFetcher` keeps: the `isolation_info()` of the
/// C++ base class.
///
/// The transient isolation info is safe to reuse, because delays for WPAD
/// fetches do not give the web platform information that attackers can use,
/// and WPAD fetches block all network requests.
#[derive(Clone, Debug)]
pub struct PacFileFetcherBase {
    isolation_info: IsolationInfo,
}

impl PacFileFetcherBase {
    /// `PacFileFetcher::PacFileFetcher()`, with the member initializer of
    /// `isolation_info_`: a transient isolation info with no nonce.
    pub fn new() -> Self {
        Self {
            isolation_info: IsolationInfo::create_transient(
                &Url::default(),
                &RuleList::new(&[], &[]),
                None,
            ),
        }
    }

    /// `PacFileFetcher::isolation_info()`.
    pub fn isolation_info(&self) -> &IsolationInfo {
        &self.isolation_info
    }
}

impl Default for PacFileFetcherBase {
    fn default() -> Self {
        Self::new()
    }
}

/// `net::PacFileFetcher`: downloads a PAC script.
///
/// Destruction should cancel any outstanding requests. In Rust, dropping an
/// implementation does that, without calling the callback.
pub trait PacFileFetcher {
    /// The state shared by every fetcher. Implementations keep a
    /// [`PacFileFetcherBase`] and return it here.
    fn base(&self) -> &PacFileFetcherBase;

    /// Downloads the given PAC URL, and invokes `callback` on completion.
    ///
    /// Returns OK on success, otherwise the error code. If the return code is
    /// ERR_IO_PENDING, then the request completes asynchronously, and `callback`
    /// will be invoked later with the final error code. After synchronous or
    /// asynchronous completion with a result code of OK, `utf16_text` is filled
    /// with the response. On failure, the result text is an empty string, and the
    /// result code is a network error. Some special network errors that may occur
    /// are:
    ///
    /// - ERR_TIMED_OUT: the fetch took too long to complete.
    /// - ERR_FILE_TOO_BIG: the response's body was too large.
    /// - ERR_HTTP_RESPONSE_CODE_FAILURE: non-200 HTTP status code.
    /// - ERR_NOT_IMPLEMENTED: the response required authentication.
    ///
    /// If the request is cancelled (either using [`PacFileFetcher::cancel`] or by
    /// dropping the fetcher), then no callback is invoked.
    ///
    /// Only one fetch is allowed to be outstanding at a time.
    fn fetch(
        &mut self,
        url: &GURL,
        utf16_text: &mut Vec<u16>,
        callback: CompletionOnceCallback,
        traffic_annotation: NetworkTrafficAnnotationTag,
    ) -> i32;

    /// Aborts the in-progress fetch (if any).
    fn cancel(&mut self);

    /// Returns the request context that this fetcher uses to issue downloads,
    /// or `None`.
    fn get_request_context(&self) -> Option<&URLRequestContext>;

    /// Fails the in-progress fetch (if any) and future requests will fail
    /// immediately. `get_request_context` returns `None` after this is called.
    /// Must be called before the `URLRequestContext` the fetcher was created with
    /// is torn down.
    fn on_shutdown(&mut self);

    /// `PacFileFetcher::isolation_info()`.
    fn isolation_info(&self) -> &IsolationInfo {
        self.base().isolation_info()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_isolation_info_is_transient_without_nonce() {
        let base = PacFileFetcherBase::new();
        assert!(base.isolation_info().nonce().is_none());
    }
}
