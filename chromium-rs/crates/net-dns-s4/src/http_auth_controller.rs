// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/http_auth_controller.{h,cc}`: the HTTP authentication of
//! one proxy or origin for one request.
//!
//! The C++ class is reference-counted and shared by transactions. Here the
//! owner holds the controller. The C++ `HttpAuthCache*` is passed to each call
//! that reads or changes the cache, because the session owns the cache by
//! value. The factory and host resolver are borrowed for the lifetime `'a`, and
//! so is the NetLog of the controller.
//!
//! Asynchronous token generation: the C++ binds the handler's completion to
//! `OnGenerateAuthTokenDone`, which runs the caller's callback. Here the
//! handler's completion stores its result in a slot. The owner then calls
//! [`HttpAuthController::complete_generate_auth_token`] with the cache, and
//! that runs the callback.
//!
//! The URL is canonical, so its path is ASCII and is kept as a `String`.
//! `ChallengeInfo::challenge` is the challenge text, which is read as UTF-8
//! with replacement characters where it is not valid.

use std::cell::Cell;
use std::collections::BTreeSet;
use std::rc::Rc;
use std::sync::Arc;

use chromium_base::metrics::Histograms;
use chromium_base::value::{Dict, Value};
use net_base_s2::net_error_list::{
    ERR_INVALID_AUTH_CREDENTIALS, ERR_INVALID_HANDLE, ERR_IO_PENDING,
    ERR_MISCONFIGURED_AUTH_ENVIRONMENT, ERR_MISSING_AUTH_CREDENTIALS, ERR_PROXY_AUTH_UNSUPPORTED,
    ERR_UNDOCUMENTED_SECURITY_LIBRARY_STATUS, ERR_UNEXPECTED_SECURITY_LIBRARY_STATUS,
    ERR_UNSUPPORTED_AUTH_SCHEME, OK,
};
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s4::auth::{AuthChallengeInfo, AuthCredentials};
use net_base_s4::network_anonymization_key::NetworkAnonymizationKey;
use net_dns_s1::host_resolver::HostResolver;
use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_http_s1::http_request_headers::HttpRequestHeaders;
use net_http_s1::http_response_headers::HttpResponseHeaders;
use net_http_s4::http_request_info::HttpRequestInfo;
use net_http_s7::http_auth::auth::{
    choose_best_challenge, get_auth_target_string, get_authorization_header_name,
    handle_challenge_response, scheme_to_string, AuthorizationResult, Identity, IdentitySource,
    Scheme, Target,
};
use net_http_s7::http_auth_handler::HttpAuthHandler;
use net_http_s7::http_auth_handler_factory::HttpAuthHandlerFactory;
use net_http_s8::http_auth_cache::HttpAuthCache;
use net_log_s1::net_log_capture_mode::{sanitize_url_for_net_log, NetLogCaptureMode};
use net_log_s1::net_log_event_type::NetLogEventPhase;
use net_log_s1::net_log_event_type::NetLogEventType;
use net_log_s1::net_log_source_type::NetLogSourceType;
use net_ssl_s1::ssl_info::SSLInfo;
use net_ssl_s1::x509_certificate::X509Certificate;
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;
use url_s3::scheme_host_port::SchemeHostPort;

/// The `UMA` name of the authentication events, `Net.HttpAuthCount`.
const HTTP_AUTH_COUNT: &str = "Net.HttpAuthCount";
/// The `UMA` name of the authentication targets, `Net.HttpAuthTarget`.
const HTTP_AUTH_TARGET: &str = "Net.HttpAuthTarget";

/// The events that are counted, `HttpAuthController::AuthEvent`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AuthEvent {
    Start = 0,
    Reject = 1,
}

/// The number of [`AuthEvent`] values, `AUTH_EVENT_MAX`.
const AUTH_EVENT_MAX: i64 = 2;

/// The targets of the authentication histogram, `AuthTarget`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AuthTarget {
    Proxy = 0,
    SecureProxy = 1,
    Server = 2,
    SecureServer = 3,
}

/// The number of [`AuthTarget`] values, `AUTH_TARGET_MAX`.
const AUTH_TARGET_MAX: i64 = 4;

/// `InvalidateHandlerAction`: what to do with the handler, and with the
/// credentials in the cache, when the handler is dropped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InvalidateHandlerAction {
    /// `INVALIDATE_HANDLER_AND_CACHED_CREDENTIALS`.
    AndCachedCredentials,
    /// `INVALIDATE_HANDLER_AND_DISABLE_SCHEME`.
    AndDisableScheme,
    /// `INVALIDATE_HANDLER`.
    Only,
}

/// `ServerCertMatches`: true if the two certificates are the same object, or
/// if their DER bytes match, ignoring the chain.
fn server_cert_matches(
    handler_cert: Option<&Arc<dyn X509Certificate>>,
    challenge_cert: Option<&Arc<dyn X509Certificate>>,
) -> bool {
    match (handler_cert, challenge_cert) {
        (None, None) => true,
        (Some(handler_cert), Some(challenge_cert)) => {
            Arc::ptr_eq(handler_cert, challenge_cert)
                || handler_cert.equals_excluding_chain(challenge_cert.as_ref())
        }
        _ => false,
    }
}

/// `DetermineAuthTarget`: the histogram target of a handler. `None` for a
/// target that is not a proxy or a server, which C++ marks `NOTREACHED`.
fn determine_auth_target(handler: &dyn HttpAuthHandler<'_>) -> Option<AuthTarget> {
    let secure = GURL::scheme_is_cryptographic_str(handler.state().scheme_host_port.scheme());
    match handler.target() {
        Target::Proxy if secure => Some(AuthTarget::SecureProxy),
        Target::Proxy => Some(AuthTarget::Proxy),
        Target::Server if secure => Some(AuthTarget::SecureServer),
        Target::Server => Some(AuthTarget::Server),
        Target::None => None,
    }
}

/// `ControllerParamsToValue`: the parameters of the controller's NetLog event.
fn controller_params_to_value<D: UrlFunctions>(
    deps: &D,
    target: Target,
    url: &GURL,
    capture_mode: NetLogCaptureMode,
) -> Dict {
    let mut params = Dict::new();
    params.insert(
        "target".to_owned(),
        Value::String(
            get_auth_target_string(target)
                .unwrap_or_default()
                .to_owned(),
        ),
    );
    let sanitized = sanitize_url_for_net_log(deps, url, capture_mode);
    params.insert(
        "url".to_owned(),
        Value::String(String::from_utf8_lossy(&sanitized).into_owned()),
    );
    params
}

/// The state of the HTTP authentication of one proxy or origin, for one
/// request. `HttpAuthController` in C++.
pub struct HttpAuthController<'a, D: UrlFunctions> {
    /// The dependencies of the URL functions, for the NetLog.
    deps: &'a D,
    /// `target_`.
    target: Target,
    /// `auth_url_`.
    auth_url: GURL,
    /// `auth_scheme_host_port_`.
    auth_scheme_host_port: SchemeHostPort,
    /// `auth_path_`.
    auth_path: String,
    /// `network_anonymization_key_`.
    network_anonymization_key: NetworkAnonymizationKey,
    /// `handler_`.
    handler: Option<Box<dyn HttpAuthHandler<'a> + 'a>>,
    /// `handler_server_cert_`: the server certificate when the handler was made.
    handler_server_cert: Option<Arc<dyn X509Certificate>>,
    /// `identity_`.
    identity: Identity,
    /// `auth_token_`: the token that the next request sends.
    auth_token: String,
    /// `auth_info_`: the challenge that the caller must answer.
    auth_info: Option<AuthChallengeInfo>,
    /// `embedded_identity_used_`.
    embedded_identity_used: bool,
    /// `default_credentials_used_`.
    default_credentials_used: bool,
    /// `has_handled_challenge_`.
    has_handled_challenge: bool,
    /// `http_auth_handler_factory_`.
    http_auth_handler_factory: &'a dyn HttpAuthHandlerFactory<'a>,
    /// `host_resolver_`.
    host_resolver: Option<&'a dyn HostResolver>,
    /// The histograms that the authentication events go to.
    histograms: Histograms,
    /// `disabled_schemes_`.
    disabled_schemes: BTreeSet<Scheme>,
    /// `callback_`: the caller's callback of an asynchronous token.
    callback: Option<CompletionOnceCallback>,
    /// `net_log_`.
    net_log: NetLogWithSource<'a>,
    /// The result of an asynchronous token, which the handler's completion
    /// stores. See [`HttpAuthController::complete_generate_auth_token`].
    generate_result: Rc<Cell<Option<i32>>>,
}

impl<'a, D: UrlFunctions> HttpAuthController<'a, D> {
    /// `HttpAuthController::HttpAuthController`. The C++ DCHECKs are
    /// `debug_assert`s.
    pub fn new(
        deps: &'a D,
        target: Target,
        auth_url: GURL,
        network_anonymization_key: NetworkAnonymizationKey,
        http_auth_handler_factory: &'a dyn HttpAuthHandlerFactory<'a>,
        host_resolver: Option<&'a dyn HostResolver>,
        histograms: Histograms,
    ) -> Self {
        let auth_scheme_host_port = SchemeHostPort::from_gurl(deps, &auth_url);
        let auth_path = String::from_utf8_lossy(&auth_url.get_path()).into_owned();
        debug_assert!(target != Target::Proxy || auth_path == "/");
        debug_assert!(auth_scheme_host_port.is_valid());
        Self {
            deps,
            target,
            auth_url,
            auth_scheme_host_port,
            auth_path,
            network_anonymization_key,
            handler: None,
            handler_server_cert: None,
            identity: Identity::default(),
            auth_token: String::new(),
            auth_info: None,
            embedded_identity_used: false,
            default_credentials_used: false,
            has_handled_challenge: false,
            http_auth_handler_factory,
            host_resolver,
            histograms,
            disabled_schemes: BTreeSet::new(),
            callback: None,
            net_log: NetLogWithSource::default(),
            generate_result: Rc::new(Cell::new(None)),
        }
    }

    /// `MaybeGenerateAuthToken`. Returns `OK` if no token is needed, or the
    /// result of generating one. If the result is `ERR_IO_PENDING`, `callback`
    /// runs when [`Self::complete_generate_auth_token`] is called after the
    /// handler finishes.
    pub fn maybe_generate_auth_token(
        &mut self,
        cache: &mut HttpAuthCache,
        request: &HttpRequestInfo,
        ssl_info: &SSLInfo,
        callback: Option<CompletionOnceCallback>,
        caller_net_log: &NetLogWithSource<'a>,
    ) -> i32 {
        debug_assert!(self.auth_info.is_none());

        // A connection-based handler derives per-connection state from the
        // server certificate at creation time. If the connection now presents
        // another certificate, drop the handler instead of using that state.
        self.invalidate_if_server_cert_changed(ssl_info.cert.as_ref());

        let needs_auth = self.have_auth() || self.select_preemptive_auth(cache, caller_net_log);
        if !needs_auth {
            return OK;
        }
        self.net_log.begin_event_referencing_source(
            NetLogEventType::AuthGenerateToken,
            caller_net_log.source(),
        );

        let done = Rc::clone(&self.generate_result);
        let completion: CompletionOnceCallback = Box::new(move |rv| done.set(Some(rv)));
        // The field borrows are kept apart, so that the handler and the
        // identity can be read while the handler changes its state.
        let credentials = if self.identity.source != IdentitySource::DefaultCredentials {
            Some(&self.identity.credentials)
        } else {
            None
        };
        debug_assert!(self.auth_token.is_empty());
        debug_assert!(self.callback.is_none());
        let Some(handler) = self.handler.as_mut() else {
            debug_assert!(false, "HaveAuth implies a handler");
            return ERR_UNEXPECTED_SECURITY_LIBRARY_STATUS;
        };
        let rv =
            handler.generate_auth_token(credentials, request, completion, &mut self.auth_token);

        if rv == ERR_IO_PENDING {
            self.callback = callback;
            return rv;
        }
        // C++ runs the completion only for an asynchronous result. Drop any
        // value that a synchronous completion left behind, so that a later
        // `complete_generate_auth_token` does not apply it.
        self.generate_result.set(None);
        self.handle_generate_token_result(cache, rv)
    }

    /// `OnGenerateAuthTokenDone`, run by the owner once the handler has finished
    /// an asynchronous token. Returns false if no token is waiting. Otherwise
    /// the result is handled, and the caller's callback runs with it.
    pub fn complete_generate_auth_token(&mut self, cache: &mut HttpAuthCache) -> bool {
        let Some(result) = self.generate_result.take() else {
            return false;
        };
        let result = self.handle_generate_token_result(cache, result);
        if let Some(callback) = self.callback.take() {
            callback(result);
        }
        true
    }

    /// `AddAuthorizationHeader`. Adds the token of the last generation to
    /// `authorization_headers`, and clears it. An empty token adds nothing.
    pub fn add_authorization_header(&mut self, authorization_headers: &mut HttpRequestHeaders) {
        debug_assert!(self.have_auth());
        // The token can be empty after a permanent error, when the request is retried.
        if !self.auth_token.is_empty() {
            if let Some(name) = get_authorization_header_name(self.target) {
                authorization_headers.set_header(name.as_bytes(), self.auth_token.as_bytes());
            }
            self.auth_token.clear();
        }
    }

    /// `HandleAuthChallenge`. Returns `OK` when the challenge was handled, or
    /// `ERR_PROXY_AUTH_UNSUPPORTED` when a tunnel cannot be established.
    #[allow(clippy::too_many_arguments)]
    pub fn handle_auth_challenge(
        &mut self,
        cache: &mut HttpAuthCache,
        headers: &HttpResponseHeaders,
        ssl_info: &SSLInfo,
        do_not_send_server_auth: bool,
        establishing_tunnel: bool,
        caller_net_log: &NetLogWithSource<'a>,
    ) -> i32 {
        debug_assert!(self.auth_scheme_host_port.is_valid());
        debug_assert!(self.auth_info.is_none());

        self.has_handled_challenge = true;
        self.bind_to_calling_net_log(caller_net_log);
        self.net_log.begin_event_referencing_source(
            NetLogEventType::AuthHandleChallenge,
            caller_net_log.source(),
        );

        // The handler derives channel bindings from the certificate at creation
        // time, so a changed certificate ends it.
        self.invalidate_if_server_cert_changed(ssl_info.cert.as_ref());

        // Give the existing handler the first try. This also evicts the cache
        // entry if the previous challenge was rejected, or has a stale nonce.
        if self.have_auth() {
            let mut challenge_used = Vec::new();
            let target = self.target;
            let result = match self.handler.as_mut() {
                Some(handler) => handle_challenge_response(
                    handler.as_mut(),
                    headers,
                    target,
                    &self.disabled_schemes,
                    &mut challenge_used,
                ),
                None => AuthorizationResult::Reject,
            };
            match result {
                AuthorizationResult::Accept => {}
                AuthorizationResult::Invalid => {
                    self.invalidate_current_handler(
                        cache,
                        InvalidateHandlerAction::AndCachedCredentials,
                    );
                }
                AuthorizationResult::Reject => {
                    self.histogram_auth_event(AuthEvent::Reject);
                    self.invalidate_current_handler(
                        cache,
                        InvalidateHandlerAction::AndCachedCredentials,
                    );
                }
                AuthorizationResult::Stale => {
                    let stale_updated = match self.handler.as_ref() {
                        Some(handler) => match handler.auth_scheme() {
                            Some(scheme) => cache.update_stale_challenge(
                                &self.auth_scheme_host_port,
                                self.target,
                                &handler.state().realm,
                                scheme,
                                &self.network_anonymization_key,
                                &challenge_used,
                            ),
                            None => false,
                        },
                        None => false,
                    };
                    if stale_updated {
                        self.invalidate_current_handler(cache, InvalidateHandlerAction::Only);
                    } else {
                        // A server may issue a stale response when the entry is
                        // not in the cache. The current value is evicted.
                        self.invalidate_current_handler(
                            cache,
                            InvalidateHandlerAction::AndCachedCredentials,
                        );
                    }
                }
                AuthorizationResult::DifferentRealm => {
                    // The realm changed, so the credentials of the old realm
                    // are dropped. A rejected preemptive authorization keeps them.
                    let action = if self.identity.source == IdentitySource::PathLookup {
                        InvalidateHandlerAction::Only
                    } else {
                        InvalidateHandlerAction::AndCachedCredentials
                    };
                    self.invalidate_current_handler(cache, action);
                }
            }
        }

        self.identity.invalid = true;
        let can_send_auth = self.target != Target::Server || !do_not_send_server_auth;

        loop {
            if self.handler.is_none() && can_send_auth {
                // Find the best supported challenge.
                let best = choose_best_challenge(
                    self.http_auth_handler_factory,
                    headers,
                    ssl_info,
                    &self.network_anonymization_key,
                    self.target,
                    &self.auth_scheme_host_port,
                    &self.disabled_schemes,
                    &self.net_log,
                    self.host_resolver,
                );
                // A handler without a scheme cannot be disabled, so it would be
                // chosen again and the loop would not end. C++ handlers always
                // have a scheme, so such a handler is not used.
                if let Some(best) = best.filter(|handler| handler.auth_scheme().is_some()) {
                    self.handler = Some(best);
                    self.handler_server_cert = ssl_info.cert.clone();
                    self.histogram_auth_event(AuthEvent::Start);
                }
            }

            if self.handler.is_none() {
                if establishing_tunnel {
                    // Showing an error page would let an active attacker
                    // choose its contents, so the tunnel just fails.
                    debug_assert_eq!(self.target, Target::Proxy);
                    self.net_log.end_event_with_net_error_code(
                        NetLogEventType::AuthHandleChallenge,
                        ERR_PROXY_AUTH_UNSUPPORTED,
                    );
                    return ERR_PROXY_AUTH_UNSUPPORTED;
                }
                // No supported challenge: the transaction goes on and shows the
                // error page.
                self.net_log.end_event(NetLogEventType::AuthHandleChallenge);
                return OK;
            }

            let (needs_identity, allows_explicit) = match self.handler.as_ref() {
                Some(handler) => (
                    handler.needs_identity(),
                    handler.allows_explicit_credentials(),
                ),
                None => (false, false),
            };
            if needs_identity {
                // Pick an identity to try from the URL and the cache.
                self.select_next_auth_identity_to_try(cache);
            } else {
                // Use the existing identity, or none.
                self.identity.invalid = false;
            }

            // From here on, the step can be restarted.
            if self.identity.invalid {
                // All identities are exhausted.
                if !allows_explicit {
                    // The scheme does not take explicit credentials, so another
                    // scheme must be chosen.
                    self.histogram_auth_event(AuthEvent::Reject);
                    self.invalidate_current_handler(
                        cache,
                        InvalidateHandlerAction::AndDisableScheme,
                    );
                } else {
                    // Pass the challenge to the caller.
                    self.populate_auth_challenge();
                }
            }

            // Without a handler, the choice was invalidated and is tried again.
            if self.handler.is_some() {
                break;
            }
        }
        self.net_log.end_event(NetLogEventType::AuthHandleChallenge);
        OK
    }

    /// `ResetAuth`. Sets the credentials after the caller asked for them, and
    /// adds the entry to the cache before the request restarts.
    pub fn reset_auth(&mut self, cache: &mut HttpAuthCache, credentials: &AuthCredentials) {
        debug_assert!(self.identity.invalid || credentials.is_empty());

        if self.identity.invalid {
            // Update the credentials.
            self.identity.source = IdentitySource::External;
            self.identity.invalid = false;
            self.identity.credentials = credentials.clone();

            // The challenge info is no longer needed.
            self.auth_info = None;
        }

        debug_assert!(self.identity.source != IdentitySource::PathLookup);

        // Add the entry before the restart, so that other transactions see it.
        // An entry for the same realm is updated.
        match self.identity.source {
            IdentitySource::None | IdentitySource::DefaultCredentials => {}
            _ => {
                if let Some(handler) = self.handler.as_ref() {
                    if let Some(scheme) = handler.auth_scheme() {
                        cache.add(
                            &self.auth_scheme_host_port,
                            self.target,
                            &handler.state().realm,
                            scheme,
                            &self.network_anonymization_key,
                            &handler.state().auth_challenge,
                            &self.identity.credentials,
                            &self.auth_path,
                        );
                    }
                }
            }
        }
    }

    /// `HaveAuthHandler`.
    pub fn have_auth_handler(&self) -> bool {
        self.handler.is_some()
    }

    /// `HaveAuth`: there is a handler, and an identity that is not invalid.
    pub fn have_auth(&self) -> bool {
        self.handler.is_some() && !self.identity.invalid
    }

    /// `has_handled_challenge()`.
    pub fn has_handled_challenge(&self) -> bool {
        self.has_handled_challenge
    }

    /// `MatchesSchemeHostPort`: true if `scheme_host_port` is the one of this
    /// controller.
    pub fn matches_scheme_host_port(&self, scheme_host_port: &SchemeHostPort) -> bool {
        self.auth_scheme_host_port == *scheme_host_port
    }

    /// `NeedsHTTP11`: a connection-based handler needs HTTP/1.1.
    pub fn needs_http11(&self) -> bool {
        self.handler
            .as_ref()
            .is_some_and(|handler| handler.is_connection_based())
    }

    /// `TakeAuthInfo`: swaps the challenge info with `other`.
    pub fn take_auth_info(&mut self, other: &mut Option<AuthChallengeInfo>) {
        std::mem::swap(&mut self.auth_info, other);
    }

    /// `IsAuthSchemeDisabled`.
    pub fn is_auth_scheme_disabled(&self, scheme: Scheme) -> bool {
        self.disabled_schemes.contains(&scheme)
    }

    /// `DisableAuthScheme`.
    pub fn disable_auth_scheme(&mut self, scheme: Scheme) {
        self.disabled_schemes.insert(scheme);
    }

    /// `DisableEmbeddedIdentity`: the identity in the URL is not used again.
    pub fn disable_embedded_identity(&mut self) {
        self.embedded_identity_used = true;
    }

    /// `OnConnectionClosed`: the handler is dropped, since it belongs to the
    /// connection that closed.
    pub fn on_connection_closed(&mut self) {
        self.prepare_identity_for_reuse();
        self.drop_handler();
    }

    /// `BindToCallingNetLog`: makes this controller's NetLog source a child of
    /// the caller's.
    fn bind_to_calling_net_log(&mut self, caller_net_log: &NetLogWithSource<'a>) {
        if !self.net_log.source().is_valid() {
            self.net_log = NetLogWithSource::make(
                caller_net_log.net_log(),
                NetLogSourceType::HttpAuthController,
            );
            let deps = self.deps;
            let target = self.target;
            let url = &self.auth_url;
            self.net_log.add_entry_with_capture_mode(
                NetLogEventType::AuthController,
                NetLogEventPhase::Begin,
                |capture_mode| controller_params_to_value(deps, target, url, capture_mode),
            );
        }
        caller_net_log.add_event_referencing_source(
            NetLogEventType::AuthBoundToController,
            self.net_log.source(),
        );
    }

    /// `SelectPreemptiveAuth`: makes a handler from the cache entry of the path,
    /// if there is one. Returns true if the handler was made.
    fn select_preemptive_auth(
        &mut self,
        cache: &mut HttpAuthCache,
        caller_net_log: &NetLogWithSource<'a>,
    ) -> bool {
        debug_assert!(!self.have_auth());
        debug_assert!(self.identity.invalid);

        // A URL with a user name and password is used only after a challenge.
        if self.auth_url.has_username() {
            return false;
        }

        let Some(entry) = cache.lookup_by_path(
            &self.auth_scheme_host_port,
            self.target,
            &self.network_anonymization_key,
            &self.auth_path,
        ) else {
            return false;
        };

        self.bind_to_calling_net_log(caller_net_log);

        // The handler is made from the previous challenge.
        let challenge = entry.auth_challenge().to_vec();
        let nonce_count = entry.increment_nonce_count();
        let credentials = entry.credentials().clone();
        let factory = self.http_auth_handler_factory;
        let created = factory.create_preemptive_auth_handler_from_string(
            &challenge,
            self.target,
            &self.network_anonymization_key,
            &self.auth_scheme_host_port,
            nonce_count,
            &self.net_log,
            self.host_resolver,
        );
        let handler = match created {
            Ok(Some(handler)) => handler,
            _ => return false,
        };

        self.identity.source = IdentitySource::PathLookup;
        self.identity.invalid = false;
        self.identity.credentials = credentials;
        self.handler = Some(handler);
        self.handler_server_cert = None;
        true
    }

    /// `InvalidateCurrentHandler`: drops the handler, and does the cache and
    /// scheme work of `action`.
    fn invalidate_current_handler(
        &mut self,
        cache: &mut HttpAuthCache,
        action: InvalidateHandlerAction,
    ) {
        debug_assert!(self.handler.is_some());
        match action {
            InvalidateHandlerAction::AndCachedCredentials => {
                self.invalidate_rejected_auth_from_cache(cache);
            }
            InvalidateHandlerAction::AndDisableScheme => {
                if let Some(scheme) = self.handler.as_ref().and_then(|h| h.auth_scheme()) {
                    self.disable_auth_scheme(scheme);
                }
            }
            InvalidateHandlerAction::Only => {
                self.prepare_identity_for_reuse();
            }
        }
        self.drop_handler();
    }

    /// Drops the handler, its server certificate and the identity. This is the
    /// end of `InvalidateCurrentHandler`.
    fn drop_handler(&mut self) {
        self.handler = None;
        self.handler_server_cert = None;
        self.identity = Identity::default();
    }

    /// `InvalidateRejectedAuthFromCache`: removes the cache entry of the
    /// identity that failed. The credentials must match, since the entry may be
    /// newer than the one that was used.
    fn invalidate_rejected_auth_from_cache(&mut self, cache: &mut HttpAuthCache) {
        debug_assert!(self.have_auth());
        let Some(handler) = self.handler.as_ref() else {
            return;
        };
        let Some(scheme) = handler.auth_scheme() else {
            return;
        };
        cache.remove(
            &self.auth_scheme_host_port,
            self.target,
            &handler.state().realm,
            scheme,
            &self.network_anonymization_key,
            &self.identity.credentials,
        );
    }

    /// `PrepareIdentityForReuse`: a default-credentials or embedded identity that
    /// failed can be tried again later.
    fn prepare_identity_for_reuse(&mut self) {
        if self.identity.invalid {
            return;
        }
        match self.identity.source {
            IdentitySource::DefaultCredentials => {
                debug_assert!(self.default_credentials_used);
                self.default_credentials_used = false;
            }
            IdentitySource::Url => {
                debug_assert!(self.embedded_identity_used);
                self.embedded_identity_used = false;
            }
            IdentitySource::None
            | IdentitySource::PathLookup
            | IdentitySource::RealmLookup
            | IdentitySource::External => {}
        }
    }

    /// `SelectNextAuthIdentityToTry`: picks the next identity. Returns true if
    /// there is one, which is then in `identity`.
    fn select_next_auth_identity_to_try(&mut self, cache: &mut HttpAuthCache) -> bool {
        debug_assert!(self.handler.is_some());
        debug_assert!(self.identity.invalid);

        // The user name and password in the URL come first.
        if self.target == Target::Server
            && self.auth_url.has_username()
            && !self.embedded_identity_used
        {
            self.identity.source = IdentitySource::Url;
            self.identity.invalid = false;
            let (username, password) = net_base_s1::url_util::get_identity_from_url(&self.auth_url);
            self.identity.credentials.set(&username, &password);
            self.embedded_identity_used = true;
            // C++ does not combine a blank password with one from the cache.
            return true;
        }

        let Some(handler) = self.handler.as_ref() else {
            return false;
        };
        let realm = handler.state().realm.clone();
        // The cache is keyed by scheme, so a handler without a scheme (not
        // possible in C++) has no entry. The default credentials step still runs.
        if let Some(scheme) = handler.auth_scheme() {
            // The cache entry for the realm comes next.
            if let Some(entry) = cache.lookup(
                &self.auth_scheme_host_port,
                self.target,
                &realm,
                scheme,
                &self.network_anonymization_key,
            ) {
                let credentials = entry.credentials().clone();
                self.identity.source = IdentitySource::RealmLookup;
                self.identity.invalid = false;
                self.identity.credentials = credentials;
                return true;
            }
        }

        // Default credentials (single sign-on) are tried once, and only after the
        // cache, so that a failed single sign-on does not block the cache.
        let allows_default = self
            .handler
            .as_ref()
            .is_some_and(|handler| handler.allows_default_credentials());
        if !self.default_credentials_used && allows_default {
            self.identity.source = IdentitySource::DefaultCredentials;
            self.identity.invalid = false;
            self.default_credentials_used = true;
            return true;
        }

        false
    }

    /// `PopulateAuthChallenge`: the challenge info that the caller reads.
    fn populate_auth_challenge(&mut self) {
        let Some(handler) = self.handler.as_ref() else {
            return;
        };
        // C++ always fills the info. A handler without a scheme (not possible in
        // C++) gets an empty scheme string.
        let scheme = handler.auth_scheme().map_or("", scheme_to_string);
        self.auth_info = Some(AuthChallengeInfo {
            is_proxy: self.target == Target::Proxy,
            challenger: self.auth_scheme_host_port.clone(),
            scheme: scheme.to_owned(),
            realm: handler.state().realm.clone(),
            path: self.auth_path.clone(),
            challenge: String::from_utf8_lossy(&handler.state().auth_challenge).into_owned(),
        });
    }

    /// `HandleGenerateTokenResult`: handles the errors that invalidate the
    /// handler or the scheme. Returns the result for the caller.
    fn handle_generate_token_result(&mut self, cache: &mut HttpAuthCache, result: i32) -> i32 {
        self.net_log
            .end_event_with_net_error_code(NetLogEventType::AuthGenerateToken, result);
        match result {
            // The credential handle is invalid. The identity is dropped, but the
            // scheme stays usable, which lets another identity be tried. See
            // https://crbug.com/648366.
            ERR_INVALID_HANDLE | ERR_INVALID_AUTH_CREDENTIALS => {
                self.invalidate_current_handler(
                    cache,
                    InvalidateHandlerAction::AndCachedCredentials,
                );
                self.auth_token.clear();
                OK
            }

            // Occurs with GSSAPI when the user has not logged in. The scheme is
            // disabled unless explicit credentials can be used.
            ERR_MISSING_AUTH_CREDENTIALS => {
                let allows_explicit = self
                    .handler
                    .as_ref()
                    .is_some_and(|handler| handler.allows_explicit_credentials());
                let action = if !allows_explicit {
                    InvalidateHandlerAction::AndDisableScheme
                } else {
                    InvalidateHandlerAction::AndCachedCredentials
                };
                self.invalidate_current_handler(cache, action);
                self.auth_token.clear();
                OK
            }

            // The scheme cannot succeed, so it is disabled.
            ERR_UNSUPPORTED_AUTH_SCHEME
            | ERR_UNEXPECTED_SECURITY_LIBRARY_STATUS
            | ERR_UNDOCUMENTED_SECURITY_LIBRARY_STATUS
            | ERR_MISCONFIGURED_AUTH_ENVIRONMENT => {
                self.invalidate_current_handler(cache, InvalidateHandlerAction::AndDisableScheme);
                self.auth_token.clear();
                OK
            }

            _ => result,
        }
    }

    /// `HistogramAuthEvent`: counts an event of the scheme of the handler.
    fn histogram_auth_event(&self, auth_event: AuthEvent) {
        let Some(handler) = self.handler.as_deref() else {
            return;
        };
        let Some(scheme) = handler.auth_scheme() else {
            return;
        };
        let event_bucket = scheme as i64 * AUTH_EVENT_MAX + auth_event as i64;
        self.histograms.record(HTTP_AUTH_COUNT, event_bucket);

        // The target is recorded only for a start, which is the first event of
        // an authentication.
        if auth_event != AuthEvent::Start {
            return;
        }
        let Some(auth_target) = determine_auth_target(handler) else {
            return;
        };
        let target_bucket = scheme as i64 * AUTH_TARGET_MAX + auth_target as i64;
        self.histograms.record(HTTP_AUTH_TARGET, target_bucket);
    }

    /// `InvalidateIfServerCertChanged`: a connection-based handler is dropped if
    /// the server certificate changed.
    fn invalidate_if_server_cert_changed(&mut self, cert: Option<&Arc<dyn X509Certificate>>) {
        let connection_based = self
            .handler
            .as_ref()
            .is_some_and(|handler| handler.is_connection_based());
        if connection_based && !server_cert_matches(self.handler_server_cert.as_ref(), cert) {
            self.prepare_identity_for_reuse();
            self.drop_handler();
        }
    }
}

impl<D: UrlFunctions> Drop for HttpAuthController<'_, D> {
    /// The C++ destructor ends the controller's NetLog event.
    fn drop(&mut self) {
        if self.net_log.source().is_valid() {
            self.net_log.end_event(NetLogEventType::AuthController);
        }
    }
}

#[cfg(test)]
mod tests;
