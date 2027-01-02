// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/signaling/ftl_messaging_client.h` and
//! `remoting/signaling/ftl_messaging_client.cc`.
//!
//! [`FtlMessagingClient`] sends signaling messages with the FTL API, receives
//! them from a server stream, and acknowledges each one. The three requests it
//! starts (send, acknowledge and the receive stream) go through the trait
//! [`FtlProtobufTransport`]. The C++ class holds a `ProtobufHttpClient`, which
//! the caller supplies through [`FtlProtobufTransportFactory`].
//!
//! ## Differences from the C++
//!
//! - The constructor takes the transport, the build information, and the task
//!   queue, in place of the token getter and the URL loader factory. The
//!   build information replaces the C++ `FtlServicesContext` lookup of the
//!   version, as in `FtlRegistrationManager`.
//! - `LOG` and `VLOG` calls are not ported, since the crate has no logging.
//! - `base::Uuid::GenerateRandomV4()` is a random version 4 UUID from
//!   [`chromium_base::token::SystemRandom`].
//! - A sender registration ID that is not UTF-8 makes the message to be
//!   dropped, since a [`SignalingAddress`] holds text. The C++ keeps the bytes.
//! - `SendMessage` with an address that has no FTL information does nothing
//!   and drops the callback. In C++ this is a `DFATAL`.
//! - The stream opener handed to the strategy holds a `Weak` pointer to the
//!   client. If the client is gone, the stream does not start, and its
//!   callbacks are dropped.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::observers::{CallbackList, Subscription};
use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use chromium_base::token::{SystemRandom, UnguessableToken};
use chromium_proto::remoting::proto::ftl::v1::chromoting_message::ChromotingMessage;
use chromium_proto::remoting::proto::ftl::v1::ftl_messages::{
    BatchAckMessagesRequest, IdType_Type, InboxMessage, InboxMessage_MessageClass,
    InboxMessage_MessageType, InboxSendRequest, ReceiveMessagesRequest,
};
use chromium_proto::wire::Message;
use components_sync_s6::signaling::jingle_message_xml_converter::xml_contains_dtd;
use net_log_s1::network_traffic_annotation::{
    define_network_traffic_annotation, NetworkTrafficAnnotationTag, StringLiteralToHash,
};
use remoting_base_s1::http_status::HttpStatus;
use remoting_base_s1::protobuf_http_request_config::{
    get_simple_retry_policy, MessageLite, ProtobufHttpRequestConfig, RetryPolicy,
};
use remoting_host_s11::signaling::ftl_services_context::{
    create_id_from_string, create_request_header, BuildInfo,
};
use remoting_host_s12::message_channel_strategy::{ChannelClosedCallback, MessageChannelStrategy};
use remoting_host_s12::registration_manager::RegistrationManager;
use remoting_protocol_s3::scoped_protobuf_http_request::ScopedProtobufHttpRequest;
use remoting_protocol_s6::ftl_message_channel_strategy::{
    FtlMessageChannelStrategy, MessageReceivedCallback, StreamOpener,
};
use remoting_protocol_s6::message_channel::MessageChannel;
use remoting_signaling_4::message_tracker::MessageTracker;
use remoting_signaling_4::signaling_address::SignalingAddress;
use remoting_signaling_4::signaling_tracker::SignalingTracker;
use remoting_signaling_4::xmpp_constants::MAX_STANZA_SIZE;

/// `kBatchAckMessagesPath`.
const K_BATCH_ACK_MESSAGES_PATH: &str = "/v1/messages:batchAckMessages";
/// `kReceiveMessagesPath`.
const K_RECEIVE_MESSAGES_PATH: &str = "/v1/messages:receive";
/// `kSendMessagePath`.
const K_SEND_MESSAGE_PATH: &str = "/v1/message:send";

const K_ACK_MESSAGES_TRAFFIC_ANNOTATION: NetworkTrafficAnnotationTag =
    define_network_traffic_annotation(
        StringLiteralToHash::new("ftl_messaging_client_ack_messages"),
        "",
    );
const K_RECEIVE_MESSAGES_TRAFFIC_ANNOTATION: NetworkTrafficAnnotationTag =
    define_network_traffic_annotation(
        StringLiteralToHash::new("ftl_messaging_client_receive_messages"),
        "",
    );
const K_SEND_MESSAGE_TRAFFIC_ANNOTATION: NetworkTrafficAnnotationTag =
    define_network_traffic_annotation(
        StringLiteralToHash::new("ftl_messaging_client_send_messages"),
        "",
    );

/// `kInboxMessageTtl`: one minute.
const K_INBOX_MESSAGE_TTL: TimeDelta = TimeDelta::from_minutes(1);

/// `BatchAckMessages` takes at most this many acknowledgements per call.
const K_MAX_ACKS_PER_CALL: usize = 10;

/// `FtlMessagingClient::DoneCallback`, which is `remoting::HttpStatus` in C++.
pub type DoneCallback = Box<dyn FnOnce(&HttpStatus)>;

/// The requests that the client starts. The trait is the part of
/// `ProtobufHttpClient` that the client calls.
///
/// Each request body is in `config.request_message`. The responses of the
/// unary requests are parsed by the transport, and the client only needs their
/// status, as in the C++ `OnSendMessageResponse` and `OnBatchAckMessagesResponse`.
pub trait FtlProtobufTransport {
    /// Sends an `InboxSendRequest` and calls `on_done` with the status of the
    /// response.
    fn send_message(&self, config: Box<ProtobufHttpRequestConfig>, on_done: DoneCallback);

    /// Sends a `BatchAckMessagesRequest` and calls `on_done` with the status
    /// of the response.
    fn batch_ack_messages(&self, config: Box<ProtobufHttpRequestConfig>, on_done: DoneCallback);

    /// Starts a `ReceiveMessagesRequest` stream. `on_channel_ready` runs when
    /// the stream starts, `on_incoming_msg` for each response, and
    /// `on_channel_closed` when the stream ends or fails. The returned request
    /// cancels the stream when it is dropped.
    fn open_receive_messages_stream(
        &self,
        config: Box<ProtobufHttpRequestConfig>,
        on_channel_ready: Box<dyn FnOnce()>,
        on_incoming_msg: MessageReceivedCallback,
        on_channel_closed: ChannelClosedCallback,
    ) -> Box<ScopedProtobufHttpRequest>;
}

/// Builds the transport of the client from a token getter and a URL loader
/// factory. It stands for the C++ `ProtobufHttpClient` that the public
/// constructor creates, with `FtlServicesContext::GetServerEndpoint()` as its
/// endpoint. The caller supplies the implementation, since the types of the
/// token getter and the URL loader factory are defined by other code.
pub trait FtlProtobufTransportFactory {
    /// The OAuth token getter, as `OAuthTokenGetter*` in C++.
    type TokenGetter;
    /// The URL loader factory, as `scoped_refptr<SharedURLLoaderFactory>` in C++.
    type UrlLoaderFactory;

    /// Creates the transport that sends the requests with the token from
    /// `token_getter` and the loader from `url_loader_factory`.
    fn create_transport(
        &self,
        token_getter: Self::TokenGetter,
        url_loader_factory: Self::UrlLoaderFactory,
    ) -> Box<dyn FtlProtobufTransport>;
}

/// The state of the client. The message channel's stream callbacks reach it
/// through a `Weak` pointer.
struct Inner {
    /// The transport takes `&self`, so no borrow is held while a request
    /// runs, and a callback that the transport runs may call back into the
    /// client.
    transport: Rc<dyn FtlProtobufTransport>,
    registration_manager: Rc<RefCell<dyn RegistrationManager>>,
    build_info: BuildInfo,
    message_channel: MessageChannel,
    callback_list: CallbackList<(SignalingAddress, ChromotingMessage)>,
    message_tracker: RefCell<MessageTracker>,
}

/// `remoting::FtlMessagingClient`: sends and receives signaling messages through
/// the FTL API.
pub struct FtlMessagingClient {
    inner: Rc<Inner>,
}

impl FtlMessagingClient {
    /// Creates the client. `signaling_tracker` may be `None`, as in the C++.
    /// `registration_manager` must outlive the client.
    pub fn new(
        transport: Box<dyn FtlProtobufTransport>,
        registration_manager: Rc<RefCell<dyn RegistrationManager>>,
        build_info: BuildInfo,
        signaling_tracker: Option<Rc<RefCell<dyn SignalingTracker>>>,
        task_queue: TaskQueue,
    ) -> Self {
        let inner = Rc::new_cyclic(|weak: &Weak<Inner>| {
            let opener_weak = weak.clone();
            let stream_opener: StreamOpener =
                Rc::new(move |on_ready, on_incoming_msg, on_channel_closed| {
                    match opener_weak.upgrade() {
                        Some(inner) => inner.open_receive_messages_stream(
                            on_ready,
                            on_incoming_msg,
                            on_channel_closed,
                        ),
                        None => Box::new(ScopedProtobufHttpRequest::new(Box::new(|| {}))),
                    }
                });
            let message_weak = weak.clone();
            let on_incoming_msg: Rc<dyn Fn(&InboxMessage)> = Rc::new(move |message| {
                if let Some(inner) = message_weak.upgrade() {
                    inner.on_message_received(message);
                }
            });
            let mut channel_strategy = FtlMessageChannelStrategy::new();
            channel_strategy.initialize(stream_opener, on_incoming_msg);
            let message_channel = MessageChannel::new(
                Box::new(channel_strategy) as Box<dyn MessageChannelStrategy>,
                signaling_tracker,
                task_queue.clone(),
            );
            Inner {
                transport: Rc::from(transport),
                registration_manager,
                build_info,
                message_channel,
                callback_list: CallbackList::default(),
                message_tracker: RefCell::new(MessageTracker::new(task_queue)),
            }
        });
        Self { inner }
    }

    /// The C++ constructor `FtlMessagingClient(OAuthTokenGetter*,
    /// SharedURLLoaderFactory, RegistrationManager*, SignalingTracker*)`. The
    /// factory builds the transport from the token getter and the URL loader
    /// factory. `build_info` and `task_queue` are the extra arguments of
    /// [`FtlMessagingClient::new`].
    pub fn from_token_getter<F: FtlProtobufTransportFactory>(
        factory: &F,
        token_getter: F::TokenGetter,
        url_loader_factory: F::UrlLoaderFactory,
        registration_manager: Rc<RefCell<dyn RegistrationManager>>,
        signaling_tracker: Option<Rc<RefCell<dyn SignalingTracker>>>,
        build_info: BuildInfo,
        task_queue: TaskQueue,
    ) -> Self {
        let transport = factory.create_transport(token_getter, url_loader_factory);
        Self::new(
            transport,
            registration_manager,
            build_info,
            signaling_tracker,
            task_queue,
        )
    }

    /// `RegisterMessageCallback`. Dropping the subscription unregisters the
    /// callback.
    pub fn register_message_callback(
        &self,
        callback: impl Fn(&SignalingAddress, &ChromotingMessage) + 'static,
    ) -> Subscription {
        self.inner
            .callback_list
            .add(move |pair: &(SignalingAddress, ChromotingMessage)| callback(&pair.0, &pair.1))
    }

    /// `SendMessage` with retries disabled.
    pub fn send_message(
        &self,
        destination_address: &SignalingAddress,
        message: ChromotingMessage,
        on_done: DoneCallback,
    ) {
        self.send_message_with_retry_policy(destination_address, message, on_done, None);
    }

    /// `SendMessage`. If `retry_policy` is `Some`, it controls the retries.
    pub fn send_message_with_retry_policy(
        &self,
        destination_address: &SignalingAddress,
        message: ChromotingMessage,
        on_done: DoneCallback,
        retry_policy: Option<Rc<RetryPolicy>>,
    ) {
        // `LOG(DFATAL)` in C++: the address has no FTL information.
        let Some((user_email, registration_id)) = destination_address.get_ftl_info() else {
            return;
        };
        let auth_token = self
            .inner
            .registration_manager
            .borrow()
            .get_ftl_auth_token();
        let inbox_message = InboxMessage {
            message_id: generate_random_v4_uuid(),
            message_type: InboxMessage_MessageType::CHROMOTING_MESSAGE,
            message_class: InboxMessage_MessageClass::STATUS,
            message: message.encode(),
            ..Default::default()
        };
        let mut dest_registration_ids = Vec::new();
        if !registration_id.is_empty() {
            dest_registration_ids.push(registration_id.into_bytes());
        }
        let request = InboxSendRequest {
            header: Some(create_request_header(
                auth_token.as_bytes(),
                &self.inner.build_info,
            )),
            time_to_live: K_INBOX_MESSAGE_TTL.in_micros(),
            dest_id: Some(create_id_from_string(&user_email)),
            message: Some(inbox_message),
            dest_registration_ids,
            ..Default::default()
        };
        let config = make_config(
            K_SEND_MESSAGE_TRAFFIC_ANNOTATION,
            K_SEND_MESSAGE_PATH,
            Box::new(request),
            retry_policy,
        );
        self.inner.transport.send_message(config, on_done);
    }

    /// `StartReceivingMessages`. `on_ready` runs when the stream starts, and
    /// `on_closed` when it closes.
    pub fn start_receiving_messages(&self, on_ready: Box<dyn FnOnce()>, on_closed: DoneCallback) {
        self.inner
            .message_channel
            .start_receiving_messages(on_ready, on_closed);
    }

    /// `StopReceivingMessages`. The `on_closed` callback is dropped silently.
    pub fn stop_receiving_messages(&self) {
        self.inner.message_channel.stop_receiving_messages();
    }

    /// `IsReceivingMessages`.
    pub fn is_receiving_messages(&self) -> bool {
        self.inner.message_channel.is_receiving_messages()
    }
}

impl Inner {
    /// `OpenReceiveMessagesStream`.
    fn open_receive_messages_stream(
        &self,
        on_channel_ready: Box<dyn FnOnce()>,
        on_incoming_msg: MessageReceivedCallback,
        on_channel_closed: ChannelClosedCallback,
    ) -> Box<ScopedProtobufHttpRequest> {
        let auth_token = self.registration_manager.borrow().get_ftl_auth_token();
        let request = ReceiveMessagesRequest {
            header: Some(create_request_header(
                auth_token.as_bytes(),
                &self.build_info,
            )),
            ..Default::default()
        };
        let config = make_config(
            K_RECEIVE_MESSAGES_TRAFFIC_ANNOTATION,
            K_RECEIVE_MESSAGES_PATH,
            Box::new(request),
            None,
        );
        self.transport.open_receive_messages_stream(
            config,
            on_channel_ready,
            on_incoming_msg,
            on_channel_closed,
        )
    }

    /// `BatchAckMessages`.
    fn batch_ack_messages(&self, request: BatchAckMessagesRequest, on_done: DoneCallback) {
        // DCHECK_LE: BatchAckMessages takes at most 10 acks per call.
        debug_assert!(request.message_ids.len() <= K_MAX_ACKS_PER_CALL);
        let config = make_config(
            K_ACK_MESSAGES_TRAFFIC_ANNOTATION,
            K_BATCH_ACK_MESSAGES_PATH,
            Box::new(request),
            Some(get_simple_retry_policy()),
        );
        self.transport.batch_ack_messages(config, on_done);
    }

    /// `RunMessageCallbacks`.
    fn run_message_callbacks(&self, message: &InboxMessage) {
        let already_tracked = self
            .message_tracker
            .borrow()
            .is_id_tracked(&message.message_id);
        if already_tracked {
            // LOG(WARNING): duplicated message ID.
            return;
        }
        self.message_tracker
            .borrow_mut()
            .track_id(&message.message_id);

        let is_system = message.sender_id().r#type == IdType_Type::SYSTEM;
        if message.sender_registration_id.is_empty() && !is_system {
            // LOG(WARNING): peer message with no sender registration ID.
            return;
        }

        if message.message_type != InboxMessage_MessageType::CHROMOTING_MESSAGE {
            // LOG(WARNING): unknown message type.
            return;
        }
        let sender_id = message.sender_id().id.clone();

        if message.message.len() > MAX_STANZA_SIZE {
            // LOG(ERROR): the message is too long.
            return;
        }
        let mut chromoting_message = ChromotingMessage::default();
        // `ParseFromString` ignores the result, so a partly parsed message is used.
        let _ = chromoting_message.merge_partial(&message.message);

        if chromoting_message.has_xmpp() && xml_contains_dtd(chromoting_message.xmpp().stanza()) {
            // LOG(ERROR): XMPP message with a DTD.
            return;
        }

        let sender_address = if is_system {
            SignalingAddress::create_ftl_system_address(&sender_id)
        } else {
            let Ok(registration_id) = std::str::from_utf8(&message.sender_registration_id) else {
                return;
            };
            SignalingAddress::create_ftl_signaling_address(&sender_id, registration_id)
        };
        self.callback_list
            .notify(&(sender_address, chromoting_message));
    }

    /// `OnMessageReceived`: runs the callbacks, then acknowledges the message.
    fn on_message_received(&self, message: &InboxMessage) {
        self.run_message_callbacks(message);
        let auth_token = self.registration_manager.borrow().get_ftl_auth_token();
        let request = BatchAckMessagesRequest {
            header: Some(create_request_header(
                auth_token.as_bytes(),
                &self.build_info,
            )),
            message_ids: vec![message.message_id.clone()],
            ..Default::default()
        };
        // `base::DoNothing()` in C++.
        self.batch_ack_messages(request, Box::new(|_status: &HttpStatus| {}));
    }
}

/// `ExecuteRequest`'s config part: the annotation, the path, the body, the
/// certificate flag and the retry policy.
fn make_config(
    tag: NetworkTrafficAnnotationTag,
    path: &str,
    request: Box<dyn MessageLite>,
    retry_policy: Option<Rc<RetryPolicy>>,
) -> Box<ProtobufHttpRequestConfig> {
    let mut config = ProtobufHttpRequestConfig::new(tag);
    config.request_message = Some(request);
    config.path = path.to_string();
    // Debug builds default to sandbox endpoints which require client
    // certificate authentication (mTLS) at the edge.
    config.provide_certificate = cfg!(debug_assertions);
    if let Some(policy) = retry_policy {
        config.retry_policy = Some(policy);
    }
    Box::new(config)
}

/// `base::Uuid::GenerateRandomV4().AsLowercaseString()`.
fn generate_random_v4_uuid() -> String {
    let token = UnguessableToken::create(&SystemRandom).token();
    let mut bytes = [0u8; 16];
    bytes[..8].copy_from_slice(&token.high.to_be_bytes());
    bytes[8..].copy_from_slice(&token.low.to_be_bytes());
    // Version 4, and the RFC 4122 variant.
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

#[cfg(test)]
mod tests;
