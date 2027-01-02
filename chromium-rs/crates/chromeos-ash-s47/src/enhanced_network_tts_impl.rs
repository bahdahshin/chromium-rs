// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/enhanced_network_tts/enhanced_network_tts_impl.{h,cc}`.
//!
//! The implementation of the enhanced network text-to-speech mojom receiver.
//! An utterance is cut into text pieces, and each piece is sent in one HTTP
//! request to the ReadAloud server. The audio data of the responses goes to the
//! observer that the caller binds with `GetAudioData`.
//!
//! The network is a trait, [`SharedUrlLoaderFactory`]. Its callbacks arrive
//! through that trait, not inside the call that starts a request.

use std::any::Any;
use std::cell::{OnceCell, RefCell};
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_base::value::Value;
use chromium_mojom::bindings::{self, PendingReceiver, Receiver, Remote};
use chromium_mojom::chromeos::ash::components::enhanced_network_tts::mojom::enhanced_network_tts::{
    kEnhancedNetworkTtsMaxCharacterSize, AudioDataObserver, EnhancedNetworkTts, TtsRequest,
    TtsRequestError, TtsResponse,
};
use chromeos_ash_s10::enhanced_network_tts_constants::{
    ENHANCED_NETWORK_TTS_MAX_RESPONSE_SIZE, GOOG_API_KEY_HEADER, NETWORK_REQUEST_UPLOAD_TYPE,
    READ_ALOUD_SERVER_URL,
};
use chromeos_ash_s44::enhanced_network_tts_utils::{
    find_text_breaks, format_json_request, get_result_on_error, unpack_json_response,
};
use ui_accessibility_s3::ax_text_utils::TextBreaks;
use url_s2::gurl::GURL;

/// The name that the traffic annotation of the requests is defined with,
/// `DefineNetworkTrafficAnnotation("enhanced_network_tts", ...)`. The text of the
/// annotation is not ported.
pub const TRAFFIC_ANNOTATION_ID: &str = "enhanced_network_tts";

/// One HTTP request to the server, as the `SimpleURLLoader` of the C++ code
/// holds it before and while it is sent.
#[derive(Clone, Debug)]
pub struct ServerRequestSpec {
    /// The HTTP method. Always `POST`.
    pub method: &'static str,
    pub url: GURL,
    /// `CredentialsMode::kOmit`.
    pub omit_credentials: bool,
    /// The headers that were set, in order. Only the API key header is set.
    pub headers: Vec<(String, String)>,
    /// The body of the request, attached with `AttachStringForUpload`.
    pub body: String,
    /// The content type of `body`.
    pub content_type: &'static str,
}

impl ServerRequestSpec {
    /// The value of a header, `HttpRequestHeaders::GetHeader`.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }
}

/// `network::SharedURLLoaderFactory`, as far as this class uses it.
pub trait SharedUrlLoaderFactory {
    /// `SimpleURLLoader::DownloadToString`. Sends `request`, and calls `on_done`
    /// with the response body, or with `None` if the request failed, if the
    /// server answered with an HTTP error, or if the body is longer than
    /// `max_size`. `on_done` does not run inside this call.
    ///
    /// The returned value is the download. Dropping it cancels the request, as
    /// destroying the `SimpleURLLoader` does: `on_done` is then not called.
    fn download_to_string(
        &self,
        request: ServerRequestSpec,
        max_size: usize,
        on_done: Box<dyn FnOnce(Option<String>)>,
    ) -> Box<dyn Any>;
}

/// One text piece that waits for its response, `ServerRequest` of the C++ code.
struct ServerRequest {
    /// Identifies the request in the callback of its download.
    id: u64,
    spec: ServerRequestSpec,
    /// The start of the text piece in the original utterance.
    start_index: i32,
    /// Whether this is the last text piece of the utterance.
    is_last_request: bool,
    /// The download that is running, if this request is the first one of the
    /// list and has been sent.
    download: Option<Box<dyn Any>>,
}

/// The state of the class. It is shared with the mojo receiver through a weak
/// reference, so the receiver does not keep the class alive.
struct State {
    queue: TaskQueue,
    /// `server_requests_`: the requests are processed one by one from the
    /// front.
    server_requests: VecDeque<ServerRequest>,
    next_request_id: u64,
    /// `on_data_received_observer_`: the observer of the current `GetAudioData`.
    observer: Option<Remote<dyn AudioDataObserver>>,
    /// `url_loader_factory_`.
    url_loader_factory: Option<Rc<dyn SharedUrlLoaderFactory>>,
    /// `receiver_`.
    receiver: Option<Receiver<dyn EnhancedNetworkTts>>,
    /// The API key that is sent in the header, `api_key_`.
    api_key: String,
    /// `char_limit_per_request_`.
    char_limit_per_request: i32,
    /// The word and sentence breaks, which ICU gives in Chromium.
    text_breaks: Rc<dyn TextBreaks>,
    /// `google_util::IsGoogleAssociatedDomainUrl`.
    is_google_associated_domain_url: Rc<dyn Fn(&GURL) -> bool>,
}

/// The mojo receiver target. It holds only a weak reference to the state.
struct ReceiverTarget {
    state: Weak<RefCell<State>>,
}

impl EnhancedNetworkTts for ReceiverTarget {
    fn get_audio_data(
        &self,
        request: TtsRequest,
        callback: Box<dyn FnOnce(PendingReceiver<dyn AudioDataObserver>)>,
    ) {
        match self.state.upgrade() {
            Some(state) => get_audio_data_on(&state, request, callback),
            // The class is gone. The pending receiver is dropped with the
            // callback, which closes the pipe.
            None => drop(callback),
        }
    }
}

/// The implementation of the enhanced network text-to-speech mojom receiver.
pub struct EnhancedNetworkTtsImpl {
    state: Rc<RefCell<State>>,
}

impl EnhancedNetworkTtsImpl {
    /// `EnhancedNetworkTtsImpl()`. `api_key` is `google_apis::GetReadAloudAPIKey()`,
    /// and `is_google_associated_domain_url` is `google_util::IsGoogleAssociatedDomainUrl`
    /// with the environment of the process. The character limit is
    /// `kEnhancedNetworkTtsMaxCharacterSize`.
    pub fn new(
        queue: TaskQueue,
        api_key: String,
        text_breaks: Rc<dyn TextBreaks>,
        is_google_associated_domain_url: Rc<dyn Fn(&GURL) -> bool>,
    ) -> Self {
        Self {
            state: Rc::new(RefCell::new(State {
                queue,
                server_requests: VecDeque::new(),
                next_request_id: 0,
                observer: None,
                url_loader_factory: None,
                receiver: None,
                api_key,
                char_limit_per_request: i32::from(kEnhancedNetworkTtsMaxCharacterSize),
                text_breaks,
                is_google_associated_domain_url,
            })),
        }
    }

    /// `GetInstance()`: the object of the current thread. The state holds `Rc`
    /// values, so it cannot be a process-wide static. The first call on a thread
    /// creates the object with `create`, and later calls use that object.
    pub fn with_instance<R>(
        create: impl FnOnce() -> EnhancedNetworkTtsImpl,
        f: impl FnOnce(&EnhancedNetworkTtsImpl) -> R,
    ) -> R {
        thread_local! {
            static INSTANCE: OnceCell<EnhancedNetworkTtsImpl> = const { OnceCell::new() };
        }
        INSTANCE.with(|instance| f(instance.get_or_init(create)))
    }

    /// `BindReceiverAndURLFactory`. Rebinding resets the receiver first.
    pub fn bind_receiver_and_url_factory(
        &self,
        receiver: PendingReceiver<dyn EnhancedNetworkTts>,
        url_loader_factory: Rc<dyn SharedUrlLoaderFactory>,
    ) {
        // Reset the receiver in case of rebinding (e.g., after the extension crash).
        let old_receiver = self.state.borrow_mut().receiver.take();
        drop(old_receiver);
        let target = Rc::new(ReceiverTarget {
            state: Rc::downgrade(&self.state),
        });
        let bound = receiver.bind(target);
        let mut state = self.state.borrow_mut();
        state.receiver = Some(bound);
        state.url_loader_factory = Some(url_loader_factory);
    }

    /// `SetCharLimitPerRequestForTesting`.
    pub fn set_char_limit_per_request_for_testing(&self, limit: i32) {
        self.state.borrow_mut().char_limit_per_request = limit;
    }
}

impl EnhancedNetworkTts for EnhancedNetworkTtsImpl {
    fn get_audio_data(
        &self,
        request: TtsRequest,
        callback: Box<dyn FnOnce(PendingReceiver<dyn AudioDataObserver>)>,
    ) {
        get_audio_data_on(&self.state, request, callback);
    }
}

/// `GetAudioData`.
fn get_audio_data_on(
    this: &Rc<RefCell<State>>,
    request: TtsRequest,
    callback: Box<dyn FnOnce(PendingReceiver<dyn AudioDataObserver>)>,
) {
    // Reset if we have bound observer from the prior TtsRequest.
    let already_bound = this.borrow().observer.is_some();
    if already_bound {
        reset_and_send_error_response(this, TtsRequestError::kRequestOverride);
    }

    let (pending_remote, pending_receiver) = {
        let state = this.borrow();
        bindings::pipe::<dyn AudioDataObserver>(&state.queue)
    };
    this.borrow_mut().observer = Some(pending_remote.bind());
    callback(pending_receiver);
    // If the message pipe is disconnected, then the caller is no longer
    // interested in receiving the result of processing `request`, so reset the
    // internal state.
    let weak = Rc::downgrade(this);
    if let Some(observer) = this.borrow().observer.as_ref() {
        observer.set_disconnect_handler(move || {
            if let Some(state) = weak.upgrade() {
                reset_server_requests_and_observer(&state);
            }
        });
    }

    // Return early if the utterance is empty.
    if request.utterance.is_empty() {
        reset_and_send_error_response(this, TtsRequestError::kEmptyUtterance);
        return;
    }

    let mut utterance: Vec<u16> = request.utterance.encode_utf16().collect();
    // Ignore the whitespaces at start. The ICU break iterator does not work well
    // with text that has whitespaces at start. We must trim the text before
    // sending it to `FindTextBreaks`.
    let start_offset = utterance
        .iter()
        .take_while(|&&c| is_unicode_whitespace(c))
        .count();
    utterance.drain(..start_offset);

    let (text_breaks, char_limit, api_key, is_google_domain) = {
        let state = this.borrow();
        (
            Rc::clone(&state.text_breaks),
            state.char_limit_per_request,
            state.api_key.clone(),
            Rc::clone(&state.is_google_associated_domain_url),
        )
    };

    // Chop the utterance into smaller text pieces and queue them into
    // `server_requests_`.
    let text_breaks_indexes = find_text_breaks(text_breaks.as_ref(), &utterance, char_limit);
    let mut text_piece_start_index: u16 = 0;
    for (i, &text_piece_end_index) in text_breaks_indexes.iter().enumerate() {
        // The C++ code computes this in `int`.
        let size = i32::from(text_piece_end_index) - i32::from(text_piece_start_index) + 1;
        let start = usize::from(text_piece_start_index);
        let end = start.saturating_add(usize::try_from(size).unwrap_or(0));
        let text_piece = String::from_utf16_lossy(utterance.get(start..end).unwrap_or(&[]));
        let new_tts_request = TtsRequest {
            utterance: text_piece,
            rate: request.rate,
            voice: request.voice.clone(),
            lang: request.lang.clone(),
        };
        let last_request = i + 1 == text_breaks_indexes.len();
        let spec = make_request_spec(
            &api_key,
            &is_google_domain,
            format_json_request(new_tts_request),
        );
        let id = {
            let mut state = this.borrow_mut();
            let id = state.next_request_id;
            state.next_request_id += 1;
            id
        };
        this.borrow_mut().server_requests.push_back(ServerRequest {
            id,
            spec,
            start_index: i32::from(text_piece_start_index) + start_offset_as_i32(start_offset),
            is_last_request: last_request,
            download: None,
        });
        // Prepare for the next text piece.
        text_piece_start_index = text_piece_end_index.wrapping_add(1);
    }

    // Kick off the server requests.
    process_next_server_request(this);
}

/// `MakeRequestLoader`: the request with the body attached. The API key is
/// put in the header only if it exists, the server URL is https, and the URL
/// is trusted by Google.
fn make_request_spec(
    api_key: &str,
    is_google_domain: &Rc<dyn Fn(&GURL) -> bool>,
    body: String,
) -> ServerRequestSpec {
    let server_url = read_aloud_server_url();
    let mut headers = Vec::new();
    if !api_key.is_empty() && server_url.scheme_is(b"https") && is_google_domain(&server_url) {
        headers.push((GOOG_API_KEY_HEADER.to_string(), api_key.to_string()));
    }
    ServerRequestSpec {
        method: "POST",
        url: server_url,
        omit_credentials: true,
        headers,
        body,
        content_type: NETWORK_REQUEST_UPLOAD_TYPE,
    }
}

/// `GURL(kReadAloudServerUrl)`.
fn read_aloud_server_url() -> GURL {
    url_parse_s1::gurl(READ_ALOUD_SERVER_URL)
}

/// `ProcessNextServerRequest`: sends the first request of the list, or resets
/// the state when there is none.
fn process_next_server_request(this: &Rc<RefCell<State>>) {
    let next = {
        let state = this.borrow();
        state
            .server_requests
            .front()
            .map(|request| (request.id, request.spec.clone()))
    };
    let Some((id, spec)) = next else {
        reset_server_requests_and_observer(this);
        return;
    };
    let factory = this.borrow().url_loader_factory.clone();
    let Some(factory) = factory else {
        // Without a factory no request can be sent, so the request fails.
        on_server_response_received(this, id, None);
        return;
    };
    let weak = Rc::downgrade(this);
    let on_done: Box<dyn FnOnce(Option<String>)> = Box::new(move |json_response| {
        if let Some(state) = weak.upgrade() {
            on_server_response_received(&state, id, json_response);
        }
    });
    let download =
        factory.download_to_string(spec, ENHANCED_NETWORK_TTS_MAX_RESPONSE_SIZE, on_done);
    // The download is kept by its request. If the request is no longer in the
    // list, the download is dropped, which cancels it.
    let mut state = this.borrow_mut();
    match state.server_requests.front_mut() {
        Some(request) if request.id == id => request.download = Some(download),
        _ => drop(download),
    }
}

/// `OnServerResponseReceived`. `id` is the request the response is for; it is
/// always the first request of the list.
fn on_server_response_received(this: &Rc<RefCell<State>>, id: u64, json_response: Option<String>) {
    // Remove the current request from the list. Its download is already done,
    // so dropping it cancels nothing.
    let finished = {
        let mut state = this.borrow_mut();
        match state.server_requests.front() {
            Some(front) if front.id == id => state.server_requests.pop_front(),
            _ => None,
        }
    };
    let Some(finished) = finished else {
        return;
    };
    let start_index = finished.start_index;
    let is_last_request = finished.is_last_request;
    drop(finished);

    let Some(json_response) = json_response else {
        reset_and_send_error_response(this, TtsRequestError::kServerError);
        return;
    };

    // Parse the JSON string.
    match Value::from_json(&json_response) {
        Some(Value::List(list)) => {
            send_response(
                this,
                unpack_json_response(&list, start_index, is_last_request),
            );
            // Only start the next request after finishing the current one. This
            // will also reset the internal state if there is no more request.
            process_next_server_request(this);
        }
        _ => reset_and_send_error_response(this, TtsRequestError::kReceivedUnexpectedData),
    }
}

/// `SendResponse`: posts the response to the observer, if one is bound.
fn send_response(this: &Rc<RefCell<State>>, response: TtsResponse) {
    let state = this.borrow();
    if let Some(observer) = state.observer.as_ref() {
        observer.call(move |audio_observer| audio_observer.on_audio_data_received(response));
    }
}

/// `ResetServerRequestsAndObserver`.
fn reset_server_requests_and_observer(this: &Rc<RefCell<State>>) {
    let (requests, observer) = {
        let mut state = this.borrow_mut();
        (
            std::mem::take(&mut state.server_requests),
            state.observer.take(),
        )
    };
    // The requests go first, which cancels their downloads. The observer is
    // closed after them.
    drop(requests);
    drop(observer);
}

/// `ResetAndSendErrorResponse`.
fn reset_and_send_error_response(this: &Rc<RefCell<State>>, error_code: TtsRequestError) {
    send_response(this, get_result_on_error(error_code));
    reset_server_requests_and_observer(this);
}

/// `base::IsUnicodeWhitespace` on one UTF-16 unit.
fn is_unicode_whitespace(c: u16) -> bool {
    char::from_u32(u32::from(c)).is_some_and(char::is_whitespace)
}

/// The number of whitespace units that were removed from the start, as `int`.
fn start_offset_as_i32(start_offset: usize) -> i32 {
    i32::try_from(start_offset).unwrap_or(i32::MAX)
}
