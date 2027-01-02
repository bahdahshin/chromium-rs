// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/network_delegate_impl.h` and
//! `net/base/network_delegate_impl.cc`: a network delegate whose hooks all
//! have default behaviour, so that an embedder overrides only the hooks it
//! needs.
//!
//! In C++ the class `NetworkDelegateImpl` is a base class. Here the defaults
//! are the trait [`NetworkDelegateImpl`], whose methods have bodies. Its
//! implementation of the [`NetworkDelegate`] trait of `net-base-s5` is the
//! wrapper [`NetworkDelegateImplAdapter`]. A blanket implementation is not
//! possible: the trait of `net-base-s5` and the type parameter are both
//! foreign to this crate, so the orphan rules refuse it.

use std::collections::BTreeSet;
use std::rc::Rc;

use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s2::net_error_list::OK;
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s5::network_delegate::{
    CookieAccessEntry, LoadFlagsSource, NetworkDelegate, OnBeforeStartTransactionCallback,
    PrivacySetting,
};
use net_extras_s1::redirect_info::RedirectInfo;
use url_s2::gurl::GURL;

/// `net::NetworkDelegateImpl`: the hooks of a network delegate, with the
/// default behaviour of the C++ class. Each method returns the default that the
/// C++ method returns, and does nothing else.
///
/// The associated types are the types of the trait of `net-base-s5`, with the
/// same names.
pub trait NetworkDelegateImpl {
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

    /// `OnBeforeURLRequest`: returns `OK` and does not change `new_url`.
    fn on_before_url_request(
        &mut self,
        _request: &mut Self::Request,
        _callback: CompletionOnceCallback,
        _new_url: &mut GURL,
    ) -> i32 {
        OK
    }

    /// `OnBeforeStartTransaction`: returns `OK`. The callback is not called.
    fn on_before_start_transaction(
        &mut self,
        _request: &mut Self::Request,
        _headers: &Self::RequestHeaders,
        _callback: OnBeforeStartTransactionCallback<Self::RequestHeaders>,
    ) -> i32 {
        OK
    }

    /// `OnHeadersReceived`: returns `OK`, and leaves the headers and the
    /// fragment as they are.
    #[allow(clippy::too_many_arguments)]
    fn on_headers_received(
        &mut self,
        _request: &mut Self::Request,
        _callback: CompletionOnceCallback,
        _original_response_headers: &Self::ResponseHeaders,
        _override_response_headers: &mut Option<Rc<Self::ResponseHeaders>>,
        _remote_endpoint: &IPEndPoint,
        _preserve_fragment_on_redirect_url: &mut Option<GURL>,
        _ssl_info: Option<&Self::SslInfo>,
    ) -> i32 {
        OK
    }

    /// `OnBeforeRedirect`: does nothing.
    fn on_before_redirect(&mut self, _request: &mut Self::Request, _new_location: &GURL) {}

    /// `OnBeforeRetry`: does nothing.
    fn on_before_retry(&mut self, _request: &mut Self::Request) {}

    /// `OnResponseStarted`: does nothing.
    fn on_response_started(&mut self, _request: &mut Self::Request, _net_error: i32) {}

    /// `OnCompleted`: does nothing.
    fn on_completed(&mut self, _request: &mut Self::Request, _started: bool, _net_error: i32) {}

    /// `OnURLRequestDestroyed`: does nothing.
    fn on_url_request_destroyed(&mut self, _request: &mut Self::Request) {}

    /// `OnPACScriptError`: does nothing.
    fn on_pac_script_error(&mut self, _line_number: i32, _error: &[u16]) {}

    /// `OnAnnotateAndMoveUserBlockedCookies`: returns `true`, and moves no
    /// cookie.
    fn on_annotate_and_move_user_blocked_cookies(
        &mut self,
        _request: &Self::Request,
        _maybe_included_cookies: &mut Vec<Self::CookieAccess>,
        _excluded_cookies: &mut Vec<Self::CookieAccess>,
    ) -> bool {
        true
    }

    /// `OnCanSetCookie`: returns `true`.
    fn on_can_set_cookie(
        &mut self,
        _request: &Self::Request,
        _cookie: &Self::CanonicalCookie,
        _options: &mut Self::CookieOptions,
        _inclusion_status: &mut Self::CookieInclusionStatus,
    ) -> bool {
        true
    }

    /// `OnShouldForceIgnoreSiteForCookies`: returns `false`.
    fn on_should_force_ignore_site_for_cookies(&mut self, _request: &Self::Request) -> bool {
        false
    }

    /// `OnGetStorageAccessStatus`: returns no status.
    fn on_get_storage_access_status(
        &self,
        _request: &Self::Request,
        _redirect_info: Option<&RedirectInfo>,
    ) -> Option<Self::StorageAccessStatus> {
        None
    }

    /// `OnForcePrivacyMode`: returns `kStateAllowed`.
    fn on_force_privacy_mode(&self, _request: &Self::Request) -> PrivacySetting {
        PrivacySetting::StateAllowed
    }

    /// `OnCancelURLRequestWithPolicyViolatingReferrerHeader`: returns `false`.
    fn on_cancel_url_request_with_policy_violating_referrer_header(
        &self,
        _request: &Self::Request,
        _target_url: &GURL,
        _referrer_url: &GURL,
    ) -> bool {
        false
    }

    /// `OnCanQueueReportingReport`: returns `true`.
    fn on_can_queue_reporting_report(&self, _origin: &Self::Origin) -> bool {
        true
    }

    /// `OnCanSendReportingReports`: passes all of `origins` to the callback.
    fn on_can_send_reporting_reports(
        &self,
        origins: BTreeSet<Self::Origin>,
        result_callback: Box<dyn FnOnce(BTreeSet<Self::Origin>)>,
    ) {
        result_callback(origins);
    }

    /// `OnCanSetReportingClient`: returns `true`.
    fn on_can_set_reporting_client(&self, _origin: &Self::Origin, _endpoint: &GURL) -> bool {
        true
    }

    /// `OnCanUseReportingClient`: returns `true`.
    fn on_can_use_reporting_client(&self, _origin: &Self::Origin, _endpoint: &GURL) -> bool {
        true
    }
}

/// A [`NetworkDelegateImpl`] as a [`NetworkDelegate`]. Each hook of the
/// `NetworkDelegate` trait calls the hook of the same name of the wrapped
/// implementation.
pub struct NetworkDelegateImplAdapter<T>(pub T);

impl<T: NetworkDelegateImpl> NetworkDelegate for NetworkDelegateImplAdapter<T> {
    type Request = T::Request;
    type RequestHeaders = T::RequestHeaders;
    type ResponseHeaders = T::ResponseHeaders;
    type SslInfo = T::SslInfo;
    type Origin = T::Origin;
    type CookieOptions = T::CookieOptions;
    type CanonicalCookie = T::CanonicalCookie;
    type CookieInclusionStatus = T::CookieInclusionStatus;
    type CookieAccess = T::CookieAccess;
    type StorageAccessStatus = T::StorageAccessStatus;

    fn on_before_url_request(
        &mut self,
        request: &mut Self::Request,
        callback: CompletionOnceCallback,
        new_url: &mut GURL,
    ) -> i32 {
        T::on_before_url_request(&mut self.0, request, callback, new_url)
    }

    fn on_before_start_transaction(
        &mut self,
        request: &mut Self::Request,
        headers: &Self::RequestHeaders,
        callback: OnBeforeStartTransactionCallback<Self::RequestHeaders>,
    ) -> i32 {
        T::on_before_start_transaction(&mut self.0, request, headers, callback)
    }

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
    ) -> i32 {
        T::on_headers_received(
            &mut self.0,
            request,
            callback,
            original_response_headers,
            override_response_headers,
            remote_endpoint,
            preserve_fragment_on_redirect_url,
            ssl_info,
        )
    }

    fn on_before_redirect(&mut self, request: &mut Self::Request, new_location: &GURL) {
        T::on_before_redirect(&mut self.0, request, new_location);
    }

    fn on_before_retry(&mut self, request: &mut Self::Request) {
        T::on_before_retry(&mut self.0, request);
    }

    fn on_response_started(&mut self, request: &mut Self::Request, net_error: i32) {
        T::on_response_started(&mut self.0, request, net_error);
    }

    fn on_completed(&mut self, request: &mut Self::Request, started: bool, net_error: i32) {
        T::on_completed(&mut self.0, request, started, net_error);
    }

    fn on_url_request_destroyed(&mut self, request: &mut Self::Request) {
        T::on_url_request_destroyed(&mut self.0, request);
    }

    fn on_pac_script_error(&mut self, line_number: i32, error: &[u16]) {
        T::on_pac_script_error(&mut self.0, line_number, error);
    }

    fn on_annotate_and_move_user_blocked_cookies(
        &mut self,
        request: &Self::Request,
        maybe_included_cookies: &mut Vec<Self::CookieAccess>,
        excluded_cookies: &mut Vec<Self::CookieAccess>,
    ) -> bool {
        T::on_annotate_and_move_user_blocked_cookies(
            &mut self.0,
            request,
            maybe_included_cookies,
            excluded_cookies,
        )
    }

    fn on_can_set_cookie(
        &mut self,
        request: &Self::Request,
        cookie: &Self::CanonicalCookie,
        options: &mut Self::CookieOptions,
        inclusion_status: &mut Self::CookieInclusionStatus,
    ) -> bool {
        T::on_can_set_cookie(&mut self.0, request, cookie, options, inclusion_status)
    }

    fn on_should_force_ignore_site_for_cookies(&mut self, request: &Self::Request) -> bool {
        T::on_should_force_ignore_site_for_cookies(&mut self.0, request)
    }

    fn on_force_privacy_mode(&self, request: &Self::Request) -> PrivacySetting {
        T::on_force_privacy_mode(&self.0, request)
    }

    fn on_cancel_url_request_with_policy_violating_referrer_header(
        &self,
        request: &Self::Request,
        target_url: &GURL,
        referrer_url: &GURL,
    ) -> bool {
        T::on_cancel_url_request_with_policy_violating_referrer_header(
            &self.0,
            request,
            target_url,
            referrer_url,
        )
    }

    fn on_can_queue_reporting_report(&self, origin: &Self::Origin) -> bool {
        T::on_can_queue_reporting_report(&self.0, origin)
    }

    fn on_can_send_reporting_reports(
        &self,
        origins: BTreeSet<Self::Origin>,
        result_callback: Box<dyn FnOnce(BTreeSet<Self::Origin>)>,
    ) {
        T::on_can_send_reporting_reports(&self.0, origins, result_callback);
    }

    fn on_can_set_reporting_client(&self, origin: &Self::Origin, endpoint: &GURL) -> bool {
        T::on_can_set_reporting_client(&self.0, origin, endpoint)
    }

    fn on_can_use_reporting_client(&self, origin: &Self::Origin, endpoint: &GURL) -> bool {
        T::on_can_use_reporting_client(&self.0, origin, endpoint)
    }

    fn on_get_storage_access_status(
        &self,
        request: &Self::Request,
        redirect_info: Option<&RedirectInfo>,
    ) -> Option<Self::StorageAccessStatus> {
        T::on_get_storage_access_status(&self.0, request, redirect_info)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use net_base_s2::load_flags::LOAD_NORMAL;

    /// A request with its load flags.
    struct Request {
        flags: i32,
    }

    impl LoadFlagsSource for Request {
        fn load_flags(&self) -> i32 {
            self.flags
        }
    }

    /// A cookie with its access result, for the defaults that move cookies.
    struct CookieAccess;

    impl CookieAccessEntry for CookieAccess {
        type ExclusionReason = ();

        fn is_partitioned(&self) -> bool {
            false
        }

        fn is_included(&self) -> bool {
            true
        }

        fn add_exclusion_reason(&mut self, _reason: ()) {}
    }

    /// An embedder that overrides no hook: every hook is the default.
    struct DefaultsOnly;

    impl NetworkDelegateImpl for DefaultsOnly {
        type Request = Request;
        type RequestHeaders = ();
        type ResponseHeaders = ();
        type SslInfo = ();
        type Origin = u8;
        type CookieOptions = ();
        type CanonicalCookie = ();
        type CookieInclusionStatus = ();
        type CookieAccess = CookieAccess;
        type StorageAccessStatus = u8;
    }

    #[test]
    fn request_hooks_return_defaults() {
        let mut delegate = NetworkDelegateImplAdapter(DefaultsOnly);
        let mut request = Request { flags: LOAD_NORMAL };
        let mut new_url = GURL::default();

        assert_eq!(
            delegate.on_before_url_request(&mut request, Box::new(|_| {}), &mut new_url),
            OK
        );
        // The URL is not changed.
        assert_eq!(format!("{new_url:?}"), format!("{:?}", GURL::default()));
        assert_eq!(
            delegate.on_before_start_transaction(&mut request, &(), Box::new(|_, _| {})),
            OK
        );
        delegate.on_before_redirect(&mut request, &GURL::default());
        delegate.on_before_retry(&mut request);
        delegate.on_response_started(&mut request, OK);
        delegate.on_completed(&mut request, true, OK);
        delegate.on_url_request_destroyed(&mut request);
        delegate.on_pac_script_error(3, &[b'x' as u16]);
    }

    #[test]
    fn cookie_hooks_return_defaults() {
        let mut delegate = NetworkDelegateImplAdapter(DefaultsOnly);
        let request = Request { flags: LOAD_NORMAL };
        let mut included = vec![CookieAccess];
        let mut excluded = Vec::new();

        assert!(delegate.annotate_and_move_user_blocked_cookies(
            &request,
            &mut included,
            &mut excluded
        ));
        assert_eq!(included.len(), 1);
        assert!(excluded.is_empty());

        assert!(delegate.can_set_cookie(&request, &(), &mut (), &mut ()));
        assert!(!delegate.should_force_ignore_site_for_cookies(&request));
        assert_eq!(delegate.get_storage_access_status(&request, None), None);
        assert_eq!(
            delegate.force_privacy_mode(&request),
            PrivacySetting::StateAllowed
        );
    }

    #[test]
    fn reporting_hooks_return_defaults() {
        let delegate = NetworkDelegateImplAdapter(DefaultsOnly);
        let request = Request { flags: LOAD_NORMAL };
        let endpoint = GURL::default();

        assert!(
            !delegate.cancel_url_request_with_policy_violating_referrer_header(
                &request, &endpoint, &endpoint
            )
        );
        assert!(delegate.can_queue_reporting_report(&1));
        assert!(delegate.can_set_reporting_client(&1, &endpoint));
        assert!(delegate.can_use_reporting_client(&1, &endpoint));

        // Every origin is passed on, in order.
        let origins: BTreeSet<u8> = [1, 2, 3].into_iter().collect();
        let received = std::rc::Rc::new(std::cell::RefCell::new(None));
        let sink = std::rc::Rc::clone(&received);
        delegate.can_send_reporting_reports(
            origins.clone(),
            Box::new(move |result| {
                *sink.borrow_mut() = Some(result);
            }),
        );
        assert_eq!(received.borrow().as_ref(), Some(&origins));
    }

    #[test]
    fn overridden_hook_is_used() {
        // An embedder that refuses to set cookies gets its own answer, and the
        // defaults for the other hooks.
        struct RefusesCookies;

        impl NetworkDelegateImpl for RefusesCookies {
            type Request = Request;
            type RequestHeaders = ();
            type ResponseHeaders = ();
            type SslInfo = ();
            type Origin = u8;
            type CookieOptions = ();
            type CanonicalCookie = ();
            type CookieInclusionStatus = ();
            type CookieAccess = CookieAccess;
            type StorageAccessStatus = u8;

            fn on_can_set_cookie(
                &mut self,
                _request: &Request,
                _cookie: &(),
                _options: &mut (),
                _inclusion_status: &mut (),
            ) -> bool {
                false
            }
        }

        let mut delegate = NetworkDelegateImplAdapter(RefusesCookies);
        let request = Request { flags: LOAD_NORMAL };
        assert!(!delegate.can_set_cookie(&request, &(), &mut (), &mut ()));
        assert!(delegate.can_queue_reporting_report(&1));
    }
}
