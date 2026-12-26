// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/password_manager/core/browser/remote_actor/remote_actor_request_helper.{h,cc}`:
//! `password_manager::RemoteActorRequest`.
//!
//! The C++ class starts an access token fetch, then a `SimpleURLLoader`, and it
//! calls its completion callback when the loader finishes. Those two services
//! are not in one crate that this slice can use, so they are the trait
//! [`RemoteActorTransport`]. The embedder implements it. The request logic
//! around it is ported as is.
//!
//! Differences from the C++:
//! - `start()` takes the transport. A null identity manager in C++ becomes
//!   `None`.
//! - The completion callback runs inside `start()`, when the transport answers.
//!   The C++ posts a task for the null identity case, and the transport is
//!   synchronous here. The callback gets `&RemoteActorRequest`, so it cannot
//!   delete the request, which the C++ allows.
//! - The retry of the `SimpleURLLoader` on 5xx responses (`kMaxRetries` = 1) is
//!   the transport's job. The request asks for it, through `send`'s arguments.
//! - The traffic annotation and the URL loader factory are owned by the
//!   transport, so they are not arguments of the request.
//! - The size limit of the body download (`kMaxBoundedStringDownloadSize`) is
//!   the transport's job, and the response body is not passed to the callback,
//!   as in the C++.

use components_signin_s1::oauth_consumer_id::OAuthConsumerId;
use google_apis_gaia_s1::google_service_auth_error::{GoogleServiceAuthError, State};
use url_s2::gurl::GURL;

/// `net::OK` (net/base/net_error_list.h).
pub const NET_OK: i32 = 0;
/// `net::HTTP_OK` (net/http/http_status_code_list.h).
pub const HTTP_OK: i32 = 200;
/// `net::HTTP_NO_CONTENT` (net/http/http_status_code_list.h).
pub const HTTP_NO_CONTENT: i32 = 204;
/// `kMaxRetries`: how often the loader retries a 5xx response.
pub const MAX_RETRIES: u32 = 1;

/// `RemoteActorRequest::CompletionCallback`. It gets the request and whether it
/// succeeded.
pub type CompletionCallback = Box<dyn FnOnce(&RemoteActorRequest, bool)>;

/// The body of a request, with its content type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UploadBody {
    /// The data to upload.
    pub data: String,
    /// The content type of the data.
    pub content_type: String,
}

/// The `ResourceRequest` that the request sends.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HttpRequest {
    /// The URL.
    pub url: GURL,
    /// The method.
    pub method: String,
    /// The headers, in the order they are set.
    pub headers: Vec<(String, String)>,
    /// The body, if there is one.
    pub upload: Option<UploadBody>,
    /// `credentials_mode = kOmit`: the transport must not send cookies or
    /// other credentials with this request. Always true for a request made by
    /// `RemoteActorRequest::start`.
    pub omit_credentials: bool,
}

/// The result of a `SimpleURLLoader` that finished.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoaderResponse {
    /// The network error, `NET_OK` on success.
    pub net_error: i32,
    /// The HTTP response code, or `None` when there are no response headers.
    pub response_code: Option<i32>,
}

/// The calls that the request makes to the identity and the network layers.
pub trait RemoteActorTransport {
    /// Fetches the access token for `consumer_id`, in immediate mode, at the sign
    /// in consent level. Returns the error, and the token.
    fn fetch_access_token(
        &mut self,
        consumer_id: OAuthConsumerId,
    ) -> (GoogleServiceAuthError, String);

    /// The `X-Developer-Key` header value: the OAuth2 client ID of Chrome.
    fn oauth2_chrome_client_id(&self) -> String;

    /// Sends the request, and returns the result of the loader. The loader
    /// retries a 5xx response `max_retries` times when `retry_on_5xx` is set.
    fn send(
        &mut self,
        request: &HttpRequest,
        max_retries: u32,
        retry_on_5xx: bool,
    ) -> LoaderResponse;
}

/// `password_manager::RemoteActorRequest`.
pub struct RemoteActorRequest {
    url: GURL,
    method: String,
    post_data: String,
    consumer_id: OAuthConsumerId,
    completion_callback: Option<CompletionCallback>,
    loader_response: Option<LoaderResponse>,
}

impl RemoteActorRequest {
    /// `RemoteActorRequest(...)`.
    pub fn new(
        url: GURL,
        method: &str,
        post_data: &str,
        consumer_id: OAuthConsumerId,
        completion_callback: CompletionCallback,
    ) -> Self {
        Self {
            url,
            method: method.to_owned(),
            post_data: post_data.to_owned(),
            consumer_id,
            completion_callback: Some(completion_callback),
            loader_response: None,
        }
    }

    /// `Start()`: fetches the access token, then sends the request. The callback
    /// runs before this returns. A `None` transport is the null identity manager of
    /// the C++: the request fails.
    pub fn start(&mut self, transport: Option<&mut dyn RemoteActorTransport>) {
        let Some(transport) = transport else {
            self.complete(false);
            return;
        };
        // OnAccessTokenFetchComplete.
        let (error, token) = transport.fetch_access_token(self.consumer_id);
        if error.state() != State::None {
            self.complete(false);
            return;
        }
        let mut headers = vec![
            ("Authorization".to_owned(), format!("Bearer {token}")),
            (
                "X-Developer-Key".to_owned(),
                transport.oauth2_chrome_client_id(),
            ),
            ("Accept".to_owned(), "application/json".to_owned()),
        ];
        let upload = if self.post_data.is_empty() {
            None
        } else {
            Some(UploadBody {
                data: self.post_data.clone(),
                content_type: "application/json".to_owned(),
            })
        };
        let request = HttpRequest {
            url: self.url.clone(),
            method: self.method.clone(),
            headers: std::mem::take(&mut headers),
            upload,
            omit_credentials: true,
        };
        // OnSimpleLoaderComplete.
        self.loader_response = Some(transport.send(&request, MAX_RETRIES, true));
        let success = self.get_success();
        self.complete(success);
    }

    /// `GetSuccess()`: true when the request finished with `NET_OK`, and the
    /// response is HTTP 200 or 204.
    pub fn get_success(&self) -> bool {
        match self.loader_response {
            Some(response) if response.net_error == NET_OK => {
                matches!(
                    response.response_code,
                    Some(HTTP_OK) | Some(HTTP_NO_CONTENT)
                )
            }
            _ => false,
        }
    }

    /// The URL of the request.
    pub fn url(&self) -> &GURL {
        &self.url
    }

    /// The method of the request.
    pub fn method(&self) -> &str {
        &self.method
    }

    /// Runs the completion callback, once.
    fn complete(&mut self, success: bool) {
        if let Some(callback) = self.completion_callback.take() {
            callback(self, success);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use url_parse_s1::gurl;

    use super::*;

    const TEST_CLIENT_ID: &str = "test_client_id";

    /// A transport that answers with a fixed token and a fixed loader response,
    /// and records what it was asked.
    struct FakeTransport {
        token_error: Option<GoogleServiceAuthError>,
        response: LoaderResponse,
        sent: RefCell<Vec<HttpRequest>>,
        sent_count: Cell<u32>,
        retry_args: Cell<(u32, bool)>,
    }

    impl FakeTransport {
        fn answering(response: LoaderResponse) -> Self {
            Self {
                token_error: None,
                response,
                sent: RefCell::new(Vec::new()),
                sent_count: Cell::new(0),
                retry_args: Cell::new((0, false)),
            }
        }
    }

    impl RemoteActorTransport for FakeTransport {
        fn fetch_access_token(
            &mut self,
            _consumer_id: OAuthConsumerId,
        ) -> (GoogleServiceAuthError, String) {
            match self.token_error.take() {
                Some(error) => (error, String::new()),
                None => (GoogleServiceAuthError::default(), "test_token".to_owned()),
            }
        }

        fn oauth2_chrome_client_id(&self) -> String {
            TEST_CLIENT_ID.to_owned()
        }

        fn send(
            &mut self,
            request: &HttpRequest,
            max_retries: u32,
            retry_on_5xx: bool,
        ) -> LoaderResponse {
            self.sent_count.set(self.sent_count.get() + 1);
            self.retry_args.set((max_retries, retry_on_5xx));
            self.sent.borrow_mut().push(request.clone());
            self.response
        }
    }

    fn header<'a>(request: &'a HttpRequest, name: &str) -> Option<&'a str> {
        request
            .headers
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    /// Runs a request with `transport`, and returns whether the callback reported
    /// success and was called once.
    fn run(transport: &mut FakeTransport, method: &str, post_data: &str) -> (bool, u32) {
        let calls = Rc::new(Cell::new(0_u32));
        let success = Rc::new(Cell::new(false));
        let calls_in_callback = Rc::clone(&calls);
        let success_in_callback = Rc::clone(&success);
        let mut request = RemoteActorRequest::new(
            gurl("https://example.com/api"),
            method,
            post_data,
            OAuthConsumerId::RemoteActorLoginCredentialsService,
            Box::new(move |_request: &RemoteActorRequest, ok: bool| {
                calls_in_callback.set(calls_in_callback.get() + 1);
                success_in_callback.set(ok);
            }),
        );
        request.start(Some(transport));
        (success.get(), calls.get())
    }

    #[test]
    fn request_success_sends_the_expected_request() {
        let mut transport = FakeTransport::answering(LoaderResponse {
            net_error: NET_OK,
            response_code: Some(HTTP_OK),
        });
        let (success, calls) = run(&mut transport, "POST", "post_data");
        assert_eq!(calls, 1);
        assert!(success);

        assert_eq!(transport.sent_count.get(), 1);
        let sent = transport.sent.borrow();
        let request = &sent[0];
        assert_eq!(request.url, gurl("https://example.com/api"));
        assert_eq!(request.method, "POST");
        assert_eq!(header(request, "Authorization"), Some("Bearer test_token"));
        assert_eq!(header(request, "X-Developer-Key"), Some(TEST_CLIENT_ID));
        assert_eq!(header(request, "Accept"), Some("application/json"));
        assert_eq!(
            request.upload,
            Some(UploadBody {
                data: "post_data".to_owned(),
                content_type: "application/json".to_owned(),
            })
        );
        assert!(request.omit_credentials);
        assert_eq!(transport.retry_args.get(), (MAX_RETRIES, true));
    }

    #[test]
    fn access_token_fetch_failure_fails_without_sending() {
        let mut transport = FakeTransport::answering(LoaderResponse {
            net_error: NET_OK,
            response_code: Some(HTTP_OK),
        });
        transport.token_error = Some(GoogleServiceAuthError::from_connection_error(-2));
        let (success, calls) = run(&mut transport, "GET", "");
        assert_eq!(calls, 1);
        assert!(!success);
        assert_eq!(transport.sent_count.get(), 0);
    }

    #[test]
    fn http_error_reports_failure() {
        // The 5xx retry happens inside the transport; the request asks for it.
        let mut transport = FakeTransport::answering(LoaderResponse {
            net_error: NET_OK,
            response_code: Some(500),
        });
        let (success, calls) = run(&mut transport, "GET", "");
        assert_eq!(calls, 1);
        assert!(!success);
        assert_eq!(transport.retry_args.get(), (MAX_RETRIES, true));
    }

    #[test]
    fn missing_transport_fails() {
        let calls = Rc::new(Cell::new(0_u32));
        let calls_in_callback = Rc::clone(&calls);
        let mut request = RemoteActorRequest::new(
            gurl("https://example.com/api"),
            "GET",
            "",
            OAuthConsumerId::RemoteActorLoginCredentialsService,
            Box::new(move |_request: &RemoteActorRequest, ok: bool| {
                assert!(!ok);
                calls_in_callback.set(calls_in_callback.get() + 1);
            }),
        );
        request.start(None);
        assert_eq!(calls.get(), 1);
    }
}
