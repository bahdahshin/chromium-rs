// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/babelorca/transcript_sender_impl.{h,cc}`:
//! sends the transcription updates as Tachyon messages to the group of a session.
//!
//! The C++ runs the request body on the thread pool and replies on the
//! sequence. Here the body is built at once, and the send is posted to
//! `queue`, which is the sequence of the sender.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromeos_ash_s10::boca_interfaces::TranscriptSender;
use chromeos_ash_s12::tachyon_response::TachyonResponse;
use chromeos_ash_s2::request_data_wrapper::RequestDataWrapper;
use chromeos_ash_s2::tachyon_constants::{SEND_MESSAGE_URL, TACHYON_APP_NAME};
use chromeos_ash_s2::tachyon_request_data_provider::TachyonRequestDataProvider;
use chromeos_ash_s6::tachyon_utils::get_request_header_template;
use chromium_base::task::TaskQueue;
use chromium_base::time::Time;
use chromium_base::token::Random;
use chromium_proto::chromeos::ash::components::boca::babelorca::proto::babel_orca_message::{
    BabelOrcaMessage, TranscriptPart,
};
use chromium_proto::chromeos::ash::components::boca::babelorca::proto::tachyon::{
    InboxMessage, InboxMessage_MessageClass, InboxMessage_MessageType, InboxSendRequest,
};
use chromium_proto::chromeos::ash::components::boca::babelorca::proto::tachyon_common::Id;
use chromium_proto::chromeos::ash::components::boca::babelorca::proto::tachyon_enums::{
    IdType_Type, MessageFanout_SenderDevice,
};
use chromium_proto::wire::Message;
use net_log_s1::network_traffic_annotation::{
    define_network_traffic_annotation, NetworkTrafficAnnotationTag, StringLiteralToHash,
};

use crate::tachyon_registrar::SharedAuthedClient;

/// `kTrafficAnnotation`.
pub const TRAFFIC_ANNOTATION: NetworkTrafficAnnotationTag = define_network_traffic_annotation(
    StringLiteralToHash::new("ash_babelorca_transcript_sender_impl"),
    r#"
        semantics {
          sender: "School Tools"
          description: "Sends user speech captions to School Tool session "
                        "members."
          trigger: "User enables sending speech captions during a School Tools "
                    "session."
          data: "User email for sender verification, user speech captions and "
                "oauth token for using the instant messaging service."
          user_data {
            type: ACCESS_TOKEN
            type: EMAIL
            type: USER_CONTENT
          }
          destination: GOOGLE_OWNED_SERVICE
          internal {
            contacts {
              email: "cros-edu-eng@google.com"
            }
          }
          last_reviewed: "2024-10-17"
        }
        policy {
          cookies_allowed: NO
          setting: "This request cannot be stopped in settings, but will not "
                    "be sent if the user does not enable sending captions in "
                    "School Tools session."
          policy_exception_justification: "Not implemented."
        })"#,
);

/// The speech recognition result that is sent. It is `media::SpeechRecognitionResult`
/// in C++, which is in no crate of this port.
pub trait SpeechRecognitionTranscript {
    /// `transcription`: the text of the result.
    fn transcription(&self) -> &str;
    /// `is_final`.
    fn is_final(&self) -> bool;
}

/// `TranscriptSenderImpl::Options`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    /// The most characters of one message.
    pub max_allowed_char: usize,
    /// The number of failed sends after which the sender gives up.
    pub max_errors_num: usize,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            max_allowed_char: 200,
            max_errors_num: 5,
        }
    }
}

/// `GetTranscriptPartIndex()`: the byte index where the text that is new
/// compared with `current_text` starts, moved back so that the message has
/// `max_allowed_char` characters of text when it can.
pub fn get_transcript_part_index(
    current_text: &[u8],
    new_text: &[u8],
    max_allowed_char: usize,
) -> i32 {
    let len = new_text.len().min(current_text.len());
    let mut diff_index = 0;
    while diff_index < len && new_text[diff_index] == current_text[diff_index] {
        diff_index += 1;
    }
    let diff_len = new_text.len() - diff_index;
    if diff_len < max_allowed_char {
        // The C++ subtracts in unsigned arithmetic and then keeps the value
        // only if it is not negative, which is the same as saturating.
        diff_index = diff_index.saturating_sub(max_allowed_char - diff_len);
    }
    // The C++ value is an `int`. A text this long cannot be reached here.
    i32::try_from(diff_index).unwrap_or(i32::MAX)
}

/// `CreateRequestString()`: the serialized request that carries `message`.
/// The message id is random, from `random`.
fn create_request_string(
    message: &BabelOrcaMessage,
    tachyon_token: &str,
    group_id: &str,
    sender_email: &str,
    random: &dyn Random,
) -> Vec<u8> {
    let receiver_id = Id {
        id: group_id.to_owned(),
        app: TACHYON_APP_NAME.to_owned(),
        r#type: IdType_Type::GROUP_ID,
        unknown_fields: Vec::new(),
    };
    let mut header = get_request_header_template();
    header.auth_token_payload = tachyon_token.as_bytes().to_vec();
    let inbox_message = InboxMessage {
        message_id: random_uuid_v4(random),
        message: message.encode(),
        receiver_id: Some(receiver_id.clone()),
        sender_id: Some(Id {
            id: sender_email.to_owned(),
            r#type: IdType_Type::EMAIL,
            app: TACHYON_APP_NAME.to_owned(),
            unknown_fields: Vec::new(),
        }),
        message_type: InboxMessage_MessageType::GROUP,
        message_class: InboxMessage_MessageClass::EPHEMERAL,
        ..Default::default()
    };
    let send_request = InboxSendRequest {
        header: Some(header),
        dest_id: Some(receiver_id),
        message: Some(inbox_message),
        fanout_sender: MessageFanout_SenderDevice::OTHER_SENDER_DEVICES,
        ..Default::default()
    };
    send_request.encode()
}

/// `base::Uuid::GenerateRandomV4().AsLowercaseString()`: 16 random bytes with
/// the version and variant bits set, in the 8-4-4-4-12 form.
fn random_uuid_v4(random: &dyn Random) -> String {
    let mut bytes = [0u8; 16];
    bytes[..8].copy_from_slice(&random.next_u64().to_le_bytes());
    bytes[8..].copy_from_slice(&random.next_u64().to_le_bytes());
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

/// The state that the sender changes. It is kept apart from the rest so that the
/// callbacks can reach it through a `Weak`.
#[derive(Default)]
struct State {
    message_order: i32,
    current_transcript_index: i32,
    current_transcript_text: String,
    previous_language: String,
    previous_transcript_text: String,
    errors_num: usize,
    failed: bool,
    failure_cb: Option<Box<dyn FnOnce()>>,
}

/// What the sender shares with its callbacks.
struct Shared {
    authed_client: SharedAuthedClient,
    max_errors_num: usize,
    state: RefCell<State>,
}

/// `ash::babelorca::TranscriptSenderImpl`.
pub struct TranscriptSenderImpl {
    shared: Rc<Shared>,
    request_data_provider: Rc<dyn TachyonRequestDataProvider>,
    init_timestamp_ms: i64,
    options: Options,
    queue: TaskQueue,
    random: Rc<dyn Random>,
}

impl TranscriptSenderImpl {
    /// `TranscriptSenderImpl(...)`. `failure_cb` runs once, when the sender gives
    /// up. `random` makes the message ids.
    pub fn new(
        authed_client: SharedAuthedClient,
        request_data_provider: Rc<dyn TachyonRequestDataProvider>,
        init_timestamp: Time,
        options: Options,
        failure_cb: Box<dyn FnOnce()>,
        queue: TaskQueue,
        random: Rc<dyn Random>,
    ) -> Self {
        let init_timestamp_ms = (init_timestamp - Time::UNIX_EPOCH).in_millis();
        Self {
            shared: Rc::new(Shared {
                authed_client,
                max_errors_num: options.max_errors_num,
                state: RefCell::new(State {
                    failure_cb: Some(failure_cb),
                    ..State::default()
                }),
            }),
            request_data_provider,
            init_timestamp_ms,
            options,
            queue,
            random,
        }
    }

    /// `GenerateMessage()`: the message for the part of `transcript` after
    /// `part_index`, with the previous final transcript when there is room.
    fn generate_message<R: SpeechRecognitionTranscript + ?Sized>(
        &self,
        transcript: &R,
        part_index: i32,
        language: &str,
        session_id: &str,
    ) -> BabelOrcaMessage {
        let mut state = self.shared.state.borrow_mut();
        let mut message = BabelOrcaMessage {
            session_id: session_id.to_owned(),
            init_timestamp_ms: self.init_timestamp_ms,
            order: i64::from(state.message_order),
            ..Default::default()
        };
        state.message_order += 1;
        let bytes = transcript.transcription().as_bytes();
        let start = usize::try_from(part_index).unwrap_or(0).min(bytes.len());
        let current_text_part = bytes_to_text(&bytes[start..]);
        let current_text_part_len = bytes.len() - start;
        message.current_transcript = Some(TranscriptPart {
            transcript_id: i64::from(state.current_transcript_index),
            text_index: i64::from(part_index),
            text: current_text_part,
            is_final: transcript.is_final(),
            language: language.to_owned(),
            unknown_fields: Vec::new(),
        });
        // Set the previous transcript if the message did not reach
        // `max_allowed_char`.
        if current_text_part_len < self.options.max_allowed_char
            && !state.previous_transcript_text.is_empty()
        {
            let max_prev_len = self.options.max_allowed_char - current_text_part_len;
            let previous = state.previous_transcript_text.as_bytes();
            let prev_index = if previous.len() < max_prev_len {
                0
            } else {
                previous.len() - max_prev_len
            };
            message.previous_transcript = Some(TranscriptPart {
                transcript_id: i64::from(state.current_transcript_index) - 1,
                text_index: i64::try_from(prev_index).unwrap_or(i64::MAX),
                text: bytes_to_text(&previous[prev_index..]),
                is_final: true,
                language: state.previous_language.clone(),
                unknown_fields: Vec::new(),
            });
        }
        message
    }

    /// `UpdateTranscripts()`. Called after the message is generated.
    fn update_transcripts<R: SpeechRecognitionTranscript + ?Sized>(
        &self,
        transcript: &R,
        language: &str,
    ) {
        let mut state = self.shared.state.borrow_mut();
        if !transcript.is_final() {
            state.current_transcript_text = transcript.transcription().to_owned();
            return;
        }
        state.current_transcript_index += 1;
        state.previous_language = language.to_owned();
        state.previous_transcript_text = transcript.transcription().to_owned();
        state.current_transcript_text.clear();
    }
}

/// `std::string` text of a transcript part. The proto field is a string, so
/// bytes that are not UTF-8 are replaced by U+FFFD.
fn bytes_to_text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

impl<R: SpeechRecognitionTranscript + ?Sized> TranscriptSender<R> for TranscriptSenderImpl {
    /// `SendTranscriptionUpdate()`. Rejects the update only when the maximum
    /// number of errors was reached, or when the session data is missing.
    fn send_transcription_update(&self, transcript: &R, language: &str) {
        if self.shared.state.borrow().failed {
            return;
        }
        let provider = &self.request_data_provider;
        let (Some(session_id), Some(sender_email), Some(tachyon_token), Some(group_id)) = (
            provider.session_id(),
            provider.sender_email(),
            provider.tachyon_token(),
            provider.group_id(),
        ) else {
            // LOG(ERROR) of which of the values is set.
            let failure_cb = {
                let mut state = self.shared.state.borrow_mut();
                state.failed = true;
                state.failure_cb.take()
            };
            if let Some(failure_cb) = failure_cb {
                failure_cb();
            }
            return;
        };
        let part_index = {
            let state = self.shared.state.borrow();
            get_transcript_part_index(
                state.current_transcript_text.as_bytes(),
                transcript.transcription().as_bytes(),
                self.options.max_allowed_char,
            )
        };
        let message = self.generate_message(transcript, part_index, language, &session_id);
        let request_string = create_request_string(
            &message,
            &tachyon_token,
            &group_id,
            &sender_email,
            self.random.as_ref(),
        );
        let max_retries = if transcript.is_final() { 1 } else { 0 };
        // The reply of the C++ thread pool: `Send` runs on the sequence, unless
        // the sender is gone.
        let weak: Weak<Shared> = Rc::downgrade(&self.shared);
        self.queue.post(move || {
            if let Some(shared) = weak.upgrade() {
                send(&shared, max_retries, request_string);
            }
        });
        // Should be called after `GenerateMessage`.
        self.update_transcripts(transcript, language);
    }
}

/// `TranscriptSenderImpl::Send()`. An empty request is not sent.
fn send(shared: &Rc<Shared>, max_retries: i32, request_string: Vec<u8>) {
    if request_string.is_empty() {
        // LOG(ERROR) "Send request is empty.".
        return;
    }
    let weak = Rc::downgrade(shared);
    let mut request_data = Box::new(RequestDataWrapper::new(
        TRAFFIC_ANNOTATION,
        SEND_MESSAGE_URL,
        max_retries,
        Box::new(move |response| on_send_response(&weak, response)),
    ));
    request_data.uma_name = Some("SendMessage".to_owned());
    shared
        .authed_client
        .borrow_mut()
        .start_authed_request_string(request_data, request_string);
}

/// `TranscriptSenderImpl::OnSendResponse()`.
fn on_send_response(shared: &Weak<Shared>, response: TachyonResponse) {
    let Some(shared) = shared.upgrade() else {
        return;
    };
    if response.ok() {
        shared.state.borrow_mut().errors_num = 0;
        return;
    }
    // VLOG(1) "Send request failed".
    let failure_cb = {
        let mut state = shared.state.borrow_mut();
        state.errors_num += 1;
        if state.errors_num >= shared.max_errors_num && state.failure_cb.is_some() {
            state.failed = true;
            state.failure_cb.take()
        } else {
            None
        }
    };
    if let Some(failure_cb) = failure_cb {
        failure_cb();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromeos_ash_s12::tachyon_response::Status;
    use chromeos_ash_s2::tachyon_authed_client::{MessageLite, TachyonAuthedClient};
    use chromium_base::time::TimeDelta;
    use chromium_base::token::TestRandom;
    use chromium_proto::chromeos::ash::components::boca::babelorca::proto::tachyon::InboxSendRequest as Request;
    use std::cell::{Cell, RefCell};
    use std::collections::VecDeque;

    const LANGUAGE: &str = "en-US";
    const INIT_TIMESTAMP_MS: i64 = 1_724_792_276_909;

    /// `FakeTachyonAuthedClient`: keeps the bodies of the
    /// requests and the response callbacks, in order.
    #[derive(Default)]
    struct FakeAuthedClient {
        requests: Vec<Vec<u8>>,
        pending: VecDeque<Box<dyn FnOnce(TachyonResponse)>>,
    }

    impl TachyonAuthedClient<TachyonResponse> for FakeAuthedClient {
        fn start_authed_request(
            &mut self,
            request_data: Box<RequestDataWrapper<TachyonResponse>>,
            request_proto: Box<dyn MessageLite>,
        ) {
            self.requests.push(request_proto.serialize_as_string());
            self.pending.push_back(request_data.response_cb);
        }

        fn start_authed_request_string(
            &mut self,
            request_data: Box<RequestDataWrapper<TachyonResponse>>,
            request_string: Vec<u8>,
        ) {
            self.requests.push(request_string);
            self.pending.push_back(request_data.response_cb);
        }
    }

    /// `FakeTachyonRequestDataProvider`.
    struct FakeProvider {
        session_id: Option<String>,
        tachyon_token: Option<String>,
        group_id: Option<String>,
        sender_email: Option<String>,
    }

    impl FakeProvider {
        fn full() -> Rc<Self> {
            Rc::new(Self {
                session_id: Some("session-id".to_owned()),
                tachyon_token: Some("tachyon-token".to_owned()),
                group_id: Some("group-id".to_owned()),
                sender_email: Some("sender@email.com".to_owned()),
            })
        }
    }

    impl TachyonRequestDataProvider for FakeProvider {
        fn signin_to_tachyon_and_respond(&mut self, on_response_cb: Box<dyn FnOnce(bool)>) {
            on_response_cb(true);
        }
        fn session_id(&self) -> Option<String> {
            self.session_id.clone()
        }
        fn tachyon_token(&self) -> Option<String> {
            self.tachyon_token.clone()
        }
        fn group_id(&self) -> Option<String> {
            self.group_id.clone()
        }
        fn sender_email(&self) -> Option<String> {
            self.sender_email.clone()
        }
    }

    /// A transcript of the test, standing in for `media::SpeechRecognitionResult`.
    struct Transcript {
        text: String,
        is_final: bool,
    }

    impl SpeechRecognitionTranscript for Transcript {
        fn transcription(&self) -> &str {
            &self.text
        }
        fn is_final(&self) -> bool {
            self.is_final
        }
    }

    fn transcript(text: &str, is_final: bool) -> Transcript {
        Transcript {
            text: text.to_owned(),
            is_final,
        }
    }

    struct Harness {
        client: Rc<RefCell<FakeAuthedClient>>,
        queue: TaskQueue,
        sender: TranscriptSenderImpl,
        failed: Rc<Cell<bool>>,
    }

    fn harness(provider: Rc<FakeProvider>, options: Options) -> Harness {
        let client = Rc::new(RefCell::new(FakeAuthedClient::default()));
        let shared: SharedAuthedClient = client.clone();
        let queue = TaskQueue::default();
        let failed = Rc::new(Cell::new(false));
        let failed_cb = Rc::clone(&failed);
        let sender = TranscriptSenderImpl::new(
            shared,
            provider,
            Time::UNIX_EPOCH + TimeDelta::from_millis(INIT_TIMESTAMP_MS),
            options,
            Box::new(move || failed_cb.set(true)),
            queue.clone(),
            Rc::new(TestRandom(Cell::new(1))),
        );
        Harness {
            client,
            queue,
            sender,
            failed,
        }
    }

    impl Harness {
        /// `WaitForRequest()`: runs the posted sends.
        fn send(&self, text: &str, is_final: bool) {
            self.sender
                .send_transcription_update(&transcript(text, is_final), LANGUAGE);
            self.queue.run_until_idle();
        }

        /// `ExecuteResponseCallback()` for the oldest pending request.
        fn respond(&self, response: TachyonResponse) {
            let cb = self.client.borrow_mut().pending.pop_front();
            if let Some(cb) = cb {
                cb(response);
            }
        }

        fn last_request(&self) -> Request {
            let bytes = self
                .client
                .borrow()
                .requests
                .last()
                .cloned()
                .unwrap_or_default();
            Request::decode(&bytes).unwrap_or_default()
        }

        fn request_at(&self, index: usize) -> Request {
            let bytes = self.client.borrow().requests[index].clone();
            Request::decode(&bytes).unwrap_or_default()
        }
    }

    fn ok_response() -> TachyonResponse {
        TachyonResponse::from_net_result(0, Some(200), Some(Vec::new()))
    }

    fn error_response() -> TachyonResponse {
        TachyonResponse::from_status(Status::HttpError)
    }

    fn message_of(request: &Request) -> BabelOrcaMessage {
        let bytes = request
            .message
            .as_ref()
            .map(|m| m.message.clone())
            .unwrap_or_default();
        BabelOrcaMessage::decode(&bytes).unwrap_or_default()
    }

    fn check_part(
        part: &Option<TranscriptPart>,
        transcript_id: i64,
        text: &str,
        index: i64,
        is_final: bool,
    ) {
        let Some(part) = part else {
            panic!("the transcript part is missing");
        };
        assert_eq!(part.transcript_id, transcript_id);
        assert_eq!(part.text, text);
        assert_eq!(part.text_index, index);
        assert_eq!(part.is_final, is_final);
        assert_eq!(part.language, LANGUAGE);
    }

    #[test]
    fn send_one_message_longer_than_max_allowed() {
        let h = harness(
            FakeProvider::full(),
            Options {
                max_allowed_char: 5,
                ..Options::default()
            },
        );
        h.send("hello transcription", false);
        h.respond(ok_response());
        assert!(!h.failed.get());
        let request = h.last_request();
        let header = request.header.clone().unwrap_or_default();
        assert_eq!(header.auth_token_payload, b"tachyon-token".to_vec());
        let dest = request.dest_id.clone().unwrap_or_default();
        assert_eq!(dest.id, "group-id");
        assert_eq!(dest.r#type, IdType_Type::GROUP_ID);
        assert_eq!(dest.app, TACHYON_APP_NAME);
        assert_eq!(
            request.fanout_sender,
            MessageFanout_SenderDevice::OTHER_SENDER_DEVICES
        );
        let inbox = request.message.clone().unwrap_or_default();
        let sender_id = inbox.sender_id.clone().unwrap_or_default();
        assert_eq!(sender_id.id, "sender@email.com");
        assert_eq!(sender_id.r#type, IdType_Type::EMAIL);
        assert_eq!(sender_id.app, TACHYON_APP_NAME);
        let receiver_id = inbox.receiver_id.clone().unwrap_or_default();
        assert_eq!(receiver_id.id, "group-id");
        assert_eq!(receiver_id.r#type, IdType_Type::GROUP_ID);
        assert_eq!(inbox.message_type, InboxMessage_MessageType::GROUP);
        assert_eq!(inbox.message_class, InboxMessage_MessageClass::EPHEMERAL);
        let message = message_of(&request);
        assert_eq!(message.session_id, "session-id");
        assert_eq!(message.order, 0);
        assert!(message.previous_transcript.is_none());
        check_part(
            &message.current_transcript,
            0,
            "hello transcription",
            0,
            false,
        );
    }

    #[test]
    fn send_new_transcript() {
        let h = harness(
            FakeProvider::full(),
            Options {
                max_allowed_char: 26,
                ..Options::default()
            },
        );
        h.send("hello1 hello2 hello3", true);
        h.respond(ok_response());
        let first = message_of(&h.request_at(0));
        assert_eq!(first.order, 0);
        assert!(first.previous_transcript.is_none());
        check_part(
            &first.current_transcript,
            0,
            "hello1 hello2 hello3",
            0,
            true,
        );
        h.send("hello1 hello2 hello3", false);
        h.respond(ok_response());
        assert!(!h.failed.get());
        let second = message_of(&h.request_at(1));
        assert_eq!(second.order, 1);
        check_part(
            &second.current_transcript,
            1,
            "hello1 hello2 hello3",
            0,
            false,
        );
        check_part(&second.previous_transcript, 0, "hello3", 14, true);
        assert_eq!(first.init_timestamp_ms, INIT_TIMESTAMP_MS);
        assert_eq!(second.init_timestamp_ms, INIT_TIMESTAMP_MS);
    }

    #[test]
    fn reply_with_error_on_max_errors_reached() {
        let h = harness(
            FakeProvider::full(),
            Options {
                max_allowed_char: 26,
                max_errors_num: 2,
            },
        );
        h.send("hello1 hello2 hello3", true);
        h.respond(error_response());
        h.send("hello1 hello2 hello3", false);
        h.respond(error_response());
        assert!(h.failed.get());
    }

    #[test]
    fn reset_error_count_on_success() {
        let h = harness(
            FakeProvider::full(),
            Options {
                max_allowed_char: 26,
                max_errors_num: 2,
            },
        );
        h.send("hello1 hello2 hello3", true);
        h.respond(error_response());
        h.send("hello1 hello2 hello3", false);
        h.respond(ok_response());
        h.send("hello1 hello2 hello3", false);
        h.respond(error_response());
        assert!(!h.failed.get());
    }

    #[test]
    fn inflight_requests_are_handled_on_failure() {
        let h = harness(
            FakeProvider::full(),
            Options {
                max_allowed_char: 26,
                max_errors_num: 2,
            },
        );
        h.send("hello1 hello2 hello3", true);
        h.send("hello1 hello2 hello3", false);
        h.send("hello1 hello2 hello3", false);
        h.respond(error_response());
        assert!(!h.failed.get());
        h.respond(error_response());
        assert!(h.failed.get());
        // The third response comes after the failure and changes nothing.
        h.respond(error_response());
        assert!(h.failed.get());
    }

    #[test]
    fn send_two_messages() {
        let cases = [
            (
                "DiffShorterThanMaxAllowed",
                "hello",
                "hello world",
                7,
                "o world",
                4,
            ),
            (
                "DiffLongerThanMaxAllowed",
                "hello",
                "hello world",
                1,
                " world",
                5,
            ),
        ];
        for (name, first, second, max_allowed_char, expected_text, expected_index) in cases {
            let h = harness(
                FakeProvider::full(),
                Options {
                    max_allowed_char,
                    ..Options::default()
                },
            );
            h.send(first, false);
            h.send(second, true);
            let message = message_of(&h.last_request());
            check_part(
                &message.current_transcript,
                0,
                expected_text,
                expected_index,
                true,
            );
            assert!(message.previous_transcript.is_none(), "{name}");
        }
    }

    #[test]
    fn fail_with_missing_data() {
        let full = FakeProvider::full();
        let cases: [(&str, FakeProvider); 4] = [
            (
                "SessionId",
                FakeProvider {
                    session_id: None,
                    ..unwrap_full(&full)
                },
            ),
            (
                "TachyonToken",
                FakeProvider {
                    tachyon_token: None,
                    ..unwrap_full(&full)
                },
            ),
            (
                "GroupId",
                FakeProvider {
                    group_id: None,
                    ..unwrap_full(&full)
                },
            ),
            (
                "SenderEmail",
                FakeProvider {
                    sender_email: None,
                    ..unwrap_full(&full)
                },
            ),
        ];
        for (name, provider) in cases {
            let h = harness(Rc::new(provider), Options::default());
            h.send("hello transcription", false);
            assert!(h.failed.get(), "{name}");
            assert!(h.client.borrow().requests.is_empty(), "{name}");
        }
    }

    fn unwrap_full(full: &Rc<FakeProvider>) -> FakeProvider {
        FakeProvider {
            session_id: full.session_id.clone(),
            tachyon_token: full.tachyon_token.clone(),
            group_id: full.group_id.clone(),
            sender_email: full.sender_email.clone(),
        }
    }

    #[test]
    fn get_transcript_part_index_cases() {
        assert_eq!(get_transcript_part_index(b"", b"hello", 5), 0);
        assert_eq!(get_transcript_part_index(b"hello", b"hello world", 7), 4);
        assert_eq!(get_transcript_part_index(b"hello", b"hello world", 1), 5);
    }
}
