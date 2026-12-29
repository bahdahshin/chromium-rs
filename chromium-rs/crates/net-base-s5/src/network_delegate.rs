// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/network_delegate.h` and `net/base/network_delegate.cc`.
//!
//! The classes that a request, a response and a cookie use are in other files
//! of Chromium. They are associated types of [`NetworkDelegate`], which the
//! caller supplies, and the methods the delegate needs from them are the traits
//! [`LoadFlagsSource`] and [`CookieAccessEntry`].

use std::collections::BTreeSet;
use std::rc::Rc;

use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s2::load_flags::LOAD_DO_NOT_SAVE_COOKIES;
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_extras_s1::redirect_info::RedirectInfo;
use url_s2::gurl::GURL;

/// The load flags of a request, which the delegate reads.
pub trait LoadFlagsSource {
    /// `URLRequest::load_flags()`.
    fn load_flags(&self) -> i32;
}

/// One cookie with its access result, which the delegate filters.
///
/// This is `net::CookieWithAccessResult`: the cookie, and its inclusion status.
pub trait CookieAccessEntry {
    /// `CookieInclusionStatus::ExclusionReason`.
    type ExclusionReason: Copy;

    /// `cookie.IsPartitioned()`.
    fn is_partitioned(&self) -> bool;

    /// `access_result.status.IsInclude()`.
    fn is_included(&self) -> bool;

    /// `access_result.status.AddExclusionReason(reason)`.
    fn add_exclusion_reason(&mut self, reason: Self::ExclusionReason);
}

/// The privacy setting of a request, from [`NetworkDelegate::force_privacy_mode`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrivacySetting {
    StateAllowed,
    StateDisallowed,
    PartitionedStateAllowedOnly,
}

/// The callback of [`NetworkDelegate::notify_before_start_transaction`]. It gets
/// the result and, if the headers changed, the new headers.
pub type OnBeforeStartTransactionCallback<H> = Box<dyn FnOnce(i32, Option<H>)>;

/// An embedder's hook into the requests, the responses and the cookies.
///
/// The `notify_*` methods are the public interface. Each calls the matching
/// `on_*` method, which the embedder implements.
pub trait NetworkDelegate {
    /// `URLRequest`.
    type Request: ?Sized + LoadFlagsSource;
    /// `HttpRequestHeaders`.
    type RequestHeaders;
    /// `HttpResponseHeaders`.
    type ResponseHeaders;
    /// `SSLInfo`.
    type SslInfo;
    /// `url::Origin`.
    type Origin: Ord;
    /// `CookieOptions`.
    type CookieOptions;
    /// `CanonicalCookie`.
    type CanonicalCookie;
    /// `CookieInclusionStatus`.
    type CookieInclusionStatus;
    /// `CookieWithAccessResult`, the element of a `CookieAccessResultList`.
    type CookieAccess: CookieAccessEntry;
    /// `cookie_util::StorageAccessStatus`.
    type StorageAccessStatus;

    /// Called before a request is sent. The result is a net error, or
    /// `ERR_IO_PENDING` when `callback` is called later.
    fn on_before_url_request(
        &mut self,
        request: &mut Self::Request,
        callback: CompletionOnceCallback,
        new_url: &mut GURL,
    ) -> i32;

    /// Called before a transaction is started, with the request headers.
    fn on_before_start_transaction(
        &mut self,
        request: &mut Self::Request,
        headers: &Self::RequestHeaders,
        callback: OnBeforeStartTransactionCallback<Self::RequestHeaders>,
    ) -> i32;

    /// Called when the response headers are received. The delegate may replace
    /// the headers, and may set the URL to keep the fragment of on a redirect.
    #[allow(clippy::too_many_arguments)]
    fn on_headers_received(
        &mut self,
        request: &mut Self::Request,
        callback: CompletionOnceCallback,
        original_response_headers: &Self::ResponseHeaders,
        override_response_headers: &mut Option<Rc<Self::ResponseHeaders>>,
        remote_endpoint: &IPEndPoint,
        preserve_fragment_on_redirect_url: &mut Option<GURL>,
        ssl_info: Option<&Self::SslInfo>,
    ) -> i32;

    /// Called before a redirect is followed, to `new_location`.
    fn on_before_redirect(&mut self, request: &mut Self::Request, new_location: &GURL);

    /// Called before a request is retried.
    fn on_before_retry(&mut self, request: &mut Self::Request);

    /// Called when the response starts, or fails with `net_error`.
    fn on_response_started(&mut self, request: &mut Self::Request, net_error: i32);

    /// Called when the request is complete. `started` is whether it started.
    fn on_completed(&mut self, request: &mut Self::Request, started: bool, net_error: i32);

    /// Called when the request is destroyed.
    fn on_url_request_destroyed(&mut self, request: &mut Self::Request);

    /// Called when a PAC script reports an error on `line_number`.
    fn on_pac_script_error(&mut self, line_number: i32, error: &[u16]);

    /// Lets the delegate decide which of the cookies a request sends. Returns
    /// whether the request may send cookies at all.
    fn on_annotate_and_move_user_blocked_cookies(
        &mut self,
        request: &Self::Request,
        maybe_included_cookies: &mut Vec<Self::CookieAccess>,
        excluded_cookies: &mut Vec<Self::CookieAccess>,
    ) -> bool;

    /// Lets the delegate decide whether `cookie` may be set.
    fn on_can_set_cookie(
        &mut self,
        request: &Self::Request,
        cookie: &Self::CanonicalCookie,
        options: &mut Self::CookieOptions,
        inclusion_status: &mut Self::CookieInclusionStatus,
    ) -> bool;

    /// Returns whether the site of the request is ignored for cookies.
    fn on_should_force_ignore_site_for_cookies(&mut self, request: &Self::Request) -> bool;

    /// Returns the privacy setting of the request.
    fn on_force_privacy_mode(&self, request: &Self::Request) -> PrivacySetting;

    /// Returns whether the request is cancelled because its referrer violates
    /// the policy for `target_url`.
    fn on_cancel_url_request_with_policy_violating_referrer_header(
        &self,
        request: &Self::Request,
        target_url: &GURL,
        referrer_url: &GURL,
    ) -> bool;

    /// Returns whether a report for `origin` may be queued.
    fn on_can_queue_reporting_report(&self, origin: &Self::Origin) -> bool;

    /// Gives the subset of `origins` that may send reports, to `result_callback`.
    fn on_can_send_reporting_reports(
        &self,
        origins: BTreeSet<Self::Origin>,
        result_callback: Box<dyn FnOnce(BTreeSet<Self::Origin>)>,
    );

    /// Returns whether a reporting client may be set for `origin` and `endpoint`.
    fn on_can_set_reporting_client(&self, origin: &Self::Origin, endpoint: &GURL) -> bool;

    /// Returns whether a reporting client may be used for `origin` and `endpoint`.
    fn on_can_use_reporting_client(&self, origin: &Self::Origin, endpoint: &GURL) -> bool;

    /// Returns the storage access status of the request, or `None` for none.
    fn on_get_storage_access_status(
        &self,
        request: &Self::Request,
        redirect_info: Option<&RedirectInfo>,
    ) -> Option<Self::StorageAccessStatus>;

    /// `NetworkDelegate::NotifyBeforeURLRequest`.
    fn notify_before_url_request(
        &mut self,
        request: &mut Self::Request,
        callback: CompletionOnceCallback,
        new_url: &mut GURL,
    ) -> i32 {
        self.on_before_url_request(request, callback, new_url)
    }

    /// `NetworkDelegate::NotifyBeforeStartTransaction`.
    fn notify_before_start_transaction(
        &mut self,
        request: &mut Self::Request,
        headers: &Self::RequestHeaders,
        callback: OnBeforeStartTransactionCallback<Self::RequestHeaders>,
    ) -> i32 {
        self.on_before_start_transaction(request, headers, callback)
    }

    /// `NetworkDelegate::NotifyHeadersReceived`.
    #[allow(clippy::too_many_arguments)]
    fn notify_headers_received(
        &mut self,
        request: &mut Self::Request,
        callback: CompletionOnceCallback,
        original_response_headers: &Self::ResponseHeaders,
        override_response_headers: &mut Option<Rc<Self::ResponseHeaders>>,
        endpoint: &IPEndPoint,
        preserve_fragment_on_redirect_url: &mut Option<GURL>,
        ssl_info: Option<&Self::SslInfo>,
    ) -> i32 {
        debug_assert!(preserve_fragment_on_redirect_url.is_none());
        self.on_headers_received(
            request,
            callback,
            original_response_headers,
            override_response_headers,
            endpoint,
            preserve_fragment_on_redirect_url,
            ssl_info,
        )
    }

    /// `NetworkDelegate::NotifyResponseStarted`.
    fn notify_response_started(&mut self, request: &mut Self::Request, net_error: i32) {
        self.on_response_started(request, net_error);
    }

    /// `NetworkDelegate::NotifyBeforeRedirect`.
    fn notify_before_redirect(&mut self, request: &mut Self::Request, new_location: &GURL) {
        self.on_before_redirect(request, new_location);
    }

    /// `NetworkDelegate::NotifyBeforeRetry`.
    fn notify_before_retry(&mut self, request: &mut Self::Request) {
        self.on_before_retry(request);
    }

    /// `NetworkDelegate::NotifyCompleted`.
    fn notify_completed(&mut self, request: &mut Self::Request, started: bool, net_error: i32) {
        self.on_completed(request, started, net_error);
    }

    /// `NetworkDelegate::NotifyURLRequestDestroyed`.
    fn notify_url_request_destroyed(&mut self, request: &mut Self::Request) {
        self.on_url_request_destroyed(request);
    }

    /// `NetworkDelegate::NotifyPACScriptError`.
    fn notify_pac_script_error(&mut self, line_number: i32, error: &[u16]) {
        self.on_pac_script_error(line_number, error);
    }

    /// `NetworkDelegate::AnnotateAndMoveUserBlockedCookies`.
    ///
    /// The C++ code also checks that the two lists are consistent, in a `DCHECK`
    /// of `cookie_util`. That check is left out.
    fn annotate_and_move_user_blocked_cookies(
        &mut self,
        request: &Self::Request,
        maybe_included_cookies: &mut Vec<Self::CookieAccess>,
        excluded_cookies: &mut Vec<Self::CookieAccess>,
    ) -> bool {
        self.on_annotate_and_move_user_blocked_cookies(
            request,
            maybe_included_cookies,
            excluded_cookies,
        )
    }

    /// `NetworkDelegate::CanSetCookie`.
    fn can_set_cookie(
        &mut self,
        request: &Self::Request,
        cookie: &Self::CanonicalCookie,
        options: &mut Self::CookieOptions,
        inclusion_status: &mut Self::CookieInclusionStatus,
    ) -> bool {
        debug_assert_eq!(request.load_flags() & LOAD_DO_NOT_SAVE_COOKIES, 0);
        self.on_can_set_cookie(request, cookie, options, inclusion_status)
    }

    /// `NetworkDelegate::ShouldForceIgnoreSiteForCookies`.
    fn should_force_ignore_site_for_cookies(&mut self, request: &Self::Request) -> bool {
        self.on_should_force_ignore_site_for_cookies(request)
    }

    /// `NetworkDelegate::GetStorageAccessStatus`.
    fn get_storage_access_status(
        &self,
        request: &Self::Request,
        redirect_info: Option<&RedirectInfo>,
    ) -> Option<Self::StorageAccessStatus> {
        self.on_get_storage_access_status(request, redirect_info)
    }

    /// `NetworkDelegate::ForcePrivacyMode`.
    fn force_privacy_mode(&self, request: &Self::Request) -> PrivacySetting {
        self.on_force_privacy_mode(request)
    }

    /// `NetworkDelegate::CancelURLRequestWithPolicyViolatingReferrerHeader`.
    fn cancel_url_request_with_policy_violating_referrer_header(
        &self,
        request: &Self::Request,
        target_url: &GURL,
        referrer_url: &GURL,
    ) -> bool {
        self.on_cancel_url_request_with_policy_violating_referrer_header(
            request,
            target_url,
            referrer_url,
        )
    }

    /// `NetworkDelegate::CanQueueReportingReport`.
    fn can_queue_reporting_report(&self, origin: &Self::Origin) -> bool {
        self.on_can_queue_reporting_report(origin)
    }

    /// `NetworkDelegate::CanSendReportingReports`.
    fn can_send_reporting_reports(
        &self,
        origins: BTreeSet<Self::Origin>,
        result_callback: Box<dyn FnOnce(BTreeSet<Self::Origin>)>,
    ) {
        self.on_can_send_reporting_reports(origins, result_callback);
    }

    /// `NetworkDelegate::CanSetReportingClient`.
    fn can_set_reporting_client(&self, origin: &Self::Origin, endpoint: &GURL) -> bool {
        self.on_can_set_reporting_client(origin, endpoint)
    }

    /// `NetworkDelegate::CanUseReportingClient`.
    fn can_use_reporting_client(&self, origin: &Self::Origin, endpoint: &GURL) -> bool {
        self.on_can_use_reporting_client(origin, endpoint)
    }
}

/// `NetworkDelegate::ExcludeAllCookies`: moves every cookie in
/// `maybe_included_cookies` to `excluded_cookies`, and gives each of them
/// `reason`.
pub fn exclude_all_cookies<C: CookieAccessEntry>(
    reason: C::ExclusionReason,
    maybe_included_cookies: &mut Vec<C>,
    excluded_cookies: &mut Vec<C>,
) {
    excluded_cookies.append(maybe_included_cookies);
    for cookie in excluded_cookies.iter_mut() {
        cookie.add_exclusion_reason(reason);
    }
}

/// `NetworkDelegate::ExcludeAllCookiesExceptPartitioned`: moves every cookie
/// that is not partitioned from `maybe_included_cookies` to `excluded_cookies`,
/// and gives each excluded cookie `reason`. The order of the cookies is kept.
pub fn exclude_all_cookies_except_partitioned<C: CookieAccessEntry>(
    reason: C::ExclusionReason,
    maybe_included_cookies: &mut Vec<C>,
    excluded_cookies: &mut Vec<C>,
) {
    let (kept, moved): (Vec<C>, Vec<C>) = std::mem::take(maybe_included_cookies)
        .into_iter()
        .partition(|cookie| cookie.is_partitioned());
    *maybe_included_cookies = kept;
    excluded_cookies.extend(moved);
    for cookie in excluded_cookies.iter_mut() {
        cookie.add_exclusion_reason(reason);
    }
}

/// `NetworkDelegate::MoveExcludedCookies`: moves every cookie that is not
/// included from `maybe_included_cookies` to `excluded_cookies`. The order of
/// the cookies is kept.
pub fn move_excluded_cookies<C: CookieAccessEntry>(
    maybe_included_cookies: &mut Vec<C>,
    excluded_cookies: &mut Vec<C>,
) {
    let (kept, moved): (Vec<C>, Vec<C>) = std::mem::take(maybe_included_cookies)
        .into_iter()
        .partition(|cookie| cookie.is_included());
    *maybe_included_cookies = kept;
    excluded_cookies.extend(moved);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Reason {
        ExcludeSecureOnly,
        ExcludeUserPreferences,
    }

    /// A cookie with its name, whether it is partitioned, and its exclusions.
    #[derive(Clone, Debug, PartialEq)]
    struct TestCookie {
        name: &'static str,
        partitioned: bool,
        reasons: Vec<Reason>,
    }

    impl TestCookie {
        fn include(name: &'static str) -> Self {
            Self {
                name,
                partitioned: false,
                reasons: Vec::new(),
            }
        }

        fn exclude(name: &'static str, reason: Reason) -> Self {
            Self {
                name,
                partitioned: false,
                reasons: vec![reason],
            }
        }
    }

    impl CookieAccessEntry for TestCookie {
        type ExclusionReason = Reason;

        fn is_partitioned(&self) -> bool {
            self.partitioned
        }

        fn is_included(&self) -> bool {
            self.reasons.is_empty()
        }

        fn add_exclusion_reason(&mut self, reason: Reason) {
            if !self.reasons.contains(&reason) {
                self.reasons.push(reason);
            }
        }
    }

    fn names(cookies: &[TestCookie]) -> Vec<&'static str> {
        cookies.iter().map(|cookie| cookie.name).collect()
    }

    #[test]
    fn exclude_all_cookies() {
        let mut maybe_included_cookies = vec![TestCookie::include("1"), TestCookie::include("2")];
        let mut excluded_cookies = vec![TestCookie::exclude("3", Reason::ExcludeSecureOnly)];

        super::exclude_all_cookies(
            Reason::ExcludeUserPreferences,
            &mut maybe_included_cookies,
            &mut excluded_cookies,
        );

        assert!(maybe_included_cookies.is_empty());
        assert_eq!(names(&excluded_cookies), ["3", "1", "2"]);
        assert_eq!(
            excluded_cookies[0].reasons,
            [Reason::ExcludeSecureOnly, Reason::ExcludeUserPreferences]
        );
        assert_eq!(
            excluded_cookies[1].reasons,
            [Reason::ExcludeUserPreferences]
        );
        assert_eq!(
            excluded_cookies[2].reasons,
            [Reason::ExcludeUserPreferences]
        );
    }

    #[test]
    fn move_excluded_cookies() {
        let mut maybe_included_cookies = vec![
            TestCookie::include("1"),
            TestCookie::exclude("2", Reason::ExcludeSecureOnly),
            TestCookie::include("3"),
        ];
        let mut excluded_cookies = vec![TestCookie::exclude("4", Reason::ExcludeSecureOnly)];

        super::move_excluded_cookies(&mut maybe_included_cookies, &mut excluded_cookies);

        assert_eq!(names(&maybe_included_cookies), ["1", "3"]);
        assert!(maybe_included_cookies.iter().all(TestCookie::is_included));
        assert_eq!(names(&excluded_cookies), ["4", "2"]);
        assert_eq!(excluded_cookies[1].reasons, [Reason::ExcludeSecureOnly]);
    }

    #[test]
    fn exclude_all_cookies_except_partitioned() {
        let partitioned = TestCookie {
            partitioned: true,
            ..TestCookie::include("p")
        };
        let mut maybe_included_cookies = vec![
            TestCookie::include("1"),
            partitioned.clone(),
            TestCookie::include("2"),
        ];
        let mut excluded_cookies = Vec::new();

        super::exclude_all_cookies_except_partitioned(
            Reason::ExcludeUserPreferences,
            &mut maybe_included_cookies,
            &mut excluded_cookies,
        );

        assert_eq!(maybe_included_cookies, [partitioned]);
        assert_eq!(names(&excluded_cookies), ["1", "2"]);
        assert!(excluded_cookies
            .iter()
            .all(|cookie| cookie.reasons == [Reason::ExcludeUserPreferences]));
    }
}
