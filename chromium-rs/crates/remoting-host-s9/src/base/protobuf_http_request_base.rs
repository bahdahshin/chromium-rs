// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/base/protobuf_http_request_base.h` and `.cc`.
//!
//! The C++ class has virtual methods that subclasses override, and its timers
//! and callbacks refer to the object by pointer. Here the subclass is held in
//! an `Rc<RefCell<_>>`, and the base logic is the free functions of this module
//! plus the default methods of [`ProtobufHttpRequestOps`]. The callbacks refer
//! to the subclass through a `Weak`.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::{Rc, Weak};

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use net_base_s2::net_error_list::{
    Error as NetError, ERR_HTTP_RESPONSE_CODE_FAILURE, OK as NET_OK,
};
use net_base_s3::backoff_entry::BackoffEntry;
use net_http_s1::http_status_code::HttpStatusCode;
use remoting_base_s1::http_status::{Code, HttpStatus};
use remoting_base_s1::protobuf_http_request_config::{ProtobufHttpRequestConfig, RetryPolicy};
use remoting_protocol_s3::scoped_protobuf_http_request::ScopedProtobufHttpRequest;

/// The calls that the base makes on the URL loader of the request, which is a
/// `network::SimpleURLLoader` in C++.
pub trait ProtobufUrlLoader {
    /// `NetError()`.
    fn net_error(&self) -> NetError;

    /// The status code of `ResponseInfo()->headers`, or `None` if there is no
    /// response info or no headers.
    fn response_code(&self) -> Option<i32>;

    /// `DownloadToString(loader_factory, callback, max_size)`. The callback
    /// receives the body, or `None` if there is none. The body is bytes, as in
    /// C++.
    fn download_to_string(
        &self,
        loader_factory: Option<Rc<dyn URLLoaderFactory>>,
        on_body: BodyCallback,
        max_body_size: usize,
    );
}

/// The body of a download. `None` when there is none.
pub type BodyCallback = Box<dyn FnOnce(Option<Vec<u8>>)>;

/// Creates the URL loader for a request. `CreateUrlLoader` in C++.
pub type CreateUrlLoader = Rc<dyn Fn(&ProtobufHttpRequestConfig) -> Rc<dyn ProtobufUrlLoader>>;

/// The retry state of a request. `ProtobufHttpRequestBase::RetryEntry` in C++.
struct RetryEntry {
    backoff_entry: BackoffEntry<'static>,
    retry_timer: Option<TaskId>,
    retry_deadline: chromium_base::time::TimeTicks,
    retriable_error_codes: BTreeSet<Code>,
    queue: TaskQueue,
}

impl RetryEntry {
    /// Creates the retry state. Returns `None` if the policy has no backoff
    /// policy, in which case the request is not retried.
    fn new(retry_policy: &RetryPolicy, queue: TaskQueue) -> Option<Self> {
        let policy = retry_policy.backoff_policy?;
        let backoff_entry = BackoffEntry::with_shared_clock(policy, Rc::new(queue.clone()));
        let retry_deadline = backoff_entry.get_time_ticks_now() + retry_policy.retry_timeout;
        Some(Self {
            backoff_entry,
            retry_timer: None,
            retry_deadline,
            retriable_error_codes: retry_policy.retriable_error_codes.clone(),
            queue,
        })
    }
}

impl Drop for RetryEntry {
    /// Stops the retry timer, as the destructor of the `OneShotTimer` does.
    fn drop(&mut self) {
        if let Some(timer) = self.retry_timer.take() {
            self.queue.cancel(timer);
        }
    }
}

/// The state that every unary and server streaming request has.
/// `ProtobufHttpRequestBase` in C++.
pub struct ProtobufHttpRequestBase {
    config: Box<ProtobufHttpRequestConfig>,
    // Set only after `start_request` is called.
    create_url_loader: Option<CreateUrlLoader>,
    loader_factory: Option<Rc<dyn URLLoaderFactory>>,
    /// The URL loader of the current attempt. Set by `do_request`.
    pub(crate) url_loader: Option<Rc<dyn ProtobufUrlLoader>>,
    /// Run by the subclass whenever its lifetime ends, for example when the
    /// response is received or the stream is closed. It removes the request from
    /// the client that owns it.
    pub(crate) invalidator: Option<Box<dyn FnOnce()>>,
    // Set iff `start_request` is called and the config has a retry policy.
    retry_entry: Option<RetryEntry>,
}

impl ProtobufHttpRequestBase {
    /// Creates the base. Validates the config, which panics if it is not valid
    /// (`CHECK` in C++).
    pub fn new(config: Box<ProtobufHttpRequestConfig>) -> Self {
        config.validate();
        Self {
            config,
            create_url_loader: None,
            loader_factory: None,
            url_loader: None,
            invalidator: None,
            retry_entry: None,
        }
    }

    /// Returns the config of the request.
    pub fn config(&self) -> &ProtobufHttpRequestConfig {
        &self.config
    }

    /// Returns the HTTP status of the URL loader. Only useful when the URL loader
    /// reports that the request has completed.
    ///
    /// If the URL loader is not set, the result is an internal error.
    pub(crate) fn get_url_loader_status(&self) -> HttpStatus {
        let Some(url_loader) = self.url_loader.as_ref() else {
            return HttpStatus::new(Code::INTERNAL, "The URL loader is not set.".to_string());
        };
        let net_error = url_loader.net_error();
        if net_error != NET_OK && net_error != ERR_HTTP_RESPONSE_CODE_FAILURE {
            return HttpStatus::from_net_error(net_error);
        }
        // Depending on the configuration, the net error can be OK even if the
        // HTTP status is 4xx or 5xx.
        match url_loader.response_code() {
            Some(response_code) if response_code > 0 => {
                HttpStatus::from_http_status_code(HttpStatusCode(response_code))
            }
            _ => HttpStatus::new(
                Code::INTERNAL,
                "Failed to get HTTP status from the response header.".to_string(),
            ),
        }
    }
}

/// The virtual methods of `ProtobufHttpRequestBase`, and the methods that
/// subclasses and clients call on it.
///
/// The subclass is always in an `Rc<RefCell<_>>`. Each method that needs the
/// subclass takes that `Rc`, and no `RefCell` borrow is held while a subclass
/// method runs.
pub trait ProtobufHttpRequestOps: Sized + 'static {
    /// The base of the request.
    fn base(&self) -> &ProtobufHttpRequestBase;

    /// The base of the request, for writing.
    fn base_mut(&mut self) -> &mut ProtobufHttpRequestBase;

    /// Called when the protobuf HTTP client failed to get the access token. The
    /// invalidator has not been set, since the request was never started, so the
    /// subclass does not run it.
    fn on_auth_failed(this: &Rc<RefCell<Self>>, status: &HttpStatus);

    /// Called to start a request, and again whenever the request is retried.
    fn start_request_internal(
        this: &Rc<RefCell<Self>>,
        loader_factory: Option<Rc<dyn URLLoaderFactory>>,
    );

    /// Returns how long the request may take. Zero means no timeout. This is
    /// mostly useful for unary requests.
    fn get_request_timeout_duration(&self) -> TimeDelta;

    /// Creates a `ScopedProtobufHttpRequest` that cancels the request when it is
    /// dropped. Does nothing if the request is no longer in the client's list.
    fn create_scoped_request(this: &Rc<RefCell<Self>>) -> Box<ScopedProtobufHttpRequest> {
        let weak: Weak<RefCell<Self>> = Rc::downgrade(this);
        Box::new(ScopedProtobufHttpRequest::new(Box::new(move || {
            if let Some(this) = weak.upgrade() {
                invalidate(&this);
            }
        })))
    }
}

/// `StartRequest()`: called by the client. Starts the request with its loader
/// factory, its URL loader creator and its invalidator. `task_queue` is the
/// queue that the retry timer runs on, which is the sequence of the caller in
/// C++.
pub fn start_request<T: ProtobufHttpRequestOps>(
    this: &Rc<RefCell<T>>,
    loader_factory: Option<Rc<dyn URLLoaderFactory>>,
    create_url_loader: CreateUrlLoader,
    invalidator: Box<dyn FnOnce()>,
    task_queue: TaskQueue,
) {
    {
        let mut request = this.borrow_mut();
        let base = request.base_mut();
        debug_assert!(base.create_url_loader.is_none());
        debug_assert!(base.invalidator.is_none());
        let retry_policy = base.config.retry_policy.clone();
        if let Some(retry_policy) = retry_policy {
            // Without a backoff policy `retry_entry` stays `None`: no retries.
            base.retry_entry = RetryEntry::new(&retry_policy, task_queue.clone());
        }
        base.loader_factory = loader_factory;
        base.create_url_loader = Some(create_url_loader);
        base.invalidator = Some(invalidator);
    }
    do_request(this);
}

/// `DoRequest()`: creates the URL loader and starts the attempt. Called by
/// `start_request` and by the retry timer.
pub fn do_request<T: ProtobufHttpRequestOps>(this: &Rc<RefCell<T>>) {
    let loader_factory = {
        let mut request = this.borrow_mut();
        let base = request.base_mut();
        let Some(create_url_loader) = base.create_url_loader.clone() else {
            debug_assert!(false, "DoRequest called before StartRequest");
            return;
        };
        let url_loader = create_url_loader(&base.config);
        base.url_loader = Some(url_loader);
        base.loader_factory.clone()
    };
    T::start_request_internal(this, loader_factory);
}

/// `Invalidate()`: runs the invalidator, if it is set. The invalidator is taken
/// out first, so that it can drop the request.
pub fn invalidate<T: ProtobufHttpRequestOps>(this: &Rc<RefCell<T>>) {
    let invalidator = this.borrow_mut().base_mut().invalidator.take();
    if let Some(invalidator) = invalidator {
        invalidator();
    }
}

/// `HandleRetry()`: called when a request fails. Returns true if the failure is
/// handled by a retry, in which case the caller does not handle the response.
/// Otherwise the caller handles it.
pub fn handle_retry<T: ProtobufHttpRequestOps>(this: &Rc<RefCell<T>>, code: Code) -> bool {
    let mut request = this.borrow_mut();
    let base = request.base_mut();
    debug_assert!(base.loader_factory.is_some());
    let Some(entry) = base.retry_entry.as_mut() else {
        return false;
    };
    if !entry.retriable_error_codes.contains(&code) {
        return false;
    }
    entry.backoff_entry.inform_of_request(false);
    if entry.backoff_entry.get_release_time() >= entry.retry_deadline {
        // The C++ logs that there are no more retries remaining.
        return false;
    }
    let retry_delay = entry.backoff_entry.get_time_until_release();
    let weak = Rc::downgrade(this);
    let timer = entry.queue.post_delayed(retry_delay, move || {
        if let Some(this) = weak.upgrade() {
            do_request(&this);
        }
    });
    // Starting the timer again replaces the pending attempt.
    if let Some(previous) = entry.retry_timer.replace(timer) {
        entry.queue.cancel(previous);
    }
    true
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag;

    use super::*;

    /// A URL loader whose download never completes, and whose status is OK.
    struct OkLoader;

    impl ProtobufUrlLoader for OkLoader {
        fn net_error(&self) -> NetError {
            NET_OK
        }

        fn response_code(&self) -> Option<i32> {
            Some(200)
        }

        fn download_to_string(
            &self,
            _loader_factory: Option<Rc<dyn URLLoaderFactory>>,
            _on_body: BodyCallback,
            _max_body_size: usize,
        ) {
        }
    }

    /// A request that counts the attempts that it starts.
    struct CountingRequest {
        base: ProtobufHttpRequestBase,
        started: Rc<Cell<u32>>,
    }

    impl ProtobufHttpRequestOps for CountingRequest {
        fn base(&self) -> &ProtobufHttpRequestBase {
            &self.base
        }

        fn base_mut(&mut self) -> &mut ProtobufHttpRequestBase {
            &mut self.base
        }

        fn on_auth_failed(_this: &Rc<RefCell<Self>>, _status: &HttpStatus) {}

        fn start_request_internal(
            this: &Rc<RefCell<Self>>,
            _loader_factory: Option<Rc<dyn URLLoaderFactory>>,
        ) {
            let started = this.borrow().started.clone();
            started.set(started.get() + 1);
        }

        fn get_request_timeout_duration(&self) -> TimeDelta {
            TimeDelta::default()
        }
    }

    #[test]
    fn retry_policy_without_backoff_policy_starts_once_and_keeps_no_retry_state() {
        // A GET request, so that no message is needed, with a retry policy that
        // has no backoff policy.
        let config = Box::new(ProtobufHttpRequestConfig {
            path: "/v1/test".to_string(),
            method: "GET".to_string(),
            retry_policy: Some(Rc::new(RetryPolicy::default())),
            ..ProtobufHttpRequestConfig::new(NetworkTrafficAnnotationTag {
                unique_id_hash_code: 0,
            })
        });
        let started = Rc::new(Cell::new(0));
        let request = Rc::new(RefCell::new(CountingRequest {
            base: ProtobufHttpRequestBase::new(config),
            started: started.clone(),
        }));
        let create_url_loader: CreateUrlLoader = Rc::new(
            |_config: &ProtobufHttpRequestConfig| -> Rc<dyn ProtobufUrlLoader> {
                Rc::new(OkLoader)
            },
        );

        start_request(
            &request,
            None,
            create_url_loader,
            Box::new(|| {}),
            TaskQueue::default(),
        );

        assert_eq!(started.get(), 1);
        assert!(request.borrow().base.retry_entry.is_none());
    }
}
