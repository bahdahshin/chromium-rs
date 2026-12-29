// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `net::URLRequestJobFactory` from `net/url_request/url_request_job_factory.h`
//! and `.cc`.
//!
//! `URLRequest`, `URLRequestJob`, `URLRequestErrorJob`, `URLRequestHttpJob` and
//! `URLRequestInterceptor` are in files that are not ported yet. The factory is
//! generic over the request type `R` and the job type `J`. The caller
//! implements [`UrlRequestView`] for the request, and [`RequestJobMaker`] for
//! the constructors of the error and HTTP jobs.

use std::collections::BTreeMap;
use std::sync::Arc;

use net_base_s2::net_error_list::{Error, ERR_INVALID_URL, ERR_UNKNOWN_URL_SCHEME};
use url_s2::gurl::GURL;

/// The parts of a `URLRequest` that the factory reads.
pub trait UrlRequestView {
    /// `URLRequest::url()`.
    fn url(&self) -> &GURL;

    /// `URLRequest::is_for_websockets()`.
    fn is_for_websockets(&self) -> bool;
}

/// The constructors of the jobs that the factory makes itself.
pub trait RequestJobMaker<R, J> {
    /// `std::make_unique<URLRequestErrorJob>(request, net_error)`: a job that
    /// fails the request with `net_error`.
    fn error_job(&self, request: &R, net_error: Error) -> J;

    /// `URLRequestHttpJob::Create(request)`.
    fn http_job(&self, request: &R) -> J;
}

/// `URLRequestJobFactory::ProtocolHandler`: makes the job for one scheme.
pub trait ProtocolHandler<R, J> {
    /// `CreateJob`. It never gives no job.
    fn create_job(&self, request: &R) -> J;

    /// `IsSafeRedirectTarget`. A redirect to `location` is safe unless the
    /// handler says otherwise.
    fn is_safe_redirect_target(&self, _location: &GURL) -> bool {
        true
    }
}

/// `URLRequestInterceptor`: may take a request before its scheme's handler.
pub trait URLRequestInterceptor<R, J> {
    /// `MaybeInterceptRequest`. Returns the job, or `None` to let the request
    /// go on to its protocol handler.
    fn maybe_intercept_request(&self, request: &R) -> Option<J>;
}

/// The protocol handler of `http`, `https`, and `ws` and `wss` when WebSockets
/// are enabled. A request must match the handler on whether it is for
/// WebSockets. A mismatch fails the request with `ERR_UNKNOWN_URL_SCHEME`.
struct HttpProtocolHandler<R, J> {
    jobs: Arc<dyn RequestJobMaker<R, J>>,
    is_for_websockets: bool,
}

impl<R: UrlRequestView, J> HttpProtocolHandler<R, J> {
    /// `HttpProtocolHandler(is_for_websockets)`.
    fn new(jobs: Arc<dyn RequestJobMaker<R, J>>, is_for_websockets: bool) -> Self {
        Self {
            jobs,
            is_for_websockets,
        }
    }
}

impl<R: UrlRequestView, J> ProtocolHandler<R, J> for HttpProtocolHandler<R, J> {
    fn create_job(&self, request: &R) -> J {
        if request.is_for_websockets() != self.is_for_websockets {
            return self.jobs.error_job(request, ERR_UNKNOWN_URL_SCHEME);
        }
        self.jobs.http_job(request)
    }
}

/// `net::URLRequestJobFactory`: the protocol handlers by scheme, and the
/// interceptor.
pub struct URLRequestJobFactory<R, J> {
    /// The handlers, keyed by the scheme bytes. C++ uses `std::map` with the
    /// scheme as it is, so the key is not lower-cased here either.
    protocol_handler_map: BTreeMap<Vec<u8>, Box<dyn ProtocolHandler<R, J>>>,
    /// C++ keeps this in a static. Here it belongs to the factory.
    interceptor: Option<Box<dyn URLRequestInterceptor<R, J>>>,
    /// The jobs for the factory's own handlers.
    jobs: Arc<dyn RequestJobMaker<R, J>>,
}

impl<R: UrlRequestView + 'static, J: 'static> URLRequestJobFactory<R, J> {
    /// `URLRequestJobFactory()`. It sets the handlers of `http` and `https`.
    /// With `enable_websockets` it also sets `ws` and `wss`. C++ does that
    /// when `ENABLE_WEBSOCKETS` is set.
    pub fn new(jobs: Arc<dyn RequestJobMaker<R, J>>, enable_websockets: bool) -> Self {
        let mut factory = Self {
            protocol_handler_map: BTreeMap::new(),
            interceptor: None,
            jobs: Arc::clone(&jobs),
        };
        factory.set_protocol_handler(
            "http",
            Some(Box::new(HttpProtocolHandler::new(Arc::clone(&jobs), false))),
        );
        factory.set_protocol_handler(
            "https",
            Some(Box::new(HttpProtocolHandler::new(Arc::clone(&jobs), false))),
        );
        if enable_websockets {
            factory.set_protocol_handler(
                "ws",
                Some(Box::new(HttpProtocolHandler::new(Arc::clone(&jobs), true))),
            );
            factory.set_protocol_handler(
                "wss",
                Some(Box::new(HttpProtocolHandler::new(Arc::clone(&jobs), true))),
            );
        }
        factory
    }

    /// `SetProtocolHandler`. With a handler, the scheme gets it, unless the
    /// scheme already has one, and the result is `false`. With no handler, the
    /// scheme's handler is removed, and the result is `false` if there was
    /// none.
    pub fn set_protocol_handler(
        &mut self,
        scheme: &str,
        protocol_handler: Option<Box<dyn ProtocolHandler<R, J>>>,
    ) -> bool {
        let key = scheme.as_bytes();
        match protocol_handler {
            None => self.protocol_handler_map.remove(key).is_some(),
            Some(handler) => {
                if self.protocol_handler_map.contains_key(key) {
                    return false;
                }
                self.protocol_handler_map.insert(key.to_vec(), handler);
                true
            }
        }
    }

    /// `CreateJob`. It returns a job that fails with a net error when the
    /// request cannot be handled.
    pub fn create_job(&self, request: &R) -> J {
        // An invalid URL is failed without looking at its scheme.
        if !request.url().is_valid() {
            return self.jobs.error_job(request, ERR_INVALID_URL);
        }
        if let Some(interceptor) = &self.interceptor {
            if let Some(job) = interceptor.maybe_intercept_request(request) {
                return job;
            }
        }
        match self.protocol_handler_map.get(request.url().scheme()) {
            None => self.jobs.error_job(request, ERR_UNKNOWN_URL_SCHEME),
            Some(handler) => handler.create_job(request),
        }
    }

    /// `IsSafeRedirectTarget`. An invalid location and a scheme with no handler
    /// are safe. Otherwise the handler decides.
    pub fn is_safe_redirect_target(&self, location: &GURL) -> bool {
        if !location.is_valid() {
            // Error cases are safely handled.
            return true;
        }
        match self.protocol_handler_map.get(location.scheme()) {
            // Unhandled cases are safely handled.
            None => true,
            Some(handler) => handler.is_safe_redirect_target(location),
        }
    }

    /// `SetInterceptorForTesting`. C++ sets a static that is shared by all
    /// factories. Here the interceptor belongs to this factory. C++ requires
    /// that an interceptor is cleared before another is set. Here a new one
    /// replaces the old one.
    pub fn set_interceptor_for_testing(
        &mut self,
        interceptor: Option<Box<dyn URLRequestInterceptor<R, J>>>,
    ) {
        self.interceptor = interceptor;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A request with a URL and a WebSocket flag.
    struct FakeRequest {
        url: GURL,
        is_for_websockets: bool,
    }

    impl UrlRequestView for FakeRequest {
        fn url(&self) -> &GURL {
            &self.url
        }

        fn is_for_websockets(&self) -> bool {
            self.is_for_websockets
        }
    }

    /// The kind of job that the fake jobs make.
    #[derive(Clone, Debug, PartialEq)]
    enum FakeJob {
        Error(Error),
        Http,
        Dummy,
    }

    struct FakeJobs;

    impl RequestJobMaker<FakeRequest, FakeJob> for FakeJobs {
        fn error_job(&self, _request: &FakeRequest, net_error: Error) -> FakeJob {
            FakeJob::Error(net_error)
        }

        fn http_job(&self, _request: &FakeRequest) -> FakeJob {
            FakeJob::Http
        }
    }

    /// The `DummyProtocolHandler` of the unit test.
    struct DummyProtocolHandler;

    impl ProtocolHandler<FakeRequest, FakeJob> for DummyProtocolHandler {
        fn create_job(&self, _request: &FakeRequest) -> FakeJob {
            FakeJob::Dummy
        }
    }

    fn jobs() -> Arc<dyn RequestJobMaker<FakeRequest, FakeJob>> {
        Arc::new(FakeJobs)
    }

    fn invalid_request() -> FakeRequest {
        FakeRequest {
            url: GURL::default(),
            is_for_websockets: false,
        }
    }

    // The tests of the C++ file send `foo://bar` and `http://` URLs through
    // the factory. Those URLs need the URL parser, which is not ported, so
    // those cases are not here. See the crate documentation.

    #[test]
    fn set_protocol_handler_rejects_a_second_handler() {
        let mut factory = URLRequestJobFactory::new(jobs(), false);
        assert!(factory.set_protocol_handler("foo", Some(Box::new(DummyProtocolHandler))));
        assert!(!factory.set_protocol_handler("foo", Some(Box::new(DummyProtocolHandler))));
        // Removing a handler that does not exist fails. Removing one that
        // exists succeeds once.
        assert!(!factory.set_protocol_handler("bar", None));
        assert!(factory.set_protocol_handler("foo", None));
        assert!(!factory.set_protocol_handler("foo", None));
    }

    #[test]
    fn invalid_url_fails_with_invalid_url() {
        let factory = URLRequestJobFactory::new(jobs(), true);
        assert_eq!(
            factory.create_job(&invalid_request()),
            FakeJob::Error(ERR_INVALID_URL)
        );
    }

    #[test]
    fn invalid_redirect_location_is_safe() {
        let factory = URLRequestJobFactory::new(jobs(), true);
        assert!(factory.is_safe_redirect_target(&GURL::default()));
    }

    #[test]
    fn handler_default_is_safe_redirect() {
        let handler = DummyProtocolHandler;
        assert!(
            ProtocolHandler::<FakeRequest, FakeJob>::is_safe_redirect_target(
                &handler,
                &GURL::default()
            )
        );
    }
}
