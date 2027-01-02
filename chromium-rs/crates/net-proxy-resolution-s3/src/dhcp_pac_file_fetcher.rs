// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/proxy_resolution/dhcp_pac_file_fetcher.h` and
//! `net/proxy_resolution/dhcp_pac_file_fetcher.cc`.

use net_base_s2::net_error_list::ERR_NOT_IMPLEMENTED;
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag;
use url_s2::gurl::GURL;

/// `net::DhcpPacFileFetcher`: retrieves the PAC script that DHCP configures.
///
/// Destruction should cancel any outstanding requests.
pub trait DhcpPacFileFetcher {
    /// Attempts to retrieve the most appropriate PAC script configured via DHCP,
    /// and invokes `callback` on completion.
    ///
    /// Returns OK on success, otherwise the error code. If the return code is
    /// ERR_IO_PENDING, then the request completes asynchronously, and `callback`
    /// will be invoked later with the final error code.
    ///
    /// After synchronous or asynchronous completion with a result code of OK,
    /// `utf16_text` is filled with the response. On failure, the result text is
    /// an empty string, and the result code is a network error. Some special
    /// network errors that may occur are:
    ///
    /// - ERR_PAC_NOT_IN_DHCP: no script configured in DHCP.
    ///
    /// The following all indicate there was one or more script configured in DHCP
    /// but all failed to download, and the error for the most preferred adapter
    /// that had a script configured was what the error code says:
    ///
    /// - ERR_TIMED_OUT: fetch took too long to complete.
    /// - ERR_FILE_TOO_BIG: response body was too large.
    /// - ERR_HTTP_RESPONSE_CODE_FAILURE: script downloaded but returned a
    ///   non-200 HTTP response.
    /// - ERR_NOT_IMPLEMENTED: script required authentication.
    ///
    /// If the request is cancelled (either using [`DhcpPacFileFetcher::cancel`]
    /// or by dropping the fetcher), then no callback is invoked.
    ///
    /// Only one fetch is allowed to be outstanding at a time.
    fn fetch(
        &mut self,
        utf16_text: &mut Vec<u16>,
        callback: CompletionOnceCallback,
        net_log: &NetLogWithSource,
        traffic_annotation: NetworkTrafficAnnotationTag,
    ) -> i32;

    /// Aborts the in-progress fetch (if any).
    fn cancel(&mut self);

    /// Cancels the in-progress fetch (if any), without invoking its callback.
    /// Future requests will fail immediately. Must be called before the
    /// `URLRequestContext` the fetcher was created with is torn down.
    fn on_shutdown(&mut self);

    /// After successful completion of [`DhcpPacFileFetcher::fetch`], this returns
    /// the URL retrieved from DHCP. It is reset if and when `fetch` is called
    /// again.
    fn get_pac_url(&self) -> &GURL;

    /// Intended for unit tests only, so they can test that factories return the
    /// right types under given circumstances. The base class returns an empty
    /// name.
    fn get_fetcher_name(&self) -> String {
        String::new()
    }
}

/// `net::DoNothingDhcpPacFileFetcher`: a fetcher that never finds a script.
#[derive(Clone, Debug, Default)]
pub struct DoNothingDhcpPacFileFetcher {
    gurl: GURL,
}

impl DoNothingDhcpPacFileFetcher {
    /// Creates a fetcher whose PAC URL is the empty GURL.
    pub fn new() -> Self {
        Self::default()
    }
}

impl DhcpPacFileFetcher for DoNothingDhcpPacFileFetcher {
    fn fetch(
        &mut self,
        _utf16_text: &mut Vec<u16>,
        _callback: CompletionOnceCallback,
        _net_log: &NetLogWithSource,
        _traffic_annotation: NetworkTrafficAnnotationTag,
    ) -> i32 {
        ERR_NOT_IMPLEMENTED
    }

    fn cancel(&mut self) {}

    fn on_shutdown(&mut self) {}

    fn get_pac_url(&self) -> &GURL {
        &self.gurl
    }

    fn get_fetcher_name(&self) -> String {
        "do nothing".to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn do_nothing_fetcher_name_and_url() {
        let fetcher = DoNothingDhcpPacFileFetcher::new();
        assert_eq!(fetcher.get_fetcher_name(), "do nothing");
        assert!(fetcher.get_pac_url().spec().is_empty());
    }
}
