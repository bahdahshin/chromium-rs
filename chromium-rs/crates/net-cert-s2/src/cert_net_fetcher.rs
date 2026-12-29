// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/cert/cert_net_fetcher.h`, the interface that fetches
//! certificate data over the network. The implementation is elsewhere, so only
//! the traits are here.
//!
//! The C++ out parameters of `WaitForResult` are the return value here. The
//! URL is `GURL`, and the fetch limits are `i32`, as in C++. `DEFAULT` is -1.

use net_base_s2::net_error_list::Error;
use url_s2::gurl::GURL;

/// The value that means "use the default", `CertNetFetcher::DEFAULT`.
pub const DEFAULT: i32 = -1;

/// A pending fetch, `CertNetFetcher::Request`.
pub trait CertNetFetcherRequest {
    /// Waits for the fetch to finish. Returns the net error and the bytes that
    /// were fetched. `WaitForResult` in C++ writes them to its out parameters.
    fn wait_for_result(&mut self) -> (Error, Vec<u8>);
}

/// Fetches certificate data, `CertNetFetcher`.
pub trait CertNetFetcher {
    /// Stops the fetcher. No new fetch is started after this.
    fn shutdown(&self);

    /// Fetches the CA issuers at `url`.
    fn fetch_ca_issuers(
        &self,
        url: &GURL,
        timeout_milliseconds: i32,
        max_response_bytes: i32,
    ) -> Box<dyn CertNetFetcherRequest>;

    /// Fetches the certificate revocation list at `url`.
    fn fetch_crl(
        &self,
        url: &GURL,
        timeout_milliseconds: i32,
        max_response_bytes: i32,
    ) -> Box<dyn CertNetFetcherRequest>;

    /// Fetches the OCSP response at `url`.
    fn fetch_ocsp(
        &self,
        url: &GURL,
        timeout_milliseconds: i32,
        max_response_bytes: i32,
    ) -> Box<dyn CertNetFetcherRequest>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_minus_one() {
        assert_eq!(DEFAULT, -1);
    }
}
