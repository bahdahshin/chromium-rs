// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/error_page/common/error.{h,cc}`.

use net_base_s2::net_error_list::OK;
use net_dns_s1::resolve_error_info::ResolveErrorInfo;
use url_s2::gurl::GURL;

/// `error_page::Error::kNetErrorDomain`.
pub const NET_ERROR_DOMAIN: &str = "net";
/// `error_page::Error::kHttpErrorDomain`.
pub const HTTP_ERROR_DOMAIN: &str = "http";
/// `error_page::Error::kDnsProbeErrorDomain`.
pub const DNS_PROBE_ERROR_DOMAIN: &str = "dnsprobe";

/// `error_page::Error`: a failed load, with its domain and reason.
#[derive(Clone, Debug)]
pub struct Error {
    url: GURL,
    domain: String,
    reason: i32,
    extended_reason: i32,
    resolve_error_info: ResolveErrorInfo,
    stale_copy_in_cache: bool,
}

impl Error {
    /// `Error::NetError`: returns a `kNetErrorDomain` error.
    pub fn net_error(
        url: GURL,
        reason: i32,
        extended_reason: i32,
        resolve_error_info: ResolveErrorInfo,
        stale_copy_in_cache: bool,
    ) -> Self {
        Self::new(
            url,
            NET_ERROR_DOMAIN,
            reason,
            extended_reason,
            resolve_error_info,
            stale_copy_in_cache,
        )
    }

    /// `Error::HttpError`: returns a `kHttpErrorDomain` error.
    pub fn http_error(url: GURL, http_status_code: i32) -> Self {
        Self::new(
            url,
            HTTP_ERROR_DOMAIN,
            http_status_code,
            0,
            ResolveErrorInfo::new(OK, false),
            false,
        )
    }

    /// `Error::DnsProbeError`: returns a `kDnsProbeErrorDomain` error.
    pub fn dns_probe_error(url: GURL, status: i32, stale_copy_in_cache: bool) -> Self {
        Self::new(
            url,
            DNS_PROBE_ERROR_DOMAIN,
            status,
            0,
            ResolveErrorInfo::new(OK, false),
            stale_copy_in_cache,
        )
    }

    fn new(
        url: GURL,
        domain: &str,
        reason: i32,
        extended_reason: i32,
        resolve_error_info: ResolveErrorInfo,
        stale_copy_in_cache: bool,
    ) -> Self {
        Self {
            url,
            domain: domain.to_owned(),
            reason,
            extended_reason,
            resolve_error_info,
            stale_copy_in_cache,
        }
    }

    /// `url()`: the url that failed to load.
    pub fn url(&self) -> &GURL {
        &self.url
    }

    /// `domain()`.
    pub fn domain(&self) -> &str {
        &self.domain
    }

    /// `reason()`: a numeric code whose meaning depends on the domain.
    pub fn reason(&self) -> i32 {
        self.reason
    }

    /// `extended_reason()`: only relevant when the domain is `kNetErrorDomain`.
    pub fn extended_reason(&self) -> i32 {
        self.extended_reason
    }

    /// `resolve_error_info()`: the details of the host resolution.
    pub fn resolve_error_info(&self) -> &ResolveErrorInfo {
        &self.resolve_error_info
    }

    /// `stale_copy_in_cache()`: true when a stale cache entry exists for the url.
    pub fn stale_copy_in_cache(&self) -> bool {
        self.stale_copy_in_cache
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use url_parse_s1::gurl;

    #[test]
    fn domains() {
        assert_eq!("net", NET_ERROR_DOMAIN);
        assert_eq!("http", HTTP_ERROR_DOMAIN);
        assert_eq!("dnsprobe", DNS_PROBE_ERROR_DOMAIN);
    }

    #[test]
    fn net_error_keeps_fields() {
        let info = ResolveErrorInfo::new(-105, true);
        let error = Error::net_error(gurl("https://a.example/"), -105, 7, info, true);
        assert_eq!(b"https://a.example/", error.url().spec());
        assert_eq!("net", error.domain());
        assert_eq!(-105, error.reason());
        assert_eq!(7, error.extended_reason());
        assert_eq!(
            &ResolveErrorInfo::new(-105, true),
            error.resolve_error_info()
        );
        assert!(error.stale_copy_in_cache());
    }

    #[test]
    fn http_error_has_no_resolve_info() {
        let error = Error::http_error(gurl("https://a.example/"), 404);
        assert_eq!("http", error.domain());
        assert_eq!(404, error.reason());
        assert_eq!(0, error.extended_reason());
        assert_eq!(
            &ResolveErrorInfo::new(OK, false),
            error.resolve_error_info()
        );
        assert!(!error.stale_copy_in_cache());
    }

    #[test]
    fn dns_probe_error_keeps_stale_flag() {
        let error = Error::dns_probe_error(gurl("https://a.example/"), -2, true);
        assert_eq!("dnsprobe", error.domain());
        assert_eq!(-2, error.reason());
        assert_eq!(0, error.extended_reason());
        assert!(error.stale_copy_in_cache());
    }
}
