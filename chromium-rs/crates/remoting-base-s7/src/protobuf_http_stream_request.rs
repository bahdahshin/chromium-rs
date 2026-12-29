// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/base/protobuf_http_stream_request.h` and
//! `remoting/base/protobuf_http_stream_request.cc`.
//!
//! [`ProtobufHttpStreamRequest`] is a server-streaming request. Its messages
//! come from a [`ProtobufHttpStreamParser`], which gets the data of the URL
//! loader. The request is closed by the status in the stream, by a failure of
//! the loader, or by a timeout while the stream is not yet ready.
//!
//! ## Not ported
//!
//! The C++ class is a `ProtobufHttpRequestBase` and a
//! `network::SimpleURLLoaderStreamConsumer`. Its functions that start the
//! stream, close it or complete it need two things that `remoting-host-s9`
//! keeps private:
//!
//! - the URL loader of the request (`ProtobufHttpRequestBase::url_loader`),
//!   which must call `DownloadAsStream`, and which gives the status of the
//!   request when it completes (`GetUrlLoaderStatus`), and
//! - the invalidator that the client gave to `StartRequest`
//!   (`ProtobufHttpRequestBase::invalidator`), which the close path runs so that
//!   the client drops the request.
//!
//! Without them, the following are `missing` in `PORTED.tsv`:
//! `StartRequestInternal`, `OnStreamClosed`, `OnComplete` and
//! `OnStreamReadyTimeout`. The trait `ProtobufHttpRequestOps` is not
//! implemented for this type for the same reason, since it requires
//! `StartRequestInternal`. The request therefore cannot be started by
//! `ProtobufHttpClient::execute_request`.
//!
//! ## Differences from the C++
//!
//! - The message callback is typed: [`ProtobufHttpStreamRequest::set_message_callback`]
//!   takes `Rc<dyn Fn(Box<M>)>`, and the decoding of each message is done with
//!   `wire::Message::decode`. A message that does not decode is dropped, as the
//!   C++ code does after `LOG(ERROR)`.
//! - The callbacks are called with the request's `RefCell` released, so they
//!   may use the request. `OnDataReceived` and the others take the request as
//!   `&Rc<RefCell<Self>>` for this reason.
//! - `OnRetry` is `NOTIMPLEMENTED()` in C++. It logs, and it drops the
//!   callback that would start the retry, as this port has no logger.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;
use chromium_proto::wire::Message;
use remoting_base_s1::http_status::HttpStatus;
use remoting_base_s1::protobuf_http_request_config::ProtobufHttpRequestConfig;
use remoting_host_s9::base::protobuf_http_request_base::ProtobufHttpRequestBase;

use crate::protobuf_http_stream_parser::{
    MessageCallback, ProtobufHttpStreamParser, StreamClosedCallback,
};

/// How long a stream may take to send its first data.
/// `ProtobufHttpStreamRequest::kStreamReadyTimeoutDuration`.
pub const STREAM_READY_TIMEOUT_DURATION: TimeDelta = TimeDelta::from_secs(30);

/// The callback for each message of a stream: it gets the decoded message.
/// `ProtobufHttpStreamRequest::MessageCallback<MessageType>`.
pub type MessageCallbackOf<M> = Rc<dyn Fn(Box<M>)>;

/// A server-streaming request. `remoting::ProtobufHttpStreamRequest`.
pub struct ProtobufHttpStreamRequest {
    base: ProtobufHttpRequestBase,
    /// Set when the request is started. The C++ creates the parser when the
    /// request starts, and it deletes it with the request.
    pub stream_parser: Option<Rc<ProtobufHttpStreamParser>>,
    /// The timer that closes the stream if no data arrives in time. The C++
    /// `OneShotTimer` is a task of the queue it runs on.
    pub stream_ready_timeout_timer: Option<(TaskQueue, TaskId)>,
    /// Called once, when the stream is ready to receive data.
    pub stream_ready_callback: Option<Box<dyn FnOnce()>>,
    /// Called once, when the stream is closed.
    pub stream_closed_callback: Option<StreamClosedCallback>,
    /// Decodes a message and gives it to the caller. Set by
    /// [`Self::set_message_callback`].
    pub message_callback: Option<MessageCallback>,
}

impl ProtobufHttpStreamRequest {
    /// Creates the request. A retry policy is not supported, so the config must
    /// not have one. The C++ `DCHECK`s this.
    pub fn new(request_config: Box<ProtobufHttpRequestConfig>) -> Self {
        let base = ProtobufHttpRequestBase::new(request_config);
        debug_assert!(
            base.config().retry_policy.is_none(),
            "Stream requests don't support retries."
        );
        Self {
            base,
            stream_parser: None,
            stream_ready_timeout_timer: None,
            stream_ready_callback: None,
            stream_closed_callback: None,
            message_callback: None,
        }
    }

    /// The base of the request.
    pub fn base(&self) -> &ProtobufHttpRequestBase {
        &self.base
    }

    /// `SetStreamReadyCallback`: called when the stream is ready to receive data.
    pub fn set_stream_ready_callback(&mut self, callback: Box<dyn FnOnce()>) {
        self.stream_ready_callback = Some(callback);
    }

    /// `SetStreamClosedCallback`: called when the stream is closed.
    pub fn set_stream_closed_callback(&mut self, callback: StreamClosedCallback) {
        self.stream_closed_callback = Some(callback);
    }

    /// `SetMessageCallback<MessageType>`: called for each message of the stream.
    /// The message is decoded as `M`.
    pub fn set_message_callback<M: Message>(&mut self, callback: MessageCallbackOf<M>) {
        self.message_callback = Some(Rc::new(move |bytes: &[u8]| {
            // A message that does not decode is dropped. The C++ logs an error.
            if let Ok(message) = M::decode(bytes) {
                callback(Box::new(message));
            }
        }));
    }

    /// `OnMessage`: called by the parser for each message. Nothing is called if
    /// no message callback is set.
    pub fn on_message(this: &Rc<RefCell<Self>>, message: &[u8]) {
        let callback = this.borrow().message_callback.clone();
        if let Some(callback) = callback {
            callback(message);
        }
    }

    /// `OnAuthFailed`: the status goes to the stream closed callback. Unlike the
    /// close path, this does not run the invalidator, since the request was
    /// never started.
    pub fn on_auth_failed(this: &Rc<RefCell<Self>>, status: &HttpStatus) {
        let callback = this.borrow_mut().stream_closed_callback.take();
        if let Some(callback) = callback {
            callback(status);
        }
    }

    /// `GetRequestTimeoutDuration`: a stream has no timeout of its own, so it is
    /// zero.
    pub fn get_request_timeout_duration(&self) -> TimeDelta {
        TimeDelta::ZERO
    }

    /// `OnDataReceived`: stops the ready timer, calls the ready callback once,
    /// gives the data to the parser and then calls `resume`.
    pub fn on_data_received(this: &Rc<RefCell<Self>>, data: &[u8], resume: Box<dyn FnOnce()>) {
        let (ready_callback, parser) = {
            let mut request = this.borrow_mut();
            if let Some((queue, timer)) = request.stream_ready_timeout_timer.take() {
                queue.cancel(timer);
            }
            (
                request.stream_ready_callback.take(),
                request.stream_parser.clone(),
            )
        };
        if let Some(callback) = ready_callback {
            callback();
        }
        debug_assert!(parser.is_some(), "OnDataReceived before the stream started");
        if let Some(parser) = parser {
            parser.append(data);
        }
        resume();
    }

    /// `OnRetry`: `NOTIMPLEMENTED()` in C++. Stream requests are never retried,
    /// so the retry is dropped without being run.
    pub fn on_retry(start_retry: Box<dyn FnOnce()>) {
        drop(start_retry);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stream_ready_timeout_is_thirty_seconds() {
        assert_eq!(STREAM_READY_TIMEOUT_DURATION, TimeDelta::from_secs(30));
    }
}
