// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/loader/mime_sniffing_url_loader.h`
//! and `third_party/blink/common/loader/mime_sniffing_url_loader.cc`.
//!
//! The loader sits between a network URL loader and its client. It holds the
//! response body until it has sniffed the MIME type (at most
//! `net::kMaxBytesToSniff` bytes), then gives the throttle the new response head
//! and a fresh body pipe, and forwards the rest of the body.
//!
//! What the C++ gets from mojo and from other classes is a trait here:
//! - [`ThrottleResume`] is `MimeSniffingThrottle::ResumeWithNewResponseHead`,
//!   the class of `mime_sniffing_throttle.cc`, which is not ported yet.
//! - [`MimeSniffer`] is `net::SniffMimeType`, of `net/base/mime_sniffer.cc`,
//!   which no crate has.
//! - [`SimpleWatcher`] is `mojo::SimpleWatcher` with `ArmingPolicy::MANUAL`.
//!   The host calls [`MimeSniffingURLLoader::on_body_readable`] and
//!   [`MimeSniffingURLLoader::on_body_writable`] when the watcher fires.
//!
//! The URL loader and the URL loader client are the mojom traits of
//! `chromium-mojom`. The source loader is a `Box<dyn URLLoader>` bound by the
//! host, and the destination client is a `Box<dyn URLLoaderClient>`.
//!
//! Deviations from the C++:
//! - A C++ `BeginReadData` gives a view of the pipe, and `EndReadData(n)` takes
//!   only the `n` bytes that were written. The data pipe of `chromium-mojom`
//!   has no view, so the bytes are read out. The bytes that the producer does
//!   not take are kept in `forward_pending` and written first, and the producer
//!   watcher is armed for them.
//! - `mojo::CreateDataPipe(nullptr, ...)` uses a system-dependent capacity,
//!   which is a parameter here ([`MimeSniffingURLLoader::create_loader`]).
//! - The C++ `CreateLoader` returns a raw pointer to the self-owned loader. The
//!   port returns the loader by value, and the host owns it.
//! - The C++ `NOTREACHED()` calls are `panic!`s.

use std::rc::Weak;

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{
    data_pipe, pipe, DataPipeConsumer, DataPipeError, DataPipeProducer, PendingReceiver,
    PendingRemote, Remote,
};
use chromium_mojom::services::network::public::mojom::http_request_headers::HttpRequestHeadersUpdateParams;
use chromium_mojom::services::network::public::mojom::request_priority::RequestPriority;
use chromium_mojom::services::network::public::mojom::url_loader::{URLLoader, URLLoaderClient};
use chromium_mojom::services::network::public::mojom::url_loader_completion_status::URLLoaderCompletionStatus;
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use services_network_s3::record_ontransfersizeupdate_utils::{
    record_on_transfer_size_updated_uma, OnTransferSizeUpdatedFrom,
};
use url_s2::gurl::GURL;

/// `net::kMaxBytesToSniff`.
pub const K_MAX_BYTES_TO_SNIFF: usize = 1024;

/// `net::OK`: the error code of a successful load.
const NET_OK: i32 = 0;

/// `MimeSniffingURLLoader::kDefaultMimeType`.
pub const K_DEFAULT_MIME_TYPE: &str = "text/plain";

/// `MimeSniffingThrottle::ResumeWithNewResponseHead`: the throttle that the
/// loader resumes once it knows the MIME type.
pub trait ThrottleResume {
    /// Resumes the request with `head`. `body` is `None` when there is no body
    /// to send.
    fn resume_with_new_response_head(&self, head: URLResponseHead, body: Option<DataPipeConsumer>);
}

/// `net::SniffMimeType`.
pub trait MimeSniffer {
    /// Sniffs `content`, which starts at `url`, with the type that the server
    /// sent as `type_hint`. Writes the type to `new_type` and returns whether the
    /// decision is final.
    fn sniff_mime_type(
        &self,
        content: &[u8],
        url: &GURL,
        type_hint: &str,
        force_sniff_file_urls_for_html: bool,
        new_type: &mut String,
    ) -> bool;
}

/// `mojo::SimpleWatcher` with `ArmingPolicy::MANUAL`: it watches one pipe and
/// the host delivers its events. `arm_or_notify` asks for the next event.
pub trait SimpleWatcher {
    /// Starts watching for the signals. Readable for the consumer, writable
    /// for the producer. Peer-closed is always included.
    fn watch(&mut self, signal_readable: bool);
    /// `ArmOrNotify()`: the next event comes, or comes soon if one is ready.
    fn arm_or_notify(&mut self);
    /// `Cancel()`: no more events.
    fn cancel(&mut self);
}

/// `MimeSniffingURLLoader::State`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    WaitForBody,
    Sniffing,
    Sending,
    Completed,
    Aborted,
}

/// `blink::MimeSniffingURLLoader`.
pub struct MimeSniffingURLLoader {
    throttle: Option<Weak<dyn ThrottleResume>>,
    source_url_loader: Option<Remote<dyn URLLoader>>,
    source_url_client_receiver: Option<PendingReceiver<dyn URLLoaderClient>>,
    destination_url_loader_client: Option<Remote<dyn URLLoaderClient>>,
    response_url: GURL,
    response_head: Option<URLResponseHead>,
    sniffer: Box<dyn MimeSniffer>,
    body_pipe_capacity: usize,
    state: State,
    complete_status: Option<URLLoaderCompletionStatus>,
    buffered_body: Vec<u8>,
    bytes_remaining_in_buffer: usize,
    body_consumer_handle: Option<DataPipeConsumer>,
    body_producer_handle: Option<DataPipeProducer>,
    body_consumer_watcher: Box<dyn SimpleWatcher>,
    body_producer_watcher: Box<dyn SimpleWatcher>,
    /// Bytes that were read from the source pipe and not yet written.
    forward_pending: Vec<u8>,
}

impl MimeSniffingURLLoader {
    /// The private constructor of the C++ class. `body_pipe_capacity` is the
    /// capacity of the pipe that the loader creates for the sniffed body.
    #[allow(clippy::too_many_arguments)]
    fn new(
        throttle: Option<Weak<dyn ThrottleResume>>,
        response_url: GURL,
        response_head: URLResponseHead,
        destination_url_loader_client: PendingRemote<dyn URLLoaderClient>,
        sniffer: Box<dyn MimeSniffer>,
        body_pipe_capacity: usize,
        body_consumer_watcher: Box<dyn SimpleWatcher>,
        body_producer_watcher: Box<dyn SimpleWatcher>,
    ) -> Self {
        Self {
            throttle,
            source_url_loader: None,
            source_url_client_receiver: None,
            destination_url_loader_client: Some(destination_url_loader_client.bind()),
            response_url,
            response_head: Some(response_head),
            sniffer,
            body_pipe_capacity,
            state: State::WaitForBody,
            complete_status: None,
            buffered_body: Vec::new(),
            bytes_remaining_in_buffer: 0,
            body_consumer_handle: None,
            body_producer_handle: None,
            body_consumer_watcher,
            body_producer_watcher,
            forward_pending: Vec::new(),
        }
    }

    /// `MimeSniffingURLLoader::CreateLoader`. Makes the pipes of the loader:
    /// the `URLLoader` that the downstream uses (its receiver is returned, and
    /// the host binds it to the loader), and the client that the loader
    /// forwards to (its receiver is returned for the downstream).
    #[allow(clippy::too_many_arguments)]
    pub fn create_loader(
        queue: &TaskQueue,
        throttle: Option<Weak<dyn ThrottleResume>>,
        response_url: GURL,
        response_head: URLResponseHead,
        sniffer: Box<dyn MimeSniffer>,
        body_pipe_capacity: usize,
        body_consumer_watcher: Box<dyn SimpleWatcher>,
        body_producer_watcher: Box<dyn SimpleWatcher>,
    ) -> CreatedLoader {
        let (url_loader, url_loader_receiver) = pipe::<dyn URLLoader>(queue);
        let (url_loader_client, url_loader_client_receiver) = pipe::<dyn URLLoaderClient>(queue);
        let loader = Self::new(
            throttle,
            response_url,
            response_head,
            url_loader_client,
            sniffer,
            body_pipe_capacity,
            body_consumer_watcher,
            body_producer_watcher,
        );
        CreatedLoader {
            url_loader,
            url_loader_receiver,
            url_loader_client_receiver,
            loader,
        }
    }

    /// The state of the loader.
    pub fn state(&self) -> State {
        self.state
    }

    /// `Start()`: binds the source loader and the receiver of its client, and
    /// starts watching the body when there is one.
    pub fn start(
        &mut self,
        source_url_loader_remote: PendingRemote<dyn URLLoader>,
        source_url_client_receiver: PendingReceiver<dyn URLLoaderClient>,
        body: Option<DataPipeConsumer>,
    ) {
        self.source_url_loader = Some(source_url_loader_remote.bind());
        self.source_url_client_receiver = Some(source_url_client_receiver);
        let Some(body) = body else {
            return;
        };
        self.state = State::Sniffing;
        self.body_consumer_handle = Some(body);
        self.body_consumer_watcher.watch(true);
        self.body_consumer_watcher.arm_or_notify();
    }

    /// `OnReceiveEarlyHints`: the loader never gets early hints from the source.
    pub fn on_receive_early_hints(&mut self) {
        panic!("NOTREACHED: early hints do not reach MimeSniffingURLLoader");
    }

    /// `OnReceiveResponse`: the loader never gets a response from the source.
    pub fn on_receive_response(&mut self) {
        panic!("NOTREACHED: a response does not reach MimeSniffingURLLoader");
    }

    /// `OnReceiveRedirect`: the loader never gets a redirect from the source.
    pub fn on_receive_redirect(&mut self) {
        panic!("NOTREACHED: a redirect does not reach MimeSniffingURLLoader");
    }

    /// `OnUploadProgress`: forwarded to the destination client.
    pub fn on_upload_progress(
        &mut self,
        current_position: i64,
        total_size: i64,
        ack: Box<dyn FnOnce()>,
    ) {
        if let Some(client) = &self.destination_url_loader_client {
            client.call(move |client| client.on_upload_progress(current_position, total_size, ack));
        }
    }

    /// `OnTransferSizeUpdated`: records the UMA, then forwards to the destination.
    pub fn on_transfer_size_updated(&mut self, transfer_size_diff: i32) {
        record_on_transfer_size_updated_uma(OnTransferSizeUpdatedFrom::kMimeSniffingURLLoader);
        if let Some(client) = &self.destination_url_loader_client {
            client.call(move |client| client.on_transfer_size_updated(transfer_size_diff));
        }
    }

    /// `OnComplete`: the source has finished. While the body is held, the status
    /// is kept until the body has been sent.
    pub fn on_complete(&mut self, status: URLLoaderCompletionStatus) {
        debug_assert!(self.complete_status.is_none());
        match self.state {
            State::WaitForBody => {
                debug_assert_ne!(NET_OK, status.error_code);
                self.state = State::Completed;
                if let Some(head) = self.response_head.as_mut() {
                    head.mime_type = K_DEFAULT_MIME_TYPE.to_owned();
                }
                let Some(throttle) = self.throttle.as_ref().and_then(Weak::upgrade) else {
                    self.abort();
                    return;
                };
                if let Some(head) = self.response_head.take() {
                    throttle.resume_with_new_response_head(head, None);
                }
                if let Some(client) = &self.destination_url_loader_client {
                    client.call(move |client| client.on_complete(status));
                }
            }
            State::Sniffing | State::Sending => {
                self.complete_status = Some(status);
            }
            State::Completed => {
                if let Some(client) = &self.destination_url_loader_client {
                    client.call(move |client| client.on_complete(status));
                }
            }
            State::Aborted => panic!("NOTREACHED: complete after abort"),
        }
    }

    /// `FollowRedirect`: the loader never gets a redirect from the source.
    pub fn follow_redirect(
        &mut self,
        _headers_update_params: HttpRequestHeadersUpdateParams,
        _new_url: Option<GURL>,
    ) {
        panic!("NOTREACHED: a redirect does not reach MimeSniffingURLLoader");
    }

    /// `SetPriority`: forwarded to the source loader, unless aborted.
    pub fn set_priority(&mut self, priority: RequestPriority, intra_priority_value: i32) {
        if self.state == State::Aborted {
            return;
        }
        if let Some(source) = &self.source_url_loader {
            source.call(move |source| source.set_priority(priority, intra_priority_value));
        }
    }

    /// `OnBodyReadable`: the consumer has data, or its peer has closed.
    pub fn on_body_readable(&mut self) {
        if self.state == State::Sending {
            self.forward_body_to_client();
            return;
        }
        debug_assert_eq!(State::Sniffing, self.state);
        let read = match self.body_consumer_handle.as_ref() {
            Some(consumer) => consumer.read(K_MAX_BYTES_TO_SNIFF),
            None => Err(DataPipeError::Closed),
        };
        let bytes = match read {
            Ok(bytes) => bytes,
            Err(DataPipeError::Closed) => {
                self.complete_sniffing();
                return;
            }
            Err(DataPipeError::ShouldWait) => {
                self.body_consumer_watcher.arm_or_notify();
                return;
            }
        };
        self.buffered_body.extend_from_slice(&bytes);
        let mut new_type = String::new();
        let type_hint = self
            .response_head
            .as_ref()
            .map(|head| head.mime_type.clone())
            .unwrap_or_default();
        let made_final_decision = self.sniffer.sniff_mime_type(
            &self.buffered_body,
            &self.response_url,
            &type_hint,
            false,
            &mut new_type,
        );
        if let Some(head) = self.response_head.as_mut() {
            head.mime_type = new_type;
            head.did_mime_sniff = true;
        }
        if made_final_decision {
            self.complete_sniffing();
            return;
        }
        self.body_consumer_watcher.arm_or_notify();
    }

    /// `OnBodyWritable`: the producer can take more data.
    pub fn on_body_writable(&mut self) {
        debug_assert_eq!(State::Sending, self.state);
        if self.bytes_remaining_in_buffer > 0 {
            self.send_received_body_to_client();
        } else {
            self.forward_body_to_client();
        }
    }

    /// `CompleteSniffing`: the type is known. The body pipe for the throttle is
    /// made, and the held body is sent.
    fn complete_sniffing(&mut self) {
        debug_assert_eq!(State::Sniffing, self.state);
        if self.buffered_body.is_empty() {
            if let Some(head) = self.response_head.as_mut() {
                head.mime_type = K_DEFAULT_MIME_TYPE.to_owned();
            }
        }
        self.state = State::Sending;
        self.bytes_remaining_in_buffer = self.buffered_body.len();
        let Some(throttle) = self.throttle.as_ref().and_then(Weak::upgrade) else {
            self.abort();
            return;
        };
        let (producer, consumer) = data_pipe(self.body_pipe_capacity);
        self.body_producer_handle = Some(producer);
        if let Some(head) = self.response_head.take() {
            throttle.resume_with_new_response_head(head, Some(consumer));
        }
        self.body_producer_watcher.watch(false);
        if self.bytes_remaining_in_buffer > 0 {
            self.send_received_body_to_client();
            return;
        }
        self.complete_sending();
    }

    /// `CompleteSending`: the held body is all sent. The status of the source
    /// is passed on, and the pipes are released.
    fn complete_sending(&mut self) {
        debug_assert_eq!(State::Sending, self.state);
        self.state = State::Completed;
        if let Some(status) = self.complete_status.clone() {
            if let Some(client) = &self.destination_url_loader_client {
                client.call(move |client| client.on_complete(status));
            }
        }
        self.body_consumer_watcher.cancel();
        self.body_producer_watcher.cancel();
        self.body_consumer_handle = None;
        self.body_producer_handle = None;
    }

    /// `SendReceivedBodyToClient`: writes the bytes of the held body that are
    /// not yet sent.
    fn send_received_body_to_client(&mut self) {
        debug_assert_eq!(State::Sending, self.state);
        debug_assert!(self.bytes_remaining_in_buffer > 0);
        let start = self.buffered_body.len() - self.bytes_remaining_in_buffer;
        let written = match self.body_producer_handle.as_ref() {
            Some(producer) => producer.write(&self.buffered_body[start..]),
            None => Err(DataPipeError::Closed),
        };
        match written {
            Ok(sent) => {
                self.bytes_remaining_in_buffer -= sent;
            }
            Err(DataPipeError::Closed) => {
                self.abort();
                return;
            }
            Err(DataPipeError::ShouldWait) => {
                self.body_producer_watcher.arm_or_notify();
                return;
            }
        }
        self.body_producer_watcher.arm_or_notify();
    }

    /// `ForwardBodyToClient`: copies the body from the source pipe to the
    /// throttle's pipe.
    fn forward_body_to_client(&mut self) {
        debug_assert_eq!(0, self.bytes_remaining_in_buffer);
        if self.forward_pending.is_empty() {
            let read = match self.body_consumer_handle.as_ref() {
                Some(consumer) => consumer.read(K_MAX_BYTES_TO_SNIFF),
                None => Err(DataPipeError::Closed),
            };
            match read {
                Ok(bytes) => self.forward_pending = bytes,
                Err(DataPipeError::ShouldWait) => {
                    self.body_consumer_watcher.arm_or_notify();
                    return;
                }
                Err(DataPipeError::Closed) => {
                    self.complete_sending();
                    return;
                }
            }
        }
        let written = match self.body_producer_handle.as_ref() {
            Some(producer) => producer.write(&self.forward_pending),
            None => Err(DataPipeError::Closed),
        };
        match written {
            Ok(written) => {
                self.forward_pending.drain(..written);
                if self.forward_pending.is_empty() {
                    self.body_consumer_watcher.arm_or_notify();
                } else {
                    self.body_producer_watcher.arm_or_notify();
                }
            }
            Err(DataPipeError::Closed) => self.abort(),
            Err(DataPipeError::ShouldWait) => self.body_producer_watcher.arm_or_notify(),
        }
    }

    /// `Abort`: stops watching and releases the source and the client.
    fn abort(&mut self) {
        self.state = State::Aborted;
        self.body_consumer_watcher.cancel();
        self.body_producer_watcher.cancel();
        self.source_url_loader = None;
        self.source_url_client_receiver = None;
        self.destination_url_loader_client = None;
    }
}

/// What [`MimeSniffingURLLoader::create_loader`] makes.
pub struct CreatedLoader {
    /// The `URLLoader` pipe that the downstream uses.
    pub url_loader: PendingRemote<dyn URLLoader>,
    /// The receiver of that pipe, which the host binds to the loader.
    pub url_loader_receiver: PendingReceiver<dyn URLLoader>,
    /// The receiver of the client pipe, which the downstream binds.
    pub url_loader_client_receiver: PendingReceiver<dyn URLLoaderClient>,
    /// The loader.
    pub loader: MimeSniffingURLLoader,
}
