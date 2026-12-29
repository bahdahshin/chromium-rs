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

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::collections::VecDeque;
    use std::rc::Rc;

    use chromeos_ash_s12::tachyon_response::{Status, TachyonResponse};
    use chromeos_ash_s2::request_data_wrapper::RequestDataWrapper;
    use chromeos_ash_s2::tachyon_authed_client::{MessageLite, TachyonAuthedClient};
    use chromeos_ash_s2::tachyon_request_data_provider::TachyonRequestDataProvider;
    use chromeos_ash_s33::tachyon_streaming_client::OnMessageCallback;
    use chromium_base::task::TaskQueue;
    use chromium_base::time::TimeDelta;
    use chromium_mojom::bindings::{PendingReceiver, PendingRemote};
    use chromium_mojom::chromeos::ash::services::boca::babelorca::mojom::tachyon_parsing_service::{
        BabelOrcaMessage, TranscriptPart,
    };
    use chromium_mojom::media::mojo::mojom::speech_recognition::SpeechRecognitionResult;
    use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
    use chromium_mojom::services::network::public::mojom::url_loader::{URLLoader, URLLoaderClient};
    use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
    use chromium_mojom::services::network::public::mojom::url_request::URLRequest;
    use chromium_proto::chromeos::ash::components::boca::babelorca::proto::tachyon::{
        InboxMessage_MessageType, ReceiveMessagesRequest,
    };
    use chromium_proto::wire::Message;

    use super::{StreamingClientGetter, TranscriptReceiver};

    const LANGUAGE: &str = "fr";
    const SESSION_ID: &str = "session-id";
    const TOKEN: &str = "tachyon-token";
    const SENDER_EMAIL: &str = "sender@email.com";
    const GROUP_ID: &str = "group-id";
    /// `kInitialBackoff`.
    const INITIAL_BACKOFF_MS: i64 = 250;

    /// `TestURLLoaderFactory`. The receiver never starts a load or clones the
    /// factory itself, so any call to this fake is a failure of the test.
    struct FakeLoaderFactory;

    impl URLLoaderFactory for FakeLoaderFactory {
        fn create_loader_and_start(
            &self,
            _loader: PendingReceiver<dyn URLLoader>,
            _request_id: i32,
            _options: u32,
            _request: URLRequest,
            _client: PendingRemote<dyn URLLoaderClient>,
            _traffic_annotation: MutableNetworkTrafficAnnotationTag,
        ) {
            panic!("the receiver does not start loads itself");
        }

        fn clone(&self, _factory: PendingReceiver<dyn URLLoaderFactory>) {
            panic!("the receiver does not clone the loader factory");
        }
    }

    /// `FakeTachyonRequestDataProvider`.
    struct FakeRequestDataProvider {
        session_id: Option<String>,
        tachyon_token: Option<String>,
        group_id: Option<String>,
        sender_email: Option<String>,
    }

    impl TachyonRequestDataProvider for FakeRequestDataProvider {
        fn signin_to_tachyon_and_respond(&mut self, _on_response_cb: Box<dyn FnOnce(bool)>) {
            panic!("the receiver does not sign in to Tachyon");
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

    /// What a test reads of one fake client: the body of its last request, and
    /// the response callback that the request is waiting for.
    #[derive(Default)]
    struct ClientState {
        request_string: Vec<u8>,
        response_cb: Option<Box<dyn FnOnce(TachyonResponse)>>,
        has_new_request: bool,
    }

    /// `FakeTachyonAuthedClient`. The state is shared with the test.
    struct FakeAuthedClient {
        state: Rc<RefCell<ClientState>>,
    }

    impl TachyonAuthedClient<TachyonResponse> for FakeAuthedClient {
        fn start_authed_request(
            &mut self,
            request_data: Box<RequestDataWrapper<TachyonResponse>>,
            request_proto: Box<dyn MessageLite>,
        ) {
            let request_string = request_proto.serialize_as_string();
            self.start_authed_request_string(request_data, request_string);
        }

        fn start_authed_request_string(
            &mut self,
            request_data: Box<RequestDataWrapper<TachyonResponse>>,
            request_string: Vec<u8>,
        ) {
            let mut state = self.state.borrow_mut();
            state.has_new_request = true;
            state.response_cb = Some(request_data.response_cb);
            state.request_string = request_string;
        }
    }

    fn transcript(text: &str, is_final: bool, transcript_id: i64) -> TranscriptPart {
        TranscriptPart {
            transcript_id,
            text_index: 0,
            text: text.to_string(),
            is_final,
            language: LANGUAGE.to_string(),
        }
    }

    /// The receiver with its fakes. `clients` holds every client that the
    /// streaming client getter created, in order, as the C++ test keeps the
    /// pointer of the last one.
    struct Harness {
        queue: TaskQueue,
        receiver: TranscriptReceiver,
        clients: Rc<RefCell<Vec<Rc<RefCell<ClientState>>>>>,
        on_message_cb: Rc<RefCell<Option<OnMessageCallback>>>,
        results: Rc<RefCell<VecDeque<(SpeechRecognitionResult, String)>>>,
        message_order: Cell<i64>,
    }

    impl Harness {
        /// `CreateReceiver` with `max_retries` of 2.
        fn new(provider: FakeRequestDataProvider) -> Self {
            let queue = TaskQueue::default();
            let clients: Rc<RefCell<Vec<Rc<RefCell<ClientState>>>>> =
                Rc::new(RefCell::new(Vec::new()));
            let on_message_cb: Rc<RefCell<Option<OnMessageCallback>>> = Rc::new(RefCell::new(None));
            let getter: StreamingClientGetter = {
                let clients = clients.clone();
                let on_message_cb = on_message_cb.clone();
                Box::new(
                    move |_factory: Rc<dyn URLLoaderFactory>,
                          on_message: OnMessageCallback|
                          -> Box<dyn TachyonAuthedClient<TachyonResponse>> {
                        *on_message_cb.borrow_mut() = Some(on_message);
                        let state = Rc::new(RefCell::new(ClientState::default()));
                        clients.borrow_mut().push(state.clone());
                        Box::new(FakeAuthedClient { state })
                    },
                )
            };
            let receiver = TranscriptReceiver::new(
                queue.clone(),
                Rc::new(FakeLoaderFactory),
                Rc::new(provider),
                getter,
                2,
            );
            Self {
                queue,
                receiver,
                clients,
                on_message_cb,
                results: Rc::new(RefCell::new(VecDeque::new())),
                message_order: Cell::new(0),
            }
        }

        fn default_provider() -> FakeRequestDataProvider {
            FakeRequestDataProvider {
                session_id: Some(SESSION_ID.to_string()),
                tachyon_token: Some(TOKEN.to_string()),
                group_id: Some(GROUP_ID.to_string()),
                sender_email: Some(SENDER_EMAIL.to_string()),
            }
        }

        /// `StartReceiving` with the shared result queue. Returns the counter of
        /// the failure callback of this call.
        fn start_receiving(&self) -> Rc<Cell<usize>> {
            let failures = Rc::new(Cell::new(0));
            let counter = failures.clone();
            let results = self.results.clone();
            self.receiver.start_receiving(
                Box::new(move |result, language| {
                    results.borrow_mut().push_back((result, language));
                }),
                Box::new(move || counter.set(counter.get() + 1)),
            );
            failures
        }

        fn latest_client(&self) -> Rc<RefCell<ClientState>> {
            self.clients
                .borrow()
                .last()
                .cloned()
                .expect("a streaming client was created")
        }

        /// `ExecuteResponseCallback`: runs the response callback of the last
        /// request.
        fn execute_response(&self, response: TachyonResponse) {
            let client = self.latest_client();
            let callback = client.borrow_mut().response_cb.take();
            let callback = callback.expect("the last request has a response callback");
            callback(response);
        }

        /// `WaitForRequest`: a request was started since the last wait.
        fn wait_for_request(&self) {
            let client = self.latest_client();
            let mut state = client.borrow_mut();
            assert!(state.has_new_request, "a request was started");
            state.has_new_request = false;
        }

        /// The message callback that the last streaming client got.
        fn send_message(&self, message: BabelOrcaMessage) {
            let callback = self
                .on_message_cb
                .borrow()
                .clone()
                .expect("a streaming client was created");
            (*callback)(message);
        }

        /// `CreateMessage` with the order of the messages of the test.
        fn create_message(
            &self,
            text: &str,
            is_final: bool,
            sender_email: &str,
            session_id: &str,
        ) -> BabelOrcaMessage {
            let order = self.message_order.get() + 1;
            self.message_order.set(order);
            BabelOrcaMessage {
                sender_email: Some(sender_email.to_string()),
                session_id: session_id.to_string(),
                init_timestamp_ms: 999_999,
                order,
                previous_transcript: None,
                current_transcript: transcript(text, is_final, 1234),
            }
        }

        fn verify_message(&self, text: &str, is_final: bool) {
            let (result, language) = self
                .results
                .borrow_mut()
                .pop_front()
                .expect("a transcript was delivered");
            assert_eq!(result.transcription, text);
            assert_eq!(result.is_final, is_final);
            assert_eq!(language, LANGUAGE);
        }

        fn results_empty(&self) -> bool {
            self.results.borrow().is_empty()
        }

        /// Moves the fake time forward, as `FastForwardBy` does.
        fn fast_forward_by_ms(&self, millis: i64) {
            self.queue.fast_forward_by(TimeDelta::from_millis(millis));
        }
    }

    fn is_failed(failures: &Rc<Cell<usize>>) -> bool {
        failures.get() > 0
    }

    #[test]
    fn multiple_messages() {
        const TEXT1: &str = "first msg";
        const TEXT2: &str = "second msg";
        let h = Harness::new(Harness::default_provider());
        let failures = h.start_receiving();

        let message1 = h.create_message(TEXT1, true, SENDER_EMAIL, SESSION_ID);
        h.send_message(message1);
        let message2 = h.create_message(TEXT2, false, SENDER_EMAIL, SESSION_ID);
        h.send_message(message2);

        h.verify_message(TEXT1, true);
        h.verify_message(TEXT2, false);
        assert!(h.results_empty());
        assert!(!is_failed(&failures));
    }

    #[test]
    fn verify_email_and_session_id() {
        const TEXT1: &str = "first msg";
        let h = Harness::new(Harness::default_provider());
        let failures = h.start_receiving();

        let wrong_session =
            h.create_message("random text", false, SENDER_EMAIL, "wrong session id");
        h.send_message(wrong_session);
        let wrong_sender =
            h.create_message("other random text", false, "wrong@email.com", SESSION_ID);
        h.send_message(wrong_sender);
        let valid = h.create_message(TEXT1, true, SENDER_EMAIL, SESSION_ID);
        h.send_message(valid);

        h.verify_message(TEXT1, true);
        assert!(h.results_empty());
        assert!(!is_failed(&failures));
    }

    #[test]
    fn restarts_streaming_when_ended_by_server() {
        let h = Harness::new(Harness::default_provider());
        let failures = h.start_receiving();
        h.execute_response(TachyonResponse::from_status(Status::Ok));

        h.wait_for_request();
        assert!(h.results_empty());
        assert!(!is_failed(&failures));
    }

    #[test]
    fn no_retry_on_auth_error() {
        let h = Harness::new(Harness::default_provider());
        let failures = h.start_receiving();
        h.execute_response(TachyonResponse::from_status(Status::AuthError));

        assert!(h.results_empty());
        assert!(is_failed(&failures));
    }

    #[test]
    fn fail_after_max_retries() {
        let h = Harness::new(Harness::default_provider());
        let failures = h.start_receiving();
        h.execute_response(TachyonResponse::from_status(Status::HttpError));
        assert!(!is_failed(&failures));

        // 1st retry.
        h.fast_forward_by_ms(INITIAL_BACKOFF_MS);
        h.execute_response(TachyonResponse::from_status(Status::InternalError));
        assert!(!is_failed(&failures));

        // 2nd retry. The back-off is twice the first one.
        h.fast_forward_by_ms(INITIAL_BACKOFF_MS * 2);
        h.execute_response(TachyonResponse::from_status(Status::NetworkError));

        assert!(is_failed(&failures));
    }

    #[test]
    fn reset_retries_on_message_received() {
        let h = Harness::new(Harness::default_provider());
        let failures = h.start_receiving();
        h.execute_response(TachyonResponse::from_status(Status::HttpError));

        // 1st retry.
        h.fast_forward_by_ms(INITIAL_BACKOFF_MS);
        h.execute_response(TachyonResponse::from_status(Status::InternalError));

        // 2nd retry.
        h.fast_forward_by_ms(INITIAL_BACKOFF_MS * 2);
        // A new message received should reset the retries.
        let message = h.create_message("trasncript", true, SENDER_EMAIL, SESSION_ID);
        h.send_message(message);
        h.execute_response(TachyonResponse::from_status(Status::InternalError));

        assert!(!is_failed(&failures));
    }

    #[test]
    fn reset_retries_on_ok_status() {
        let h = Harness::new(Harness::default_provider());
        let failures = h.start_receiving();
        h.execute_response(TachyonResponse::from_status(Status::HttpError));

        // 1st retry.
        h.fast_forward_by_ms(INITIAL_BACKOFF_MS);
        h.execute_response(TachyonResponse::from_status(Status::InternalError));

        // 2nd retry.
        h.fast_forward_by_ms(INITIAL_BACKOFF_MS * 2);
        // An OK status should reset the retries.
        h.execute_response(TachyonResponse::from_status(Status::Ok));
        h.execute_response(TachyonResponse::from_status(Status::InternalError));

        assert!(!is_failed(&failures));
    }

    #[test]
    fn start_receiving_should_reset_retries() {
        let h = Harness::new(Harness::default_provider());
        let failures1 = h.start_receiving();
        h.execute_response(TachyonResponse::from_status(Status::HttpError));

        // 1st retry.
        h.fast_forward_by_ms(INITIAL_BACKOFF_MS);
        h.execute_response(TachyonResponse::from_status(Status::InternalError));

        // 2nd retry.
        h.fast_forward_by_ms(INITIAL_BACKOFF_MS * 2);
        // A new request before the retry response.
        let failures2 = h.start_receiving();
        h.execute_response(TachyonResponse::from_status(Status::InternalError));

        assert!(!is_failed(&failures1));
        assert!(!is_failed(&failures2));
    }

    #[test]
    fn one_message_with_multiple_transcripts() {
        const TEXT1: &str = "first msg";
        const TEXT2: &str = "second msg";
        let h = Harness::new(Harness::default_provider());
        h.start_receiving();

        let mut current = transcript(TEXT1, false, 1234);
        h.send_message(BabelOrcaMessage {
            sender_email: Some(SENDER_EMAIL.to_string()),
            session_id: SESSION_ID.to_string(),
            init_timestamp_ms: 999_999,
            order: 1,
            previous_transcript: None,
            current_transcript: current.clone(),
        });

        // Set the previous transcript, to test multiple transcripts in one
        // streaming chunk.
        current.is_final = true;
        h.send_message(BabelOrcaMessage {
            sender_email: Some(SENDER_EMAIL.to_string()),
            session_id: SESSION_ID.to_string(),
            init_timestamp_ms: 999_999,
            order: 2,
            previous_transcript: Some(current),
            current_transcript: transcript(TEXT2, false, 5678),
        });

        h.verify_message(TEXT1, false);
        h.verify_message(TEXT1, true);
        h.verify_message(TEXT2, false);
        assert!(h.results_empty());
    }

    #[test]
    fn new_request_resets_transcript_builder() {
        const TEXT1: &str = "first msg";
        const TEXT2: &str = "second msg";
        let h = Harness::new(Harness::default_provider());
        h.start_receiving();

        let mut current = transcript(TEXT1, false, 1234);
        h.send_message(BabelOrcaMessage {
            sender_email: Some(SENDER_EMAIL.to_string()),
            session_id: SESSION_ID.to_string(),
            init_timestamp_ms: 999_999,
            order: 1,
            previous_transcript: None,
            current_transcript: current.clone(),
        });

        h.start_receiving();
        current.is_final = true;
        h.send_message(BabelOrcaMessage {
            sender_email: Some(SENDER_EMAIL.to_string()),
            session_id: SESSION_ID.to_string(),
            init_timestamp_ms: 999_999,
            order: 2,
            previous_transcript: Some(current),
            current_transcript: transcript(TEXT2, false, 5678),
        });

        h.verify_message(TEXT1, false);
        h.verify_message(TEXT2, false);
        assert!(h.results_empty());
    }

    #[test]
    fn request_fields_set() {
        let h = Harness::new(Harness::default_provider());
        h.receiver
            .start_receiving(Box::new(|_, _| {}), Box::new(|| {}));

        let body = h.latest_client().borrow().request_string.clone();
        let request = ReceiveMessagesRequest::decode(&body).expect("the request parses");
        let header = request.header.expect("the request has a header");
        assert_eq!(header.auth_token_payload, TOKEN.as_bytes());
        let pull_options = request
            .initial_pull_options
            .expect("the request has pull options");
        assert_eq!(pull_options.message_types.len(), 1);
        assert_eq!(
            pull_options.message_types[0],
            InboxMessage_MessageType::GROUP
        );
    }

    /// `TranscriptReceiverMissingDataTest::FailWithMissing` with the given
    /// values. The failure callback runs at once.
    fn fail_with_missing(
        session_id: Option<&str>,
        tachyon_token: Option<&str>,
        sender_email: Option<&str>,
    ) {
        let provider = FakeRequestDataProvider {
            session_id: session_id.map(str::to_string),
            tachyon_token: tachyon_token.map(str::to_string),
            group_id: Some(GROUP_ID.to_string()),
            sender_email: sender_email.map(str::to_string),
        };
        let h = Harness::new(provider);
        let failures = h.start_receiving();
        assert!(is_failed(&failures));
    }

    #[test]
    fn transcript_receiver_missing_data_session_id() {
        fail_with_missing(None, Some(TOKEN), Some(SENDER_EMAIL));
    }

    #[test]
    fn transcript_receiver_missing_data_tachyon_token() {
        fail_with_missing(Some(SESSION_ID), None, Some(SENDER_EMAIL));
    }

    #[test]
    fn transcript_receiver_missing_data_sender_email() {
        fail_with_missing(Some(SESSION_ID), Some(TOKEN), None);
    }
}
