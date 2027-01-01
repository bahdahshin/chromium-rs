// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/service_worker/url_loader_client_checker.{h,cc}`.
//!
//! [`URLLoaderClientCheckedRemote`] wraps the `URLLoaderClient` remote of a
//! service worker request. It checks that a successful completion is never
//! reported before the response, as `OnComplete` does in C++.
//!
//! The C++ `mojo::Remote` is an unbound remote when the pending remote is
//! null. A [`PendingRemote`] in this crate is always bound, so the `Proxy`
//! always has its remote. The `operator bool` of the C++ code is then
//! [`Proxy::is_bound`], which is `true`.

use std::cell::Cell;

use chromium_mojom::bindings::DataPipeConsumer;
use chromium_mojom::bindings::{PendingRemote, Remote};
use chromium_mojom::services::network::public::mojom::early_hints::EarlyHints;
use chromium_mojom::services::network::public::mojom::url_loader::{
    URLLoaderClient, URLRequestRedirectInfo,
};
use chromium_mojom::services::network::public::mojom::url_loader_completion_status::URLLoaderCompletionStatus;
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use services_network_s3::record_ontransfersizeupdate_utils::{
    record_on_transfer_size_updated_uma, OnTransferSizeUpdatedFrom,
};

/// `net::OK`, the error code of a successful request.
const NET_OK: i32 = 0;

/// `URLLoaderClientCheckedRemote::Proxy`: the remote, and whether a response
/// has been received.
pub struct Proxy {
    /// The remote of the C++ `mojo::Remote`. It is always bound here.
    client: Option<Remote<dyn URLLoaderClient>>,
    on_receive_response_called: Cell<bool>,
}

impl Proxy {
    /// `Proxy(mojo::PendingRemote<URLLoaderClient> client)`.
    pub fn new(client: PendingRemote<dyn URLLoaderClient>) -> Self {
        Self {
            client: Some(client.bind()),
            on_receive_response_called: Cell::new(false),
        }
    }

    /// `operator bool`: whether the remote is bound.
    pub fn is_bound(&self) -> bool {
        self.client.is_some()
    }

    /// `OnReceiveEarlyHints`.
    pub fn on_receive_early_hints(&self, early_hints: EarlyHints) {
        if let Some(client) = &self.client {
            client.call(move |client| client.on_receive_early_hints(early_hints));
        }
    }

    /// `OnReceiveResponse`: records that a response was received, then passes
    /// it on.
    pub fn on_receive_response(
        &self,
        head: URLResponseHead,
        body: Option<DataPipeConsumer>,
        cached_metadata: Option<Vec<u8>>,
    ) {
        self.on_receive_response_called.set(true);
        if let Some(client) = &self.client {
            client.call(move |client| {
                client.on_receive_response(head, body, cached_metadata);
            });
        }
    }

    /// `OnReceiveRedirect`.
    pub fn on_receive_redirect(
        &self,
        redirect_info: URLRequestRedirectInfo,
        head: URLResponseHead,
    ) {
        if let Some(client) = &self.client {
            client.call(move |client| client.on_receive_redirect(redirect_info, head));
        }
    }

    /// `OnUploadProgress`.
    pub fn on_upload_progress(
        &self,
        current_position: i64,
        total_size: i64,
        callback: Box<dyn FnOnce()>,
    ) {
        if let Some(client) = &self.client {
            client.call(move |client| {
                client.on_upload_progress(current_position, total_size, callback);
            });
        }
    }

    /// `OnTransferSizeUpdated`: records the UMA of the class, then passes the
    /// size on.
    pub fn on_transfer_size_updated(&self, transfer_size_diff: i32) {
        record_on_transfer_size_updated_uma(
            OnTransferSizeUpdatedFrom::kURLLoaderClientCheckedRemote,
        );
        if let Some(client) = &self.client {
            client.call(move |client| client.on_transfer_size_updated(transfer_size_diff));
        }
    }

    /// `OnComplete`.
    ///
    /// # Panics
    ///
    /// Panics if the request succeeded and no response was received, as the
    /// `NOTREACHED()` of the C++ code does.
    pub fn on_complete(&self, status: URLLoaderCompletionStatus) {
        if status.error_code == NET_OK && !self.on_receive_response_called.get() {
            panic!("OnComplete with net::OK before OnReceiveResponse");
        }
        if let Some(client) = &self.client {
            client.call(move |client| client.on_complete(status));
        }
    }
}

/// `URLLoaderClientCheckedRemote`: the checked remote of a request.
pub struct URLLoaderClientCheckedRemote {
    proxy: Proxy,
}

impl URLLoaderClientCheckedRemote {
    /// `URLLoaderClientCheckedRemote(mojo::PendingRemote<URLLoaderClient>)`.
    /// The methods of `URLLoaderClient` must not have been called on `client`
    /// before.
    pub fn new(client: PendingRemote<dyn URLLoaderClient>) -> Self {
        Self {
            proxy: Proxy::new(client),
        }
    }

    /// `operator->`: the proxy.
    pub fn proxy(&self) -> &Proxy {
        &self.proxy
    }

    /// `operator bool`.
    pub fn is_bound(&self) -> bool {
        self.proxy.is_bound()
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use chromium_base::task::TaskQueue;
    use chromium_mojom::bindings::{self, DataPipeConsumer};

    use super::*;

    /// The client of the test. It records the calls in order.
    #[derive(Default)]
    struct FakeClient {
        events: RefCell<Vec<String>>,
    }

    impl URLLoaderClient for FakeClient {
        fn on_receive_early_hints(&self, _early_hints: EarlyHints) {
            self.events.borrow_mut().push("early_hints".to_string());
        }
        fn on_receive_response(
            &self,
            _head: URLResponseHead,
            _body: Option<DataPipeConsumer>,
            cached_metadata: Option<Vec<u8>>,
        ) {
            let metadata = cached_metadata.map_or(0, |bytes| bytes.len());
            self.events
                .borrow_mut()
                .push(format!("response {metadata}"));
        }
        fn on_receive_redirect(
            &self,
            _redirect_info: URLRequestRedirectInfo,
            _head: URLResponseHead,
        ) {
            self.events.borrow_mut().push("redirect".to_string());
        }
        fn on_upload_progress(
            &self,
            current_position: i64,
            total_size: i64,
            callback: Box<dyn FnOnce()>,
        ) {
            self.events
                .borrow_mut()
                .push(format!("upload {current_position}/{total_size}"));
            callback();
        }
        fn on_transfer_size_updated(&self, transfer_size_diff: i32) {
            self.events
                .borrow_mut()
                .push(format!("transfer {transfer_size_diff}"));
        }
        fn on_complete(&self, status: URLLoaderCompletionStatus) {
            self.events
                .borrow_mut()
                .push(format!("complete {}", status.error_code));
        }
    }

    /// Makes a checked remote and the client that receives its calls. The
    /// client is kept alive by the test.
    fn setup(
        queue: &TaskQueue,
    ) -> (
        URLLoaderClientCheckedRemote,
        Rc<FakeClient>,
        chromium_mojom::bindings::Receiver<dyn URLLoaderClient>,
    ) {
        let client = Rc::new(FakeClient::default());
        let (pending, receiver) = bindings::pipe::<dyn URLLoaderClient>(queue);
        let bound = receiver.bind(client.clone());
        (URLLoaderClientCheckedRemote::new(pending), client, bound)
    }

    #[test]
    fn a_new_remote_is_bound() {
        let queue = TaskQueue::default();
        let (pending, _receiver) = bindings::pipe::<dyn URLLoaderClient>(&queue);
        assert!(URLLoaderClientCheckedRemote::new(pending).is_bound());
    }

    #[test]
    fn calls_are_forwarded_in_order() {
        let queue = TaskQueue::default();
        let (checked, client, _receiver) = setup(&queue);
        checked
            .proxy()
            .on_receive_response(URLResponseHead::default(), None, Some(vec![1, 2]));
        checked.proxy().on_transfer_size_updated(-7);
        checked.proxy().on_upload_progress(3, 9, Box::new(|| {}));
        checked.proxy().on_complete(URLLoaderCompletionStatus {
            error_code: NET_OK,
            ..Default::default()
        });
        queue.run_until_idle();
        assert_eq!(
            *client.events.borrow(),
            vec!["response 2", "transfer -7", "upload 3/9", "complete 0"]
        );
    }

    #[test]
    fn early_hints_and_redirects_are_forwarded() {
        let queue = TaskQueue::default();
        let (checked, client, _receiver) = setup(&queue);
        checked
            .proxy()
            .on_receive_early_hints(EarlyHints::default());
        checked.proxy().on_receive_redirect(
            URLRequestRedirectInfo::default(),
            URLResponseHead::default(),
        );
        queue.run_until_idle();
        assert_eq!(*client.events.borrow(), vec!["early_hints", "redirect"]);
    }

    #[test]
    fn an_error_completion_is_forwarded_without_a_response() {
        let queue = TaskQueue::default();
        let (checked, client, _receiver) = setup(&queue);
        checked.proxy().on_complete(URLLoaderCompletionStatus {
            error_code: -1,
            ..Default::default()
        });
        queue.run_until_idle();
        assert_eq!(*client.events.borrow(), vec!["complete -1"]);
    }

    #[test]
    #[should_panic(expected = "before OnReceiveResponse")]
    fn a_successful_completion_without_a_response_panics() {
        let queue = TaskQueue::default();
        let (checked, _client, _receiver) = setup(&queue);
        checked.proxy().on_complete(URLLoaderCompletionStatus {
            error_code: NET_OK,
            ..Default::default()
        });
    }
}
