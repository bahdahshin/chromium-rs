// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/stream_transport/public/proto_stream/stream_connection_delegate.h`
//! and `stream_connection_delegate.cc`.
//!
//! `base::OnceCallback<void(std::unique_ptr<network::ResourceRequest>)>` is a
//! boxed `FnOnce`. A null `unique_ptr` is `None`.

use services_network_s6::resource_request::ResourceRequest;

/// `StreamUploadBody`: an upload body to send with a connection request.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StreamUploadBody {
    /// The body bytes. Bytes that are not UTF-8 are kept as they are.
    pub content: Vec<u8>,
    pub content_type: String,
}

/// `StreamConnectionDelegate::PrepareRequestCallback`. Running it with `None`
/// aborts the attempt.
pub type PrepareRequestCallback = Box<dyn FnOnce(Option<Box<ResourceRequest>>)>;

/// `StreamConnectionDelegate`: strategy for how a stream connection is prepared
/// and how it communicates resume state.
///
/// The wire protocol has no built-in resume mechanism: resume state, if any,
/// lives inside message payloads, extracted in `on_message_dispatched` and
/// echoed back through request decoration in `prepare_request`.
pub trait StreamConnectionDelegate {
    /// Called for every dispatched message (one serialized proto), before
    /// observers see it.
    fn on_message_dispatched(&mut self, _message: &[u8]) {}

    /// Called when a connection attempt produced a valid stream.
    fn on_connection_established(&mut self) {}

    /// Called before every connection attempt. Implementations may decorate
    /// `request` and may complete asynchronously; the attempt proceeds when
    /// `callback` is run. Running `callback` with `None` aborts the attempt.
    fn prepare_request(&mut self, request: Box<ResourceRequest>, callback: PrepareRequestCallback);

    /// Called when a connection attempt is rejected at the HTTP level. Returns
    /// true to retry with backoff, or false (the default) to fail permanently.
    fn should_retry_on_http_failure(&self, _response_code: i32) -> bool {
        false
    }

    /// Returns the body to upload with the next connection request, or `None`
    /// for a bodyless (GET) request.
    fn get_connection_request_body(&self) -> Option<StreamUploadBody> {
        None
    }
}

/// Pass-through delegate for servers that need no request decoration.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DefaultStreamConnectionDelegate;

impl StreamConnectionDelegate for DefaultStreamConnectionDelegate {
    fn prepare_request(&mut self, request: Box<ResourceRequest>, callback: PrepareRequestCallback) {
        callback(Some(request));
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;

    #[test]
    fn default_delegate_passes_request_through() {
        let mut delegate = DefaultStreamConnectionDelegate;
        let request = Box::new(ResourceRequest::default());
        let request_address = &*request as *const ResourceRequest;
        let received: Rc<RefCell<Option<Box<ResourceRequest>>>> = Rc::new(RefCell::new(None));
        let received_in_callback = Rc::clone(&received);
        delegate.prepare_request(
            request,
            Box::new(move |prepared| {
                *received_in_callback.borrow_mut() = prepared;
            }),
        );
        let received = received.borrow_mut().take();
        let received = received.expect("the request is passed through");
        assert_eq!(&*received as *const ResourceRequest, request_address);
    }

    #[test]
    fn no_retry_on_http_failure_by_default() {
        let delegate = DefaultStreamConnectionDelegate;
        assert!(!delegate.should_retry_on_http_failure(401));
        assert!(!delegate.should_retry_on_http_failure(503));
    }

    #[test]
    fn no_request_body_by_default() {
        let delegate = DefaultStreamConnectionDelegate;
        assert_eq!(delegate.get_connection_request_body(), None);
    }
}
