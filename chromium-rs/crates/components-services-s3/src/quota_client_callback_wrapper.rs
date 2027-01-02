// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/services/storage/public/cpp/quota_client_callback_wrapper.h`
//! and `.cc`.
//!
//! Proxies the `mojom::QuotaClient` calls to a wrapped client. Each callback
//! is wrapped, so that it is always called: if the wrapped client drops it
//! without running it, it is called with default values.
//!
//! The sequence checks of the C++ are left out, since the Rust port is not
//! tied to a sequence.

use chromium_mojom::components::services::storage::public::mojom::buckets::bucket_locator::BucketLocator;
use chromium_mojom::components::services::storage::public::mojom::quota_client::QuotaClient;
use chromium_mojom::third_party::blink::public::mojom::quota::quota_types::QuotaStatusCode;
use chromium_mojom::third_party::blink::public::mojom::storage_key::storage_key::StorageKey;

/// The callback of `mojo::WrapCallbackWithDefaultInvokeIfNotRun`. When the
/// returned callback is dropped without being run, the original callback runs
/// with `default`.
fn wrap_callback_with_default_invoke_if_not_run<T: 'static>(
    callback: Box<dyn FnOnce(T)>,
    default: T,
) -> Box<dyn FnOnce(T)> {
    let guard = DefaultInvokeIfNotRun {
        callback: Some(callback),
        default: Some(default),
    };
    Box::new(move |value| {
        let mut guard = guard;
        guard.run(value);
    })
}

/// Runs its callback once: with the value when `run` is called, or with the
/// default when it is dropped first.
struct DefaultInvokeIfNotRun<T> {
    callback: Option<Box<dyn FnOnce(T)>>,
    default: Option<T>,
}

impl<T> DefaultInvokeIfNotRun<T> {
    fn run(&mut self, value: T) {
        if let Some(callback) = self.callback.take() {
            self.default = None;
            callback(value);
        }
    }
}

impl<T> Drop for DefaultInvokeIfNotRun<T> {
    fn drop(&mut self) {
        if let (Some(callback), Some(default)) = (self.callback.take(), self.default.take()) {
            callback(default);
        }
    }
}

/// Stopgap for QuotaClients whose ownership is unclear. Implements
/// `mojom::QuotaClient` by proxying to `wrapped_client`, which must outlive
/// this wrapper.
pub struct QuotaClientCallbackWrapper<'a> {
    wrapped_client: &'a dyn QuotaClient,
}

impl<'a> QuotaClientCallbackWrapper<'a> {
    /// `QuotaClientCallbackWrapper(mojom::QuotaClient* wrapped_client)`.
    pub fn new(wrapped_client: &'a dyn QuotaClient) -> Self {
        Self { wrapped_client }
    }
}

impl QuotaClient for QuotaClientCallbackWrapper<'_> {
    fn get_bucket_usage(&self, bucket: BucketLocator, callback: Box<dyn FnOnce(i64)>) {
        self.wrapped_client.get_bucket_usage(
            bucket,
            wrap_callback_with_default_invoke_if_not_run(callback, 0),
        );
    }

    fn get_default_storage_keys(&self, callback: Box<dyn FnOnce(Vec<StorageKey>)>) {
        self.wrapped_client
            .get_default_storage_keys(wrap_callback_with_default_invoke_if_not_run(
                callback,
                Vec::new(),
            ));
    }

    fn delete_bucket_data(
        &self,
        bucket: BucketLocator,
        callback: Box<dyn FnOnce(QuotaStatusCode)>,
    ) {
        self.wrapped_client.delete_bucket_data(
            bucket,
            wrap_callback_with_default_invoke_if_not_run(callback, QuotaStatusCode::kErrorAbort),
        );
    }

    fn perform_storage_cleanup(&self, callback: Box<dyn FnOnce()>) {
        let wrapped =
            wrap_callback_with_default_invoke_if_not_run(Box::new(move |()| callback()), ());
        self.wrapped_client
            .perform_storage_cleanup(Box::new(move || wrapped(())));
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use super::*;

    /// A wrapped client that keeps the callbacks, so the test decides when they
    /// run or are dropped.
    type UsageCallback = Box<dyn FnOnce(i64)>;
    type KeysCallback = Box<dyn FnOnce(Vec<StorageKey>)>;
    type DeleteCallback = Box<dyn FnOnce(QuotaStatusCode)>;
    type CleanupCallback = Box<dyn FnOnce()>;

    #[derive(Default)]
    struct FakeClient {
        usage: RefCell<Option<UsageCallback>>,
        keys: RefCell<Option<KeysCallback>>,
        delete: RefCell<Option<DeleteCallback>>,
        cleanup: RefCell<Option<CleanupCallback>>,
    }

    impl QuotaClient for FakeClient {
        fn get_bucket_usage(&self, _bucket: BucketLocator, callback: Box<dyn FnOnce(i64)>) {
            *self.usage.borrow_mut() = Some(callback);
        }
        fn get_default_storage_keys(&self, callback: Box<dyn FnOnce(Vec<StorageKey>)>) {
            *self.keys.borrow_mut() = Some(callback);
        }
        fn delete_bucket_data(
            &self,
            _bucket: BucketLocator,
            callback: Box<dyn FnOnce(QuotaStatusCode)>,
        ) {
            *self.delete.borrow_mut() = Some(callback);
        }
        fn perform_storage_cleanup(&self, callback: Box<dyn FnOnce()>) {
            *self.cleanup.borrow_mut() = Some(callback);
        }
    }

    #[test]
    fn callbacks_run_with_the_value_when_the_client_runs_them() {
        let client = FakeClient::default();
        let wrapper = QuotaClientCallbackWrapper::new(&client);
        let usage = Rc::new(Cell::new(-1));
        let usage_seen = Rc::clone(&usage);
        wrapper.get_bucket_usage(
            BucketLocator::default(),
            Box::new(move |value| usage_seen.set(value)),
        );
        let run = client.usage.borrow_mut().take();
        if let Some(run) = run {
            run(42);
        }
        assert_eq!(usage.get(), 42);
    }

    #[test]
    fn dropped_callbacks_run_with_defaults() {
        let client = FakeClient::default();
        let wrapper = QuotaClientCallbackWrapper::new(&client);

        let usage = Rc::new(Cell::new(-1));
        let usage_seen = Rc::clone(&usage);
        wrapper.get_bucket_usage(
            BucketLocator::default(),
            Box::new(move |value| usage_seen.set(value)),
        );
        let keys_called = Rc::new(Cell::new(None));
        let keys_seen = Rc::clone(&keys_called);
        wrapper.get_default_storage_keys(Box::new(move |keys: Vec<StorageKey>| {
            keys_seen.set(Some(keys.len()));
        }));
        let delete_status = Rc::new(Cell::new(QuotaStatusCode::kOk));
        let delete_seen = Rc::clone(&delete_status);
        wrapper.delete_bucket_data(
            BucketLocator::default(),
            Box::new(move |status| delete_seen.set(status)),
        );
        let cleanup_called = Rc::new(Cell::new(false));
        let cleanup_seen = Rc::clone(&cleanup_called);
        wrapper.perform_storage_cleanup(Box::new(move || cleanup_seen.set(true)));

        // The wrapped client drops the callbacks without running them.
        client.usage.borrow_mut().take();
        client.keys.borrow_mut().take();
        client.delete.borrow_mut().take();
        client.cleanup.borrow_mut().take();

        assert_eq!(usage.get(), 0);
        assert_eq!(keys_called.get(), Some(0));
        assert_eq!(delete_status.get(), QuotaStatusCode::kErrorAbort);
        assert!(cleanup_called.get());
    }

    #[test]
    fn a_callback_runs_once() {
        let calls = Rc::new(Cell::new(0));
        let counter = Rc::clone(&calls);
        let wrapped = wrap_callback_with_default_invoke_if_not_run(
            Box::new(move |_: i64| counter.set(counter.get() + 1)),
            0,
        );
        wrapped(5);
        assert_eq!(calls.get(), 1);
    }
}
