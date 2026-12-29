// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/babelorca/transcript_receiver.h` and
//! `transcript_receiver.cc`.
//!
//! [`TranscriptReceiver`] keeps a stream of `ReceiveMessages` requests open.
//! The messages of the stream are turned into transcripts, and a failed
//! request is retried with a growing back-off.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromeos_ash_s12::tachyon_response::TachyonResponse;
use chromeos_ash_s2::request_data_wrapper::RequestDataWrapper;
use chromeos_ash_s2::tachyon_authed_client::TachyonAuthedClient;
use chromeos_ash_s2::tachyon_request_data_provider::TachyonRequestDataProvider;
use chromeos_ash_s33::tachyon_streaming_client::OnMessageCallback;
use chromeos_ash_s6::tachyon_utils::get_request_header_template;
use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;
use chromium_mojom::chromeos::ash::services::boca::babelorca::mojom::tachyon_parsing_service::BabelOrcaMessage;
use chromium_mojom::media::mojo::mojom::speech_recognition::SpeechRecognitionResult;
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use chromium_proto::chromeos::ash::components::boca::babelorca::proto::tachyon::{
    InboxMessage_MessageType, PullOptions, ReceiveMessagesRequest,
};
use chromium_proto::wire::Message;
use net_log_s1::network_traffic_annotation::{
    define_network_traffic_annotation, NetworkTrafficAnnotationTag, StringLiteralToHash,
};

use crate::transcript_builder::TranscriptBuilder;

use chromeos_ash_s2::tachyon_constants::RECEIVE_MESSAGES_URL;

/// The default number of retries of the request, `int max_retries = 3`.
pub const DEFAULT_MAX_RETRIES: i32 = 3;

/// The back-off of one retry, which is multiplied by the number of the retry.
const BACKOFF_TIME: TimeDelta = TimeDelta::from_millis(250);

/// `TranscriptReceiver::StreamingClientGetter`: creates the streaming client
/// of one stream. It gets the URL loader factory and the callback for each
/// message.
pub type StreamingClientGetter = Box<
    dyn Fn(
        Rc<dyn URLLoaderFactory>,
        OnMessageCallback,
    ) -> Box<dyn TachyonAuthedClient<TachyonResponse>>,
>;

/// `TranscriptReceiver::OnTranscript`: gets each transcript and its language.
pub type OnTranscript = Box<dyn FnMut(SpeechRecognitionResult, String)>;

/// `kTrafficAnnotation` of the C++ file.
fn traffic_annotation() -> NetworkTrafficAnnotationTag {
    define_network_traffic_annotation(
        StringLiteralToHash::new("ash_babelorca_transcript_receiver"),
        TRAFFIC_ANNOTATION_TEXT,
    )
}

/// The text of the traffic annotation. Its hash is the only part that the
/// Rust side uses.
const TRAFFIC_ANNOTATION_TEXT: &str = r#"
        semantics {
          sender: "School Tools"
          description: "Receive teacher speech captions during a School Tool "
                        "session."
          trigger: "User enables receiving speech captions during a School "
                  "Tools session."
          data: "OAuth token for using the instant messaging service."
          user_data {
            type: ACCESS_TOKEN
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
                    "be sent if the user does not enable receiving captions in "
                    "School Tools session."
          policy_exception_justification: "Not implemented."
        }"#;

/// The state of a receiver. Callbacks of the stream and of the timer hold a
/// `Weak` reference to it.
struct State {
    queue: TaskQueue,
    url_loader_factory: Rc<dyn URLLoaderFactory>,
    request_data_provider: Rc<dyn TachyonRequestDataProvider>,
    streaming_client_getter: StreamingClientGetter,
    on_transcript_cb: Option<OnTranscript>,
    on_failure_cb: Option<Box<dyn FnOnce()>>,
    streaming_client: Option<Box<dyn TachyonAuthedClient<TachyonResponse>>>,
    transcript_builder: Option<TranscriptBuilder>,
    retry_count: i32,
    retry_timer: Option<TaskId>,
    max_retries: i32,
}

/// `TranscriptReceiver`.
pub struct TranscriptReceiver {
    state: Rc<RefCell<State>>,
}

impl TranscriptReceiver {
    /// The constructor of the C++ class. `queue` is the sequence of the
    /// receiver, which runs the retry timer. Pass [`DEFAULT_MAX_RETRIES`] for the
    /// default of the C++ constructor.
    pub fn new(
        queue: TaskQueue,
        url_loader_factory: Rc<dyn URLLoaderFactory>,
        request_data_provider: Rc<dyn TachyonRequestDataProvider>,
        streaming_client_getter: StreamingClientGetter,
        max_retries: i32,
    ) -> Self {
        Self {
            state: Rc::new(RefCell::new(State {
                queue,
                url_loader_factory,
                request_data_provider,
                streaming_client_getter,
                on_transcript_cb: None,
                on_failure_cb: None,
                streaming_client: None,
                transcript_builder: None,
                retry_count: 0,
                retry_timer: None,
                max_retries,
            })),
        }
    }

    /// `StartReceiving`: runs `on_transcript_cb` for each transcript, and
    /// `on_failure_cb` once when the receiver gives up.
    pub fn start_receiving(
        &self,
        on_transcript_cb: OnTranscript,
        on_failure_cb: Box<dyn FnOnce()>,
    ) {
        {
            let mut state = self.state.borrow_mut();
            state.on_transcript_cb = Some(on_transcript_cb);
            state.on_failure_cb = Some(on_failure_cb);
            state.retry_count = 0;
            stop_retry_timer(&mut state);
        }
        start_receiving_internal(&self.state);
    }
}

impl Drop for TranscriptReceiver {
    /// The C++ `retry_timer_` stops when the receiver is destroyed.
    fn drop(&mut self) {
        if let Ok(mut state) = self.state.try_borrow_mut() {
            stop_retry_timer(&mut state);
        }
    }
}

/// `retry_timer_.Stop()`.
fn stop_retry_timer(state: &mut State) {
    if let Some(id) = state.retry_timer.take() {
        state.queue.cancel(id);
    }
}

/// `StartReceivingInternal`: starts one `ReceiveMessages` request on a new
/// streaming client.
fn start_receiving_internal(this: &Rc<RefCell<State>>) {
    let (session_id, sender_email, tachyon_token) = {
        let state = this.borrow();
        let provider = &state.request_data_provider;
        (
            provider.session_id(),
            provider.sender_email(),
            provider.tachyon_token(),
        )
    };
    let (Some(session_id), Some(sender_email), Some(tachyon_token)) =
        (session_id, sender_email, tachyon_token)
    else {
        // The C++ logs which of the three values is missing, with LOG(ERROR).
        let on_failure = this.borrow_mut().on_failure_cb.take();
        if let Some(on_failure) = on_failure {
            on_failure();
        }
        return;
    };

    let factory = {
        let mut state = this.borrow_mut();
        state.transcript_builder = Some(TranscriptBuilder::new(&session_id, &sender_email));
        state.url_loader_factory.clone()
    };
    let weak: Weak<RefCell<State>> = Rc::downgrade(this);
    let on_message: OnMessageCallback = Rc::new(move |message: BabelOrcaMessage| {
        if let Some(state) = weak.upgrade() {
            on_message(&state, message);
        }
    });
    let client = {
        let state = this.borrow();
        (state.streaming_client_getter)(factory, on_message)
    };
    this.borrow_mut().streaming_client = Some(client);

    let mut request = ReceiveMessagesRequest::default();
    let mut header = get_request_header_template();
    header.auth_token_payload = tachyon_token.into_bytes();
    request.header = Some(header);
    let mut pull_options = PullOptions::default();
    pull_options
        .message_types
        .push(InboxMessage_MessageType::GROUP);
    request.initial_pull_options = Some(pull_options);

    let weak: Weak<RefCell<State>> = Rc::downgrade(this);
    let response_cb: Box<dyn FnOnce(TachyonResponse)> = Box::new(move |response| {
        if let Some(state) = weak.upgrade() {
            on_response(&state, response);
        }
    });
    let mut request_data = Box::new(RequestDataWrapper::new(
        traffic_annotation(),
        RECEIVE_MESSAGES_URL,
        0,
        response_cb,
    ));
    request_data.uma_name = Some("ReceiveMessages".to_string());
    let body = request.encode();

    // The client is taken out while it runs, so that a callback that it calls
    // can use the state.
    let client = this.borrow_mut().streaming_client.take();
    if let Some(mut client) = client {
        client.start_authed_request_string(request_data, body);
        let mut state = this.borrow_mut();
        if state.streaming_client.is_none() {
            state.streaming_client = Some(client);
        }
    }
}

/// `OnMessage`: builds the transcripts of a message, and runs the callback for
/// each one.
fn on_message(this: &Rc<RefCell<State>>, message: BabelOrcaMessage) {
    // Reset retries.
    let results = {
        let mut state = this.borrow_mut();
        state.retry_count = 0;
        match state.transcript_builder.as_mut() {
            Some(builder) => builder.get_transcripts(message),
            None => Vec::new(),
        }
    };
    for result in results {
        let cb = this.borrow_mut().on_transcript_cb.take();
        if let Some(mut cb) = cb {
            cb(
                SpeechRecognitionResult {
                    transcription: result.text,
                    is_final: result.is_final,
                    timing_information: None,
                },
                result.language,
            );
            let mut state = this.borrow_mut();
            if state.on_transcript_cb.is_none() {
                state.on_transcript_cb = Some(cb);
            }
        }
    }
}

/// `OnResponse`: starts the stream again when it closed with an OK status.
/// Otherwise it retries with a back-off, or gives up.
fn on_response(this: &Rc<RefCell<State>>, response: TachyonResponse) {
    if response.ok() {
        // The C++ logs with VLOG(1).
        this.borrow_mut().retry_count = 0;
        start_receiving_internal(this);
        return;
    }
    // The C++ logs with VLOG(1).
    let give_up = {
        let state = this.borrow();
        response.status() == chromeos_ash_s12::tachyon_response::Status::AuthError
            || state.retry_count >= state.max_retries
    };
    if give_up {
        let on_failure = this.borrow_mut().on_failure_cb.take();
        if let Some(on_failure) = on_failure {
            on_failure();
        }
        return;
    }
    let delay = {
        let mut state = this.borrow_mut();
        state.retry_count += 1;
        TimeDelta::from_millis(BACKOFF_TIME.in_millis() * i64::from(state.retry_count))
    };
    // `retry_timer_.Start`: it stops a timer that runs already, then starts the
    // new one. The timer calls `StartReceivingInternal`.
    let weak: Weak<RefCell<State>> = Rc::downgrade(this);
    let mut state = this.borrow_mut();
    stop_retry_timer(&mut state);
    let queue = state.queue.clone();
    let id = queue.post_delayed(delay, move || {
        if let Some(state) = weak.upgrade() {
            state.borrow_mut().retry_timer = None;
            start_receiving_internal(&state);
        }
    });
    state.retry_timer = Some(id);
}
