// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/device_bound_sessions/session_service.h` and
//! `session_service.cc`.
//!
//! `SessionService` is an interface, so it is a trait. The implementation,
//! `SessionServiceImpl`, is in `session_service_impl.cc`, which is not in this
//! crate. `create` takes the function that makes it.

use std::fmt;
use std::rc::Rc;

use chromium_base::observers::Subscription;
use chromium_base::time::Time;
use chromium_mojom::components::unexportable_keys::mojom::unexportable_key_service::UnexportableSigningKeyId;
use components_prefs_s1::unexportable_key_service::UnexportableKeyService;
use net_base_s1::schemeful_site::SchemefulSite;
use net_base_s4::isolation_info::IsolationInfo;
use net_cookies_s2::site_for_cookies::SiteForCookies;
use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_http_s1::http_request_headers::HttpRequestHeaders;
use net_http_s1::http_response_headers::HttpResponseHeaders;
use net_ssl_s1::ssl_cert_request_info::SSLCertRequestInfo;
use net_ssl_s1::x509_certificate::X509Certificate;
use net_url_request_s3::ssl_private_key::SSLPrivateKey;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

use crate::cookie_access_check_params::CookieAccessCheckParams;
use crate::dbsc_request::DbscRequest;
use crate::deletion_reason::DeletionReason;
use crate::refresh_result::RefreshResult;
use crate::registration_fetcher_param::RegistrationFetcherParam;
use crate::session::Session;
use crate::session_access::SessionAccess;
use crate::session_challenge_param::SessionChallengeParam;
use crate::session_display::SessionDisplay;
use crate::session_error::{ErrorType, SessionErrorOr};
use crate::session_event::SessionEvent;
use crate::session_key::{Id, SessionKey};
use crate::session_params::SessionParams;

/// `SessionPrewarmResult`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionPrewarmResult {
    pub results: Vec<RefreshResult>,
    pub earliest_next_refresh_time: Time,
}

impl Default for SessionPrewarmResult {
    fn default() -> Self {
        Self {
            results: Vec::new(),
            earliest_next_refresh_time: Time::MAX,
        }
    }
}

/// `SigningQuotaOperation`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SigningQuotaOperation {
    Registration,
    AttestedRegistration,
    Refresh,
    GenerateKey,
}

impl fmt::Display for SigningQuotaOperation {
    /// `AbslStringify`: the names used in logs.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            SigningQuotaOperation::Registration => "Registration",
            SigningQuotaOperation::AttestedRegistration => "AttestedRegistration",
            SigningQuotaOperation::Refresh => "Refresh",
            SigningQuotaOperation::GenerateKey => "GenerateKey",
        };
        f.write_str(name)
    }
}

/// `SelectClientCertificateCallback`.
pub type SelectClientCertificateCallback =
    Box<dyn FnOnce(Option<Rc<dyn X509Certificate>>, Option<Rc<dyn SSLPrivateKey>>, bool)>;

/// `SelectClientCertificateHandler`.
pub type SelectClientCertificateHandler =
    Rc<dyn Fn(&GURL, Rc<SSLCertRequestInfo>, SelectClientCertificateCallback)>;

/// `SessionService::OnAccessCallback`.
pub type OnAccessCallback = Rc<dyn Fn(&SessionAccess)>;
/// `SessionService::OnEventCallback`.
pub type OnEventCallback = Rc<dyn Fn(&SessionEvent)>;
/// `SessionService::RefreshCompleteCallback`.
pub type RefreshCompleteCallback = Box<dyn FnOnce(RefreshResult)>;
/// `SessionService::CookieAccessCallback`.
pub type CookieAccessCallback = Rc<dyn for<'a> Fn(&CookieAccessCheckParams<'a>) -> bool>;
/// `SessionService::PrewarmCallback`.
pub type PrewarmCallback = Box<dyn FnOnce(SessionPrewarmResult)>;
/// `SessionService::OriginAndSiteMatcher`.
pub type OriginAndSiteMatcher = Rc<dyn Fn(&Origin, &SchemefulSite) -> bool>;
/// `SessionService::KeyBindingCallback`.
pub type KeyBindingCallback = Box<dyn FnOnce(SessionErrorOr<String>)>;

/// `SessionService::DeferralParams`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeferralParams {
    pub is_pending_initialization: bool,
    pub session_id: Option<Id>,
}

impl DeferralParams {
    /// `DeferralParams()`: the session is still being initialized.
    pub fn pending() -> Self {
        Self {
            is_pending_initialization: true,
            session_id: None,
        }
    }

    /// `explicit DeferralParams(Session::Id)`.
    pub fn with_session_id(session_id: Id) -> Self {
        Self {
            is_pending_initialization: false,
            session_id: Some(session_id),
        }
    }
}

impl Default for DeferralParams {
    fn default() -> Self {
        Self::pending()
    }
}

/// `SessionService::SignedRefreshChallenge`.
#[derive(Clone, Debug, Default)]
pub struct SignedRefreshChallenge {
    pub signed_challenge: String,
    pub challenge: String,
    pub key_id: UnexportableSigningKeyId,
    pub audience_url: GURL,
}

/// `SessionService`: the service that keeps the device bound sessions.
pub trait SessionService {
    /// `RegisterBoundSession`.
    fn register_bound_session(
        &mut self,
        on_access_callback: OnAccessCallback,
        registration_params: RegistrationFetcherParam,
        isolation_info: &IsolationInfo,
        site_for_cookies: &SiteForCookies,
        net_log: &NetLogWithSource<'_>,
        original_request_initiator: &Option<Origin>,
    );

    /// `ShouldDefer`: `Some` when the request has to wait for a refresh.
    fn should_defer(
        &mut self,
        request: &DbscRequest<'_>,
        extra_headers: Option<&mut HttpRequestHeaders>,
    ) -> Option<DeferralParams>;

    /// `DeferRequestForRefresh`.
    fn defer_request_for_refresh(
        &mut self,
        request: &DbscRequest<'_>,
        deferral: DeferralParams,
        callback: RefreshCompleteCallback,
    );

    /// `SetChallengeForBoundSession`.
    fn set_challenge_for_bound_session(
        &mut self,
        on_access_callback: OnAccessCallback,
        request: &DbscRequest<'_>,
        param: &SessionChallengeParam,
    );

    /// `GetAllSessionsAsync`.
    fn get_all_sessions_async(&mut self, callback: Box<dyn FnOnce(Vec<SessionKey>)>);

    /// `GetAllSessionDisplaysAsync`.
    fn get_all_session_displays_async(&mut self, callback: Box<dyn FnOnce(Vec<SessionDisplay>)>);

    /// `DeleteSessionAndNotify`.
    fn delete_session_and_notify(
        &mut self,
        reason: DeletionReason,
        session_key: &SessionKey,
        per_request_callback: OnAccessCallback,
    );

    /// `DeleteAllSessions`.
    fn delete_all_sessions(
        &mut self,
        reason: DeletionReason,
        created_after_time: Option<Time>,
        created_before_time: Option<Time>,
        origin_and_site_matcher: OriginAndSiteMatcher,
        completion_callback: Box<dyn FnOnce()>,
    );

    /// `AddObserver`. The subscription removes the observer when it is dropped.
    fn add_observer(&mut self, url: &GURL, callback: OnAccessCallback) -> Subscription;

    /// `AddEventObserver`. The subscription removes the observer when it is
    /// dropped.
    fn add_event_observer(&mut self, callback: OnEventCallback) -> Subscription;

    /// `GetSession`.
    fn get_session(&self, session_key: &SessionKey) -> Option<&Session>;

    /// `AddSession`.
    fn add_session(
        &mut self,
        site: &SchemefulSite,
        params: SessionParams,
        wrapped_key: &[u8],
        callback: Box<dyn FnOnce(ErrorType)>,
    );

    /// `GetLatestSignedRefreshChallenge`.
    fn get_latest_signed_refresh_challenge(
        &mut self,
        session_key: &SessionKey,
    ) -> Option<&SignedRefreshChallenge>;

    /// `SetLatestSignedRefreshChallenge`.
    fn set_latest_signed_refresh_challenge(
        &mut self,
        session_key: SessionKey,
        signed_refresh_challenge: SignedRefreshChallenge,
    );

    /// `TryConsumeSigningQuota`.
    fn try_consume_signing_quota(
        &mut self,
        site: &SchemefulSite,
        operation: SigningQuotaOperation,
    ) -> bool;

    /// `HandleResponseHeaders`. The headers may be absent.
    fn handle_response_headers(
        &mut self,
        request: &DbscRequest<'_>,
        headers: Option<&mut HttpResponseHeaders>,
    );

    /// `HandleGenerateKeyHeader`.
    fn handle_generate_key_header(
        &mut self,
        request: &DbscRequest<'_>,
        headers: &HttpResponseHeaders,
        callback: KeyBindingCallback,
    ) -> bool;

    /// `SelectClientCertificate`.
    fn select_client_certificate(
        &mut self,
        url: &GURL,
        cert_info: Rc<SSLCertRequestInfo>,
        callback: SelectClientCertificateCallback,
    );

    /// `PrewarmSessionsForUrl`.
    fn prewarm_sessions_for_url(&mut self, url: &GURL, callback: PrewarmCallback);
}

/// `SessionService::Create`: the service for a request context, or `None`.
///
/// `enabled` is the `BUILDFLAG(ENABLE_DEVICE_BOUND_SESSIONS)` of the C++. When
/// it is false the C++ returns `nullptr` at once, so no key service is looked
/// up and `make_service` is not called.
///
/// The request's own key service is used if it has one. Otherwise the shared
/// key service is used, which the C++ gets from `UnexportableKeyServiceFactory`.
/// `make_service` makes the implementation from that service. It is
/// `SessionServiceImpl` in C++, and it also loads the saved sessions. The
/// implementation's type is `T`, which is `Box<dyn SessionService>` for callers.
pub fn create<'a, T>(
    enabled: bool,
    request_key_service: Option<&'a dyn UnexportableKeyService>,
    shared_key_service: impl FnOnce() -> Option<&'a dyn UnexportableKeyService>,
    make_service: impl FnOnce(&'a dyn UnexportableKeyService) -> T,
) -> Option<T> {
    if !enabled {
        return None;
    }
    let service = match request_key_service {
        Some(service) => service,
        None => shared_key_service()?,
    };
    Some(make_service(service))
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    #[test]
    fn create_returns_none_when_disabled_without_looking_up_keys() {
        let shared_looked_up = Cell::new(false);
        let made = Cell::new(false);
        let service = create::<u8>(
            false,
            None,
            || {
                shared_looked_up.set(true);
                None
            },
            |_| {
                made.set(true);
                1
            },
        );
        assert_eq!(service, None);
        assert!(!shared_looked_up.get());
        assert!(!made.get());
    }

    #[test]
    fn create_returns_none_without_any_key_service() {
        let made = Cell::new(false);
        let service = create::<u8>(
            true,
            None,
            || None,
            |_| {
                made.set(true);
                1
            },
        );
        assert_eq!(service, None);
        assert!(!made.get());
    }
}
