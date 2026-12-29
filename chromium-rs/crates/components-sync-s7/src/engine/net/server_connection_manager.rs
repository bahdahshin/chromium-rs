// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/net/server_connection_manager.h` and `.cc`.

use std::fmt;
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::observers::ObserverList;
use chromium_base::time::{Clock, Time};
use components_signin_s1::access_token_info::AccessTokenInfo;
use components_sync_s1::base::features::SYNC_USE_PROPAGATED_ACCESS_TOKEN;

/// `net::HTTP_OK`.
const HTTP_OK: i32 = 200;
/// `net::HTTP_UNAUTHORIZED`.
const HTTP_UNAUTHORIZED: i32 = 401;

/// `HttpResponse::ServerConnectionCode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ServerConnectionCode {
    /// For the uninitialized state. The C++ name is `NONE`.
    #[default]
    Uninitialized,
    /// Either the request was canceled, or it had a network error.
    ConnectionUnavailable,
    /// The HTTP status code shows a non-auth error.
    SyncServerError,
    /// The HTTP status code shows an auth error, such as a 401.
    SyncAuthError,
    /// The request was handled correctly.
    ServerConnectionOk,
}

impl ServerConnectionCode {
    /// `GetServerConnectionCodeString`: the C++ name of the code.
    pub fn as_str(self) -> &'static str {
        match self {
            ServerConnectionCode::Uninitialized => "NONE",
            ServerConnectionCode::ConnectionUnavailable => "CONNECTION_UNAVAILABLE",
            ServerConnectionCode::SyncServerError => "SYNC_SERVER_ERROR",
            ServerConnectionCode::SyncAuthError => "SYNC_AUTH_ERROR",
            ServerConnectionCode::ServerConnectionOk => "SERVER_CONNECTION_OK",
        }
    }
}

/// `HttpResponse`: the result of one request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HttpResponse {
    /// Identifies the type of failure, if any.
    pub server_status: ServerConnectionCode,
    /// The network error code.
    pub net_error_code: i32,
    /// The HTTP status code.
    pub http_status_code: i32,
    /// The value of the Content-Length header.
    pub content_length: i64,
}

impl HttpResponse {
    /// `HttpResponse::Uninitialized()`. It is the only way to get the default
    /// response, as in C++.
    pub fn uninitialized() -> Self {
        HttpResponse {
            server_status: ServerConnectionCode::Uninitialized,
            net_error_code: -1,
            http_status_code: -1,
            content_length: -1,
        }
    }

    /// `HttpResponse::ForNetError`.
    pub fn for_net_error(net_error_code: i32) -> Self {
        HttpResponse {
            net_error_code,
            ..Self::for_unspecified_error()
        }
    }

    /// `HttpResponse::ForUnspecifiedError`.
    pub fn for_unspecified_error() -> Self {
        HttpResponse {
            server_status: ServerConnectionCode::ConnectionUnavailable,
            ..Self::uninitialized()
        }
    }

    /// `HttpResponse::ForHttpStatusCode`.
    pub fn for_http_status_code(http_status_code: i32) -> Self {
        let server_status = if http_status_code == HTTP_OK {
            ServerConnectionCode::ServerConnectionOk
        } else if http_status_code == HTTP_UNAUTHORIZED {
            ServerConnectionCode::SyncAuthError
        } else {
            ServerConnectionCode::SyncServerError
        };
        HttpResponse {
            server_status,
            http_status_code,
            ..Self::uninitialized()
        }
    }

    /// `HttpResponse::ForSuccessForTest`. The C++ CHECKs that it is only used in
    /// tests, which this port does not check.
    pub fn for_success_for_test() -> Self {
        HttpResponse {
            server_status: ServerConnectionCode::ServerConnectionOk,
            http_status_code: HTTP_OK,
            ..Self::uninitialized()
        }
    }
}

/// `operator<<(std::ostream&, const HttpResponse&)`.
impl fmt::Display for HttpResponse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            " Response Code (bogus on error): {} Content-Length (bogus on error): {} Server Status: {}",
            self.http_status_code,
            self.content_length,
            self.server_status.as_str()
        )
    }
}

/// `ServerConnectionEvent`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ServerConnectionEvent {
    pub connection_code: ServerConnectionCode,
}

/// `ServerConnectionEventListener`. The C++ observer is called with a mutable
/// receiver, so the Rust method takes `&self`, and a listener that changes state
/// uses interior mutability.
pub trait ServerConnectionEventListener {
    fn on_server_connection_event(&self, event: &ServerConnectionEvent);
}

/// The part of `ServerConnectionManager` that the C++ subclasses implement: the
/// virtual `PostBuffer`.
pub trait PostBufferTransport {
    /// Posts `buffer_in`, and writes the body of the response into
    /// `buffer_out`. Uses `access_token_info` for the request.
    fn post_buffer(
        &mut self,
        buffer_in: &[u8],
        buffer_out: &mut Vec<u8>,
        access_token_info: &AccessTokenInfo,
    ) -> HttpResponse;
}

/// `ServerConnectionManager`: posts requests through a transport, and keeps the
/// status of the last response.
///
/// The C++ class is sequence-bound and has no check for that here: the methods
/// take `&mut self`, so one owner uses it at a time.
pub struct ServerConnectionManager<T: PostBufferTransport> {
    transport: T,
    features: FeatureList,
    clock: Rc<dyn Clock>,
    /// The access token to use in authenticated requests.
    cached_access_token_info: AccessTokenInfo,
    listeners: ObserverList<dyn ServerConnectionEventListener>,
    server_response: HttpResponse,
}

impl<T: PostBufferTransport> ServerConnectionManager<T> {
    /// `ServerConnectionManager::ServerConnectionManager()`. The feature flags
    /// and the clock are passed in, since the C++ reads them from the process.
    pub fn new(transport: T, features: FeatureList, clock: Rc<dyn Clock>) -> Self {
        ServerConnectionManager {
            transport,
            features,
            clock,
            cached_access_token_info: AccessTokenInfo::default(),
            listeners: ObserverList::default(),
            server_response: HttpResponse::uninitialized(),
        }
    }

    /// `ServerConnectionManager::PostBufferWithAccessToken`.
    pub fn post_buffer_with_access_token(
        &mut self,
        buffer_in: &[u8],
        buffer_out: &mut Vec<u8>,
        access_token_info: &AccessTokenInfo,
    ) -> HttpResponse {
        let http_response = self
            .transport
            .post_buffer(buffer_in, buffer_out, access_token_info);
        self.set_server_response(http_response);
        self.server_response.clone()
    }

    /// `ServerConnectionManager::PostBufferWithCachedAuth`.
    ///
    /// # Panics
    ///
    /// The C++ CHECKs that the propagated access token feature is off.
    pub fn post_buffer_with_cached_auth(
        &mut self,
        buffer_in: &[u8],
        buffer_out: &mut Vec<u8>,
    ) -> HttpResponse {
        assert!(!self.features.is_enabled(&SYNC_USE_PROPAGATED_ACCESS_TOKEN));
        let token = self.cached_access_token_info.clone();
        self.post_buffer_with_access_token(buffer_in, buffer_out, &token)
    }

    /// `ServerConnectionManager::AddListener`. Adding a listener again has no
    /// effect.
    pub fn add_listener(&self, listener: &Rc<dyn ServerConnectionEventListener>) {
        self.listeners.add(listener);
    }

    /// `ServerConnectionManager::RemoveListener`.
    pub fn remove_listener(&self, listener: &Rc<dyn ServerConnectionEventListener>) {
        self.listeners.remove(listener);
    }

    /// `ServerConnectionManager::server_status`.
    pub fn server_status(&self) -> ServerConnectionCode {
        self.server_response.server_status
    }

    /// `ServerConnectionManager::net_error_code`.
    pub fn net_error_code(&self) -> i32 {
        self.server_response.net_error_code
    }

    /// `ServerConnectionManager::http_status_code`.
    pub fn http_status_code(&self) -> i32 {
        self.server_response.http_status_code
    }

    /// `ServerConnectionManager::SetAccessTokenInfo`. Returns false if the
    /// token is empty or expired, and the server is then in the auth error
    /// state.
    ///
    /// # Panics
    ///
    /// The C++ CHECKs that the propagated access token feature is off.
    pub fn set_access_token_info(&mut self, access_token_info: AccessTokenInfo) -> bool {
        assert!(!self.features.is_enabled(&SYNC_USE_PROPAGATED_ACCESS_TOKEN));
        self.cached_access_token_info = access_token_info;
        if self.is_cached_access_token_valid() {
            return true;
        }
        self.clear_cached_access_token();
        // The token was probably expired. Notify the frontend again, to request
        // a new token. Otherwise the backend stays in the auth error state.
        self.set_server_response(HttpResponse::for_http_status_code(HTTP_UNAUTHORIZED));
        false
    }

    /// `ServerConnectionManager::HasCachedAccessToken`: whether the cached token
    /// is not empty.
    ///
    /// # Panics
    ///
    /// The C++ CHECKs that the propagated access token feature is off.
    pub fn has_cached_access_token(&self) -> bool {
        assert!(!self.features.is_enabled(&SYNC_USE_PROPAGATED_ACCESS_TOKEN));
        !self.cached_access_token_info.token.is_empty()
    }

    /// `ServerConnectionManager::IsAccessTokenInfoValid`: the token is not
    /// empty, and it has not expired at `now`. A token without an expiration
    /// time is valid.
    pub fn is_access_token_info_valid(access_token_info: &AccessTokenInfo, now: Time) -> bool {
        if access_token_info.token.is_empty() {
            return false;
        }
        // Assume the token is valid if the expiration time is not set.
        if access_token_info.expiration_time.is_null() {
            return true;
        }
        access_token_info.expiration_time > now
    }

    /// `ServerConnectionManager::ClearCachedAccessToken`.
    fn clear_cached_access_token(&mut self) {
        self.cached_access_token_info = AccessTokenInfo::default();
    }

    /// Whether the cached token is valid now, by the clock of this manager.
    fn is_cached_access_token_valid(&self) -> bool {
        Self::is_access_token_info_valid(&self.cached_access_token_info, self.clock.now())
    }

    /// `ServerConnectionManager::SetServerResponse`. Listeners are notified if
    /// the status changed. An auth error always notifies, so that observers act
    /// on it.
    fn set_server_response(&mut self, server_response: HttpResponse) {
        let notify = server_response.server_status == ServerConnectionCode::SyncAuthError
            || self.server_response.server_status != server_response.server_status;
        self.server_response = server_response;
        if notify {
            self.notify_status_changed();
        }
    }

    /// `ServerConnectionManager::NotifyStatusChanged`.
    fn notify_status_changed(&self) {
        let event = ServerConnectionEvent {
            connection_code: self.server_response.server_status,
        };
        self.listeners
            .notify(|listener| listener.on_server_connection_event(&event));
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use chromium_base::time::TestClock;
    use chromium_base::time::TimeDelta;

    use super::*;

    /// A transport that returns the response it was given, and records the
    /// token of each request.
    struct FakeTransport {
        response: HttpResponse,
        body: Vec<u8>,
        tokens: Vec<String>,
    }

    impl PostBufferTransport for FakeTransport {
        fn post_buffer(
            &mut self,
            _buffer_in: &[u8],
            buffer_out: &mut Vec<u8>,
            access_token_info: &AccessTokenInfo,
        ) -> HttpResponse {
            self.tokens.push(access_token_info.token.clone());
            buffer_out.clear();
            buffer_out.extend_from_slice(&self.body);
            self.response.clone()
        }
    }

    /// Records the codes of the events it receives.
    #[derive(Default)]
    struct RecordingListener {
        codes: RefCell<Vec<ServerConnectionCode>>,
    }

    impl ServerConnectionEventListener for RecordingListener {
        fn on_server_connection_event(&self, event: &ServerConnectionEvent) {
            self.codes.borrow_mut().push(event.connection_code);
        }
    }

    fn manager(response: HttpResponse) -> ServerConnectionManager<FakeTransport> {
        let clock = Rc::new(TestClock::default());
        clock.set_now(Time::from_origin(TimeDelta::from_secs(1000)));
        ServerConnectionManager::new(
            FakeTransport {
                response,
                body: b"body".to_vec(),
                tokens: Vec::new(),
            },
            FeatureList::default(),
            clock,
        )
    }

    #[test]
    fn http_status_code_maps_to_server_status() {
        assert_eq!(
            HttpResponse::for_http_status_code(200).server_status,
            ServerConnectionCode::ServerConnectionOk
        );
        assert_eq!(
            HttpResponse::for_http_status_code(401).server_status,
            ServerConnectionCode::SyncAuthError
        );
        assert_eq!(
            HttpResponse::for_http_status_code(500).server_status,
            ServerConnectionCode::SyncServerError
        );
    }

    #[test]
    fn net_error_and_unspecified_errors_are_connection_unavailable() {
        let net = HttpResponse::for_net_error(-105);
        assert_eq!(
            net.server_status,
            ServerConnectionCode::ConnectionUnavailable
        );
        assert_eq!(net.net_error_code, -105);
        assert_eq!(net.http_status_code, -1);
        assert_eq!(
            HttpResponse::for_unspecified_error().server_status,
            ServerConnectionCode::ConnectionUnavailable
        );
        assert_eq!(
            HttpResponse::uninitialized().server_status,
            ServerConnectionCode::Uninitialized
        );
    }

    #[test]
    fn expired_token_is_not_valid() {
        let now = Time::from_origin(TimeDelta::from_secs(1000));
        let expired = AccessTokenInfo::new(
            String::from("token"),
            Time::from_origin(TimeDelta::from_secs(999)),
            String::new(),
        );
        assert!(
            !ServerConnectionManager::<FakeTransport>::is_access_token_info_valid(&expired, now)
        );
        let no_expiry = AccessTokenInfo::new(String::from("token"), Time::default(), String::new());
        assert!(
            ServerConnectionManager::<FakeTransport>::is_access_token_info_valid(&no_expiry, now)
        );
        assert!(
            !ServerConnectionManager::<FakeTransport>::is_access_token_info_valid(
                &AccessTokenInfo::default(),
                now
            )
        );
    }

    #[test]
    fn set_access_token_info_with_expired_token_reports_auth_error() {
        let mut manager = manager(HttpResponse::for_success_for_test());
        let listener = Rc::new(RecordingListener::default());
        let as_listener: Rc<dyn ServerConnectionEventListener> = listener.clone();
        manager.add_listener(&as_listener);

        let expired = AccessTokenInfo::new(
            String::from("token"),
            Time::from_origin(TimeDelta::from_secs(10)),
            String::new(),
        );
        assert!(!manager.set_access_token_info(expired));
        assert_eq!(manager.server_status(), ServerConnectionCode::SyncAuthError);
        assert!(!manager.has_cached_access_token());
        assert_eq!(
            listener.codes.borrow().as_slice(),
            &[ServerConnectionCode::SyncAuthError]
        );
    }

    #[test]
    fn post_notifies_only_on_status_change_except_auth_errors() {
        let mut manager = manager(HttpResponse::for_success_for_test());
        let listener = Rc::new(RecordingListener::default());
        let as_listener: Rc<dyn ServerConnectionEventListener> = listener.clone();
        manager.add_listener(&as_listener);

        let token = AccessTokenInfo::new(
            String::from("token"),
            Time::from_origin(TimeDelta::from_secs(5000)),
            String::new(),
        );
        let mut out = Vec::new();
        let first = manager.post_buffer_with_access_token(b"in", &mut out, &token);
        assert_eq!(
            first.server_status,
            ServerConnectionCode::ServerConnectionOk
        );
        let second = manager.post_buffer_with_access_token(b"in", &mut out, &token);
        assert_eq!(second, first);
        assert_eq!(out, b"body".to_vec());
        // The status did not change after the first request.
        assert_eq!(
            listener.codes.borrow().as_slice(),
            &[ServerConnectionCode::ServerConnectionOk]
        );

        manager.transport.response = HttpResponse::for_http_status_code(401);
        manager.post_buffer_with_access_token(b"in", &mut out, &token);
        manager.post_buffer_with_access_token(b"in", &mut out, &token);
        // Auth errors always notify.
        assert_eq!(listener.codes.borrow().len(), 3);
        assert_eq!(manager.http_status_code(), 401);
    }

    #[test]
    fn removed_listener_is_not_notified() {
        let mut manager = manager(HttpResponse::for_unspecified_error());
        let listener = Rc::new(RecordingListener::default());
        let as_listener: Rc<dyn ServerConnectionEventListener> = listener.clone();
        manager.add_listener(&as_listener);
        manager.remove_listener(&as_listener);
        let mut out = Vec::new();
        let token = AccessTokenInfo::default();
        manager.post_buffer_with_access_token(b"in", &mut out, &token);
        assert!(listener.codes.borrow().is_empty());
        assert_eq!(
            manager.server_status(),
            ServerConnectionCode::ConnectionUnavailable
        );
    }

    #[test]
    fn cached_auth_uses_the_cached_token() {
        let mut manager = manager(HttpResponse::for_success_for_test());
        let token = AccessTokenInfo::new(
            String::from("cached"),
            Time::from_origin(TimeDelta::from_secs(5000)),
            String::new(),
        );
        assert!(manager.set_access_token_info(token));
        assert!(manager.has_cached_access_token());
        let mut out = Vec::new();
        manager.post_buffer_with_cached_auth(b"in", &mut out);
        assert_eq!(manager.transport.tokens, vec![String::from("cached")]);
    }

    #[test]
    fn display_matches_the_cpp_stream() {
        let response = HttpResponse::for_http_status_code(200);
        assert_eq!(
            response.to_string(),
            " Response Code (bogus on error): 200 Content-Length (bogus on error): -1 Server Status: SERVER_CONNECTION_OK"
        );
    }
}
