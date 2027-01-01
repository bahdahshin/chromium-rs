// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/enterprise/net/core/enterprise_proxy_error_data.{h,cc}`.

use chromium_base::metrics::Histograms;
use url_s2::gurl::GURL;

/// `enterprise_net::EnterpriseProxyErrorData`.
#[derive(Clone, Debug, Default)]
pub struct EnterpriseProxyErrorData {
    destination_url: GURL,
    proxy_url: GURL,
    error_code: i32,
    error_category: ErrorCategory,
    redirect_url: Option<GURL>,
}

/// `EnterpriseProxyErrorData::ErrorCategory`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(i32)]
pub enum ErrorCategory {
    /// Authentication failure: the user needs to sign in again.
    Authentication = 0,
    /// Authorization failure: the user lacks permission (for example HTTP 403).
    Authorization = 1,
    /// Any other error, such as a proxy internal error or a network failure.
    #[default]
    Other = 2,
}

/// `kMaxValue` of `EnterpriseProxyErrorData::ErrorCategory`.
pub const ERROR_CATEGORY_MAX_VALUE: ErrorCategory = ErrorCategory::Other;

impl EnterpriseProxyErrorData {
    /// `EnterpriseProxyErrorData()`: empty URLs, error code 0, category `kOther`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `EnterpriseProxyErrorData(destination_url, proxy_url, error_code,
    /// error_category, redirect_url)`.
    pub fn with_details(
        destination_url: GURL,
        proxy_url: GURL,
        error_code: i32,
        error_category: ErrorCategory,
        redirect_url: Option<GURL>,
    ) -> Self {
        Self {
            destination_url,
            proxy_url,
            error_code,
            error_category,
            redirect_url,
        }
    }

    /// `destination_url()`: the target destination URL that was being requested.
    pub fn destination_url(&self) -> &GURL {
        &self.destination_url
    }

    /// `proxy_url()`: the enterprise proxy server URL.
    pub fn proxy_url(&self) -> &GURL {
        &self.proxy_url
    }

    /// `error_code()`: the disguised HTTP error code, such as 403 or 502.
    pub fn error_code(&self) -> i32 {
        self.error_code
    }

    /// `error_category()`.
    pub fn error_category(&self) -> ErrorCategory {
        self.error_category
    }

    /// `redirect_url()`: the validated HTTPS URL of a static partner error page.
    pub fn redirect_url(&self) -> &Option<GURL> {
        &self.redirect_url
    }
}

/// `enterprise_net::SecureGatewayErrorPageEvent`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum SecureGatewayErrorPageEvent {
    /// The page is created for a failed navigation, right before it is displayed.
    Shown = 0,
    /// The user taps "Go back".
    GoBack = 1,
    /// The user taps "Continue" to sign in again, whatever happens next.
    Continue = 2,
    /// The user leaves the page without using its button.
    Dismissed = 3,
    /// The page is destroyed without having been displayed.
    NotDisplayed = 4,
}

/// `kMaxValue` of `SecureGatewayErrorPageEvent`.
pub const SECURE_GATEWAY_ERROR_PAGE_EVENT_MAX_VALUE: SecureGatewayErrorPageEvent =
    SecureGatewayErrorPageEvent::NotDisplayed;

/// `enterprise_net::SecureGatewayStaticErrorPageRedirectOutcome`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum SecureGatewayStaticErrorPageRedirectOutcome {
    /// A valid `url=` started a replacement navigation to the static error page.
    Redirected = 0,
    /// The `Proxy-Authenticate` challenge failed strict `Basic` parsing.
    RejectedInvalidChallenge = 1,
    /// The `url=` parameter or the redirect URL was invalid or unsafe.
    RejectedInvalidUrl = 2,
    /// The `url=` pointed back to the failed destination, or loop protection fired.
    RejectedLoopDetected = 3,
    /// The challenge destination did not match the active main-frame navigation.
    RejectedDestinationMismatch = 4,
    /// The active navigation changed before the posted redirect task ran.
    CanceledBeforeRedirect = 5,
}

/// `kMaxValue` of `SecureGatewayStaticErrorPageRedirectOutcome`.
pub const SECURE_GATEWAY_STATIC_ERROR_PAGE_REDIRECT_OUTCOME_MAX_VALUE:
    SecureGatewayStaticErrorPageRedirectOutcome =
    SecureGatewayStaticErrorPageRedirectOutcome::CanceledBeforeRedirect;

/// `GetErrorCategoryHistogramSuffix`.
fn get_error_category_histogram_suffix(category: ErrorCategory) -> &'static str {
    match category {
        ErrorCategory::Authentication => "Authentication",
        ErrorCategory::Authorization => "Authorization",
        ErrorCategory::Other => "Other",
    }
}

/// `RecordEnterpriseProxyErrorPageEvent`: records the event, then the event
/// again under the suffix of its error category.
pub fn record_enterprise_proxy_error_page_event(
    histograms: &Histograms,
    category: ErrorCategory,
    event: SecureGatewayErrorPageEvent,
) {
    const HISTOGRAM: &str = "Enterprise.SecureGateway.ErrorPage.Event";
    histograms.record(HISTOGRAM, i64::from(event as i32));
    let name = format!(
        "{}.{}",
        HISTOGRAM,
        get_error_category_histogram_suffix(category)
    );
    histograms.record(&name, i64::from(event as i32));
}

/// `RecordStaticErrorPageRedirectOutcome`.
pub fn record_static_error_page_redirect_outcome(
    histograms: &Histograms,
    outcome: SecureGatewayStaticErrorPageRedirectOutcome,
) {
    histograms.record(
        "Enterprise.SecureGateway.StaticErrorPageRedirectOutcome",
        i64::from(outcome as i32),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use url_parse_s1::gurl;

    #[test]
    fn default_values() {
        let data = EnterpriseProxyErrorData::new();
        assert!(data.destination_url().is_empty());
        assert!(data.proxy_url().is_empty());
        assert_eq!(0, data.error_code());
        assert_eq!(ErrorCategory::Other, data.error_category());
        assert!(data.redirect_url().is_none());
    }

    #[test]
    fn with_details_keeps_fields() {
        let data = EnterpriseProxyErrorData::with_details(
            gurl("https://dest.example/"),
            gurl("https://proxy.example/"),
            403,
            ErrorCategory::Authorization,
            Some(gurl("https://static.example/error.html")),
        );
        assert_eq!(b"https://dest.example/", data.destination_url().spec());
        assert_eq!(b"https://proxy.example/", data.proxy_url().spec());
        assert_eq!(403, data.error_code());
        assert_eq!(ErrorCategory::Authorization, data.error_category());
        assert_eq!(
            Some(&b"https://static.example/error.html"[..]),
            data.redirect_url().as_ref().map(|url| url.spec())
        );
    }

    #[test]
    fn error_page_event_records_both_names() {
        let histograms = Histograms::default();
        record_enterprise_proxy_error_page_event(
            &histograms,
            ErrorCategory::Authentication,
            SecureGatewayErrorPageEvent::GoBack,
        );
        assert_eq!(
            vec![1],
            histograms.samples("Enterprise.SecureGateway.ErrorPage.Event")
        );
        assert_eq!(
            vec![1],
            histograms.samples("Enterprise.SecureGateway.ErrorPage.Event.Authentication")
        );
        assert!(histograms
            .samples("Enterprise.SecureGateway.ErrorPage.Event.Other")
            .is_empty());
    }

    #[test]
    fn redirect_outcome_and_event_values() {
        let histograms = Histograms::default();
        record_static_error_page_redirect_outcome(
            &histograms,
            SecureGatewayStaticErrorPageRedirectOutcome::RejectedLoopDetected,
        );
        assert_eq!(
            vec![3],
            histograms.samples("Enterprise.SecureGateway.StaticErrorPageRedirectOutcome")
        );
        assert_eq!(4, SecureGatewayErrorPageEvent::NotDisplayed as i32);
        assert_eq!(
            5,
            SecureGatewayStaticErrorPageRedirectOutcome::CanceledBeforeRedirect as i32
        );
        assert_eq!(2, ERROR_CATEGORY_MAX_VALUE as i32);
    }
}
