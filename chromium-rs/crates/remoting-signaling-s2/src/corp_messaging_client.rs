// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/signaling/corp_messaging_client.{h,cc}`.
//!
//! [`CorpMessagingClient`] sends peer messages with a unary request, and
//! receives them on a server stream. The C++ class owns a `ProtobufHttpClient`.
//! The HTTP calls are the [`CorpHttpTransport`] trait here, which the caller
//! supplies. A transport sends the request and runs the callbacks it is given,
//! later and on its own queue.
//!
//! The request and response messages are the stubs of
//! `remoting/proto/internal_stubs.cc`, which the source tree builds without
//! `REMOTING_INTERNAL`. Those stubs have no fields, so a request has an empty
//! body, and the paths are the stub paths.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::observers::{CallbackList, Subscription};
use chromium_base::task::TaskQueue;
use chromium_base::token::{Random, SystemRandom};
use net_log_s1::network_traffic_annotation::{
    define_network_traffic_annotation, NetworkTrafficAnnotationTag, StringLiteralToHash,
};
use remoting_base_s1::http_status::HttpStatus;
use remoting_base_s1::protobuf_http_request_config::{MessageLite, ProtobufHttpRequestConfig};
use remoting_base_s4::internal_headers::get_remoting_corp_api_key;
use remoting_base_s6::environment_details::{
    get_build_version, get_operating_system_name, get_operating_system_version,
};
use remoting_protocol_s3::messaging_service::{
    HostOpenChannelRequestStruct, HostSendMessageRequestStruct, MachineInfo, PeerMessageStruct,
    PeerPayload,
};
use remoting_protocol_s3::scoped_protobuf_http_request::ScopedProtobufHttpRequest;
use remoting_protocol_s3::service_common::OperatingSystemInfoStruct;
use remoting_protocol_s6::message_channel::MessageChannel;
use remoting_protocol_s7::corp_message_channel_strategy::{
    CorpMessageChannelStrategy, MessageReceivedCallback, SignalingAddressChangedCallback,
    StreamOpener,
};
use remoting_signaling_4::signaling_address::{Channel, SignalingAddress};

#[cfg(test)]
mod tests;

/// `CorpMessagingClient::MessageCallback`: gets the sender and the message of
/// each message that the stream receives.
pub type MessageCallback = Rc<dyn Fn(&SignalingAddress, &PeerMessageStruct)>;

/// `CorpMessagingClient::DoneCallback`: gets the status of a request or of a
/// stream.
pub type DoneCallback = Box<dyn FnOnce(&HttpStatus)>;

/// The path of `SendHostMessage` in the stub build.
/// `internal::GetHostSendMessagePath()`.
pub fn get_host_send_message_path() -> &'static str {
    "/fake/for_testing/send_host_message"
}

/// The path of `OpenChannel` in the stub build.
/// `internal::GetHostOpenChannelPath()`.
pub fn get_host_open_channel_path() -> &'static str {
    "/fake/for_testing/receive_client_messages"
}

/// The body of a request in the stub build. The stub messages have no fields,
/// so the body is empty. `internal::GetHostSendMessageRequest()` and
/// `internal::GetHostOpenChannelRequest()` return such messages.
#[derive(Clone, Copy, Debug, Default)]
struct StubRequestMessage;

impl MessageLite for StubRequestMessage {
    fn serialize_as_string(&self) -> Vec<u8> {
        Vec::new()
    }
}

/// `internal::GetHostSendMessageRequest(request)`: in the stub build the
/// message has no fields.
fn get_host_send_message_request(_request: &HostSendMessageRequestStruct) -> Box<dyn MessageLite> {
    Box::new(StubRequestMessage)
}

/// `internal::GetHostOpenChannelRequest(request)`: in the stub build the
/// message has no fields.
fn get_host_open_channel_request(_request: &HostOpenChannelRequestStruct) -> Box<dyn MessageLite> {
    Box::new(StubRequestMessage)
}

/// The network traffic annotation of `kSendMessageTrafficAnnotation`.
fn send_message_traffic_annotation() -> NetworkTrafficAnnotationTag {
    define_network_traffic_annotation(
        StringLiteralToHash::new("corp_messaging_client_send_host_message"),
        "",
    )
}

/// The network traffic annotation of `kReceiveMessagesTrafficAnnotation`.
fn receive_messages_traffic_annotation() -> NetworkTrafficAnnotationTag {
    define_network_traffic_annotation(
        StringLiteralToHash::new("corp_messaging_client_receive_client_messages"),
        "",
    )
}

/// The calls that [`CorpMessagingClient`] makes on the HTTP client of the C++
/// class (`ProtobufHttpClient::ExecuteRequest`).
///
/// A transport must not run a callback while the caller still holds it. The
/// callbacks run later, on the transport's queue, as the C++ client posts them.
pub trait CorpHttpTransport {
    /// Sends a unary request built from `config`. `on_done` gets the status of
    /// the response, once.
    fn execute_request(&mut self, config: Box<ProtobufHttpRequestConfig>, on_done: DoneCallback);

    /// Opens the stream built from `config`. `on_ready` runs once the stream
    /// starts, `on_message` runs for each message, and `on_closed` runs once
    /// when the stream fails to start or closes. Dropping the returned request
    /// cancels the stream.
    fn open_stream(
        &mut self,
        config: Box<ProtobufHttpRequestConfig>,
        on_ready: Box<dyn FnOnce()>,
        on_message: MessageReceivedCallback,
        on_closed: DoneCallback,
    ) -> Box<ScopedProtobufHttpRequest>;
}

/// The machine details that `OpenReceiveMessagesStream` sends, as the
/// `environment_details` helpers give them.
///
/// `version` is the build version, and `linux_distro` is the result of
/// `base::GetLinuxDistro()`. Both come from the build or from the system, which
/// this crate does not read.
pub fn machine_info(version: &str, is_chromeos: bool, linux_distro: &str) -> MachineInfo {
    MachineInfo {
        version: get_build_version(version),
        operating_system_info: OperatingSystemInfoStruct {
            name: get_operating_system_name(is_chromeos),
            version: get_operating_system_version(linux_distro),
        },
    }
}

/// Makes a lowercase UUID version 4 string, as `Uuid::GenerateRandomV4()
/// .AsLowercaseString()` does.
fn generate_random_v4_uuid(random: &dyn Random) -> String {
    let mut bytes = [0u8; 16];
    bytes[..8].copy_from_slice(&random.next_u64().to_be_bytes());
    bytes[8..].copy_from_slice(&random.next_u64().to_be_bytes());
    // The version is 4 and the variant is the RFC 4122 one.
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let mut text = String::with_capacity(36);
    for (index, byte) in bytes.iter().enumerate() {
        if matches!(index, 4 | 6 | 8 | 10) {
            text.push('-');
        }
        text.push_str(&format!("{byte:02x}"));
    }
    text
}

/// The request of `CorpMessagingClient::SendMessage()` before it is encoded:
/// the destination's authz token, and the message with a new message id.
///
/// The C++ logs a warning when the message already has an id, and then
/// replaces it. This function does the same, without the log line.
pub fn build_send_message_request(
    destination_address: &SignalingAddress,
    mut message: PeerMessageStruct,
    random: &dyn Random,
) -> HostSendMessageRequestStruct {
    assert_eq!(
        destination_address.channel(),
        Channel::Corp,
        "SendMessage needs a corp address"
    );
    let messaging_authz_token = destination_address.id().to_string();
    message.message_id = generate_random_v4_uuid(random);
    HostSendMessageRequestStruct {
        messaging_authz_token,
        peer_message: message,
    }
}

/// The request of `OpenReceiveMessagesStream()` before it is encoded.
pub fn build_open_channel_request(
    username: &str,
    public_key: &str,
    machine_info: &MachineInfo,
) -> HostOpenChannelRequestStruct {
    HostOpenChannelRequestStruct {
        username: username.to_string(),
        host_public_key: public_key.to_string(),
        machine_info: machine_info.clone(),
    }
}

/// The sender address of a message: the authz token of an IQ stanza, or an
/// empty address for any other payload. `OnMessageReceived()` in C++.
fn sender_address_of(message: &PeerMessageStruct) -> SignalingAddress {
    match &message.payload {
        PeerPayload::Iq(iq_stanza) => SignalingAddress::from_id(&iq_stanza.messaging_authz_token),
        PeerPayload::SystemTest(_) => SignalingAddress::default(),
    }
}

/// The calls of the corp messaging client that `CorpSignalStrategy` makes. They
/// are the virtual methods of the C++ class, so a test can use a fake.
pub trait CorpMessagingClientApi {
    /// `RegisterMessageCallback()`.
    fn register_message_callback(&self, callback: MessageCallback) -> Subscription;

    /// `SendMessage()`.
    fn send_message(
        &self,
        destination_address: &SignalingAddress,
        message: PeerMessageStruct,
        on_done: DoneCallback,
    );

    /// `StartReceivingMessages()`.
    fn start_receiving_messages(&self, on_ready: Box<dyn FnOnce()>, on_closed: DoneCallback);

    /// `StopReceivingMessages()`.
    fn stop_receiving_messages(&self);

    /// `IsReceivingMessages()`.
    fn is_receiving_messages(&self) -> bool;
}

impl CorpMessagingClientApi for CorpMessagingClient {
    fn register_message_callback(&self, callback: MessageCallback) -> Subscription {
        CorpMessagingClient::register_message_callback(self, callback)
    }

    fn send_message(
        &self,
        destination_address: &SignalingAddress,
        message: PeerMessageStruct,
        on_done: DoneCallback,
    ) {
        CorpMessagingClient::send_message(self, destination_address, message, on_done);
    }

    fn start_receiving_messages(&self, on_ready: Box<dyn FnOnce()>, on_closed: DoneCallback) {
        CorpMessagingClient::start_receiving_messages(self, on_ready, on_closed);
    }

    fn stop_receiving_messages(&self) {
        CorpMessagingClient::stop_receiving_messages(self);
    }

    fn is_receiving_messages(&self) -> bool {
        CorpMessagingClient::is_receiving_messages(self)
    }
}

/// `CorpMessagingClient`: sends and receives messages with the corp messaging
/// API.
pub struct CorpMessagingClient {
    // Fields are dropped in this order, as the C++ members are destroyed in
    // reverse declaration order: the callback list, the channel, then the client.
    message_callback_list: Rc<CallbackList<(SignalingAddress, PeerMessageStruct)>>,
    message_channel: MessageChannel,
    transport: Rc<RefCell<dyn CorpHttpTransport>>,
}

impl CorpMessagingClient {
    /// `CorpMessagingClient(username, public_key, url_loader_factory,
    /// on_signaling_address_changed)`. The C++ builds a `ProtobufHttpClient`
    /// here, and that is the `transport` in this port.
    ///
    /// `queue` is the sequence of the message channel. The C++ takes it from
    /// the current sequence.
    pub fn new(
        username: &str,
        public_key: &str,
        transport: Rc<RefCell<dyn CorpHttpTransport>>,
        machine_info: MachineInfo,
        on_signaling_address_changed: SignalingAddressChangedCallback,
        queue: TaskQueue,
    ) -> Self {
        let message_callback_list: Rc<CallbackList<(SignalingAddress, PeerMessageStruct)>> =
            Rc::new(CallbackList::default());
        let mut channel_strategy = CorpMessageChannelStrategy::new();
        let stream_opener = open_stream_opener(
            Rc::clone(&transport),
            username.to_string(),
            public_key.to_string(),
            machine_info,
        );
        // The callbacks hold a `Weak`, so the strategy does not keep this
        // client alive.
        let weak_list: Weak<CallbackList<(SignalingAddress, PeerMessageStruct)>> =
            Rc::downgrade(&message_callback_list);
        let on_message: Rc<dyn Fn(&PeerMessageStruct)> =
            Rc::new(move |message: &PeerMessageStruct| {
                if let Some(list) = weak_list.upgrade() {
                    notify_message_received(&list, message);
                }
            });
        channel_strategy.initialize(stream_opener, on_message, on_signaling_address_changed);
        let message_channel = MessageChannel::new(Box::new(channel_strategy), None, queue);
        Self {
            message_callback_list,
            message_channel,
            transport,
        }
    }

    /// `RegisterMessageCallback()`: the callback runs for each message received.
    /// Dropping the subscription unregisters it. The subscription must be
    /// dropped before this client is dropped.
    pub fn register_message_callback(&self, callback: MessageCallback) -> Subscription {
        self.message_callback_list
            .add(move |pair: &(SignalingAddress, PeerMessageStruct)| callback(&pair.0, &pair.1))
    }

    /// `SendMessage()`: sends `message` to `destination_address` and then runs
    /// `on_done` with the result.
    pub fn send_message(
        &self,
        destination_address: &SignalingAddress,
        message: PeerMessageStruct,
        on_done: DoneCallback,
    ) {
        let random = SystemRandom;
        let request = build_send_message_request(destination_address, message, &random);
        // SendHostMessage is not idempotent, so a retry could send a message twice.
        self.execute_request(
            send_message_traffic_annotation(),
            get_host_send_message_path(),
            false,
            get_host_send_message_request(&request),
            Box::new(move |status: &HttpStatus| on_send_message_response(on_done, status)),
        );
    }

    /// `StartReceivingMessages()`: `on_ready` runs when the stream starts, and
    /// `on_closed` when it fails to start or closes.
    pub fn start_receiving_messages(&self, on_ready: Box<dyn FnOnce()>, on_closed: DoneCallback) {
        self.message_channel
            .start_receiving_messages(on_ready, on_closed);
    }

    /// `StopReceivingMessages()`. The `on_closed` callback is dropped without
    /// running.
    pub fn stop_receiving_messages(&self) {
        self.message_channel.stop_receiving_messages();
    }

    /// `IsReceivingMessages()`: true while the stream is open.
    pub fn is_receiving_messages(&self) -> bool {
        self.message_channel.is_receiving_messages()
    }

    /// `ExecuteRequest()`: sends a unary request with the client's credentials
    /// settings. Retries are used only when `enable_retries` is set.
    fn execute_request(
        &self,
        traffic_annotation: NetworkTrafficAnnotationTag,
        path: &str,
        enable_retries: bool,
        request: Box<dyn MessageLite>,
        on_done: DoneCallback,
    ) {
        let mut config = Box::new(ProtobufHttpRequestConfig::new(traffic_annotation));
        config.request_message = Some(request);
        config.path = path.to_string();
        if enable_retries {
            config.use_simple_retry_policy();
        }
        config.authenticated = false;
        config.api_key = get_remoting_corp_api_key();
        config.provide_certificate = true;
        self.transport.borrow_mut().execute_request(config, on_done);
    }
}

/// `OnSendMessageResponse()`: the response of `SendMessage` is not used, so the
/// caller only gets the status.
fn on_send_message_response(on_done: DoneCallback, status: &HttpStatus) {
    on_done(status);
}

/// Runs the registered callbacks for `message`. The sender is computed first, as
/// `OnMessageReceived()` does.
fn notify_message_received(
    list: &CallbackList<(SignalingAddress, PeerMessageStruct)>,
    message: &PeerMessageStruct,
) {
    let pair = (sender_address_of(message), message.clone());
    list.notify(&pair);
}

/// `OpenReceiveMessagesStream()`, as the stream opener of the channel strategy.
fn open_stream_opener(
    transport: Rc<RefCell<dyn CorpHttpTransport>>,
    username: String,
    public_key: String,
    machine_info: MachineInfo,
) -> StreamOpener {
    Rc::new(
        move |on_channel_ready: Box<dyn FnOnce()>,
              on_message: MessageReceivedCallback,
              on_channel_closed: DoneCallback| {
            let request = build_open_channel_request(&username, &public_key, &machine_info);
            let mut config = Box::new(ProtobufHttpRequestConfig::new(
                receive_messages_traffic_annotation(),
            ));
            config.request_message = Some(get_host_open_channel_request(&request));
            config.path = get_host_open_channel_path().to_string();
            config.authenticated = false;
            config.api_key = get_remoting_corp_api_key();
            config.provide_certificate = true;
            transport.borrow_mut().open_stream(
                config,
                on_channel_ready,
                on_message,
                on_channel_closed,
            )
        },
    )
}
