// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `enhanced_network_tts_impl_unittest.cc`, with the test helpers of
//! `enhanced_network_tts_test_utils.{h,cc}`.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

use chromium_base::strings::base64_encode;
use chromium_base::task::TaskQueue;
use chromium_base::value::{Dict, Value};
use chromium_mojom::bindings::{self, PendingReceiver, PendingRemote, Receiver};
use chromium_mojom::chromeos::ash::components::enhanced_network_tts::mojom::enhanced_network_tts::{
    AudioDataObserver, EnhancedNetworkTts, TimingInfo, TtsRequest, TtsRequestError, TtsResponse,
};
use chromeos_ash_s10::enhanced_network_tts_constants::{
    GOOG_API_KEY_HEADER, MAX_RATE, MIN_RATE, READ_ALOUD_SERVER_URL, SPEECH_FACTOR_PATH,
};
use third_party_api::icu::WordSegment;
use ui_accessibility_s3::ax_text_utils::TextBreaks;
use url_s2::gurl::GURL;

use crate::enhanced_network_tts_impl::{
    EnhancedNetworkTtsImpl, ServerRequestSpec, SharedUrlLoaderFactory,
};

/// The API key that the fixture gives to the class, `GetReadAloudAPIKey()`.
const API_KEY: &str = "read-aloud-test-key";

/// `kSimpleRequestTemplate` of `enhanced_network_tts_test_utils.h`, with the
/// rate printed as `%.1f`.
fn create_correct_request(input_text: &str, rate: f32) -> String {
    format!(
        r#"{{"advanced_options": {{
          "audio_generation_options": {{"speed_factor": {rate:.1}}}
        }},
        "text": {{"text_parts": ["{input_text}"]}}}}"#
    )
}

/// `CreateServerResponse`: `kTemplateResponse` with the audio data in base64.
fn create_server_response(expected_output: &[u8]) -> String {
    let encoded_output = base64_encode(expected_output);
    format!(
        r#"[
        {{"metadata": {{}}}},
        {{"text": {{
          "timingInfo": [
            {{
              "text": "test1",
              "location": {{
                "textLocation": {{"length": 5}},
                "timeLocation": {{
                  "timeOffset": "0.01s",
                  "duration": "0.14s"
                }}
              }}
            }},
            {{
              "text": "test2",
              "location": {{
                "textLocation": {{"length": 5, "offset": 6}},
                "timeLocation": {{
                  "timeOffset": "0.16s",
                  "duration": "0.17s"
                }}
              }}
            }}
          ]}}
        }},
        {{"audio": {{"bytes": "{encoded_output}"}}}}
      ]"#
    )
}

/// `kDoubleCompareAccuracy`.
const DOUBLE_COMPARE_ACCURACY: f64 = 0.000001;

fn has_one_decimal_digit(rate: f64) -> bool {
    let scaled = rate * 10.0;
    // `static_cast<int>` truncates towards zero.
    ((scaled as i64) as f64 - scaled).abs() < DOUBLE_COMPARE_ACCURACY
}

/// `base::DictValue::FindDoubleByDottedPath`.
fn find_double_by_dotted_path(dict: &Dict, path: &str) -> Option<f64> {
    let mut keys = path.split('.');
    let first = keys.next()?;
    keys.try_fold(dict.get(first)?, |value, key| value.as_dict()?.get(key))?
        .as_double()
}

/// `base::DictValue::RemoveByDottedPath`.
fn remove_by_dotted_path(dict: &mut Dict, path: &str) {
    match path.split_once('.') {
        None => {
            dict.remove(path);
        }
        Some((first, rest)) => {
            if let Some(inner) = dict.get_mut(first).and_then(Value::as_dict_mut) {
                remove_by_dotted_path(inner, rest);
            }
        }
    }
}

/// `AreRequestsEqual`: the two JSON requests are equal, except that their
/// speech rates are compared with one decimal digit and a small tolerance.
fn are_requests_equal(json_a: &str, json_b: &str) -> bool {
    let (Some(Value::Dict(mut dict_a)), Some(Value::Dict(mut dict_b))) =
        (Value::from_json(json_a), Value::from_json(json_b))
    else {
        return false;
    };
    let (Some(rate_a), Some(rate_b)) = (
        find_double_by_dotted_path(&dict_a, SPEECH_FACTOR_PATH),
        find_double_by_dotted_path(&dict_b, SPEECH_FACTOR_PATH),
    ) else {
        return false;
    };
    // Speech rates should have only one decimal digit.
    if !has_one_decimal_digit(rate_a) || !has_one_decimal_digit(rate_b) {
        return false;
    }
    // Compare the speech rates with `kDoubleCompareAccuracy`.
    if (rate_a - rate_b).abs() > DOUBLE_COMPARE_ACCURACY {
        return false;
    }
    // Compare the dicts without the speech rates.
    remove_by_dotted_path(&mut dict_a, SPEECH_FACTOR_PATH);
    remove_by_dotted_path(&mut dict_b, SPEECH_FACTOR_PATH);
    dict_a == dict_b
}

/// A request that waits for its response. `canceled` is set when the class
/// drops the download. Like the test URL loader factory of the C++ code, the
/// request stays in the list until it is answered, and a canceled one is never
/// answered to its caller.
struct PendingDownload {
    spec: ServerRequestSpec,
    max_size: usize,
    on_done: Box<dyn FnOnce(Option<String>)>,
    canceled: Rc<Cell<bool>>,
}

/// The requests that the class has sent, in order.
#[derive(Default)]
struct FakeNetwork {
    pending: RefCell<Vec<PendingDownload>>,
}

/// `TestServerURLLoaderFactory`.
struct FakeUrlLoaderFactory {
    network: Rc<FakeNetwork>,
}

/// The download handle of the fake. Dropping it cancels the request.
struct FakeDownload {
    canceled: Rc<Cell<bool>>,
}

impl Drop for FakeDownload {
    fn drop(&mut self) {
        self.canceled.set(true);
    }
}

impl SharedUrlLoaderFactory for FakeUrlLoaderFactory {
    fn download_to_string(
        &self,
        request: ServerRequestSpec,
        max_size: usize,
        on_done: Box<dyn FnOnce(Option<String>)>,
    ) -> Box<dyn Any> {
        let canceled = Rc::new(Cell::new(false));
        self.network.pending.borrow_mut().push(PendingDownload {
            spec: request,
            max_size,
            on_done,
            canceled: Rc::clone(&canceled),
        });
        Box::new(FakeDownload { canceled })
    }
}

impl FakeNetwork {
    /// `ExpectRequestAndSimulateResponse`: checks the earliest request, then
    /// answers the earliest request with that URL. The answer is the body
    /// when the status is 2xx and the body fits the limit, otherwise a failure.
    fn expect_request_and_simulate_response(
        &self,
        expected_url: &str,
        expected_headers: &[(&str, Option<&str>)],
        expected_body: &str,
        response: &str,
        response_code: u16,
    ) {
        let mut pending = self.pending.borrow_mut();
        assert!(!pending.is_empty());
        {
            let first = &pending[0];
            // Assert that the earliest request is for the given URL.
            assert_eq!(first.spec.url.spec(), expected_url.as_bytes());
            // Expect that specified headers are accurate.
            for (name, value) in expected_headers {
                assert_eq!(first.spec.header(name), *value);
            }
            assert!(are_requests_equal(&first.spec.body, expected_body));
        }
        let index = pending
            .iter()
            .position(|download| download.spec.url.spec() == expected_url.as_bytes())
            .expect("a request with the URL");
        let download = pending.remove(index);
        drop(pending);

        if download.canceled.get() {
            return;
        }
        let body = if (200..300).contains(&response_code) && response.len() <= download.max_size {
            Some(response.to_string())
        } else {
            None
        };
        (download.on_done)(body);
    }
}

/// `TestAudioDataObserverImpl`: the responses that the observer receives.
struct TestObserver {
    responses: Rc<RefCell<VecDeque<TtsResponse>>>,
    receiver: RefCell<Option<Receiver<dyn AudioDataObserver>>>,
}

/// The receiver target of the observer. It does not own the observer.
struct ObserverTarget {
    responses: Rc<RefCell<VecDeque<TtsResponse>>>,
}

impl AudioDataObserver for ObserverTarget {
    fn on_audio_data_received(&self, response: TtsResponse) {
        self.responses.borrow_mut().push_back(response);
    }
}

impl TestObserver {
    fn new() -> Self {
        Self {
            responses: Rc::new(RefCell::new(VecDeque::new())),
            receiver: RefCell::new(None),
        }
    }

    /// `BindReceiver`.
    fn bind_receiver(&self, pending: PendingReceiver<dyn AudioDataObserver>) {
        let old = self.receiver.borrow_mut().take();
        drop(old);
        let target = Rc::new(ObserverTarget {
            responses: Rc::clone(&self.responses),
        });
        let receiver = pending.bind(target);
        *self.receiver.borrow_mut() = Some(receiver);
    }

    /// `GetNexResponse`.
    fn get_next_response(&self) -> TtsResponse {
        self.responses
            .borrow_mut()
            .pop_front()
            .expect("a response was received")
    }
}

/// `UnpackResult`: the error, or the audio data and the timing data.
fn unpack_result(result: TtsResponse) -> (Option<TtsRequestError>, Vec<u8>, Vec<TimingInfo>) {
    match result {
        TtsResponse::ErrorCode(error) => (Some(error), Vec::new(), Vec::new()),
        TtsResponse::Data(data) => (None, data.audio, data.time_info),
    }
}

/// The callback of `GetAudioData` in the C++ tests: binds the observer to the
/// pending receiver that the class gives.
fn bind_observer(
    observer: Rc<TestObserver>,
) -> Box<dyn FnOnce(PendingReceiver<dyn AudioDataObserver>)> {
    Box::new(move |pending_receiver| observer.bind_receiver(pending_receiver))
}

/// `TextBreaks` that stands in for ICU's break iterators for ASCII text. It is
/// the rule set of `enhanced_network_tts_utils`: a word is a run of letters
/// and digits, and a sentence ends after `.`, `!` or `?` and the spaces that
/// follow.
struct RuleBreaks;

fn is_letter_or_digit(c: u16) -> bool {
    char::from_u32(u32::from(c)).is_some_and(char::is_alphanumeric)
}

impl TextBreaks for RuleBreaks {
    fn word_segments(&self, text: &[u16]) -> Option<Vec<WordSegment>> {
        let mut segments = Vec::new();
        let mut start = 0;
        while start < text.len() {
            let is_word = is_letter_or_digit(text[start]);
            let mut end = start + 1;
            while is_word && end < text.len() && is_letter_or_digit(text[end]) {
                end += 1;
            }
            segments.push(WordSegment {
                start,
                end,
                is_word,
            });
            start = end;
        }
        Some(segments)
    }

    fn grapheme_boundaries(&self, text: &[u16]) -> Option<Vec<usize>> {
        if text.is_empty() {
            return Some(Vec::new());
        }
        Some((0..=text.len()).collect())
    }

    fn sentence_boundaries(&self, text: &[u16]) -> Option<Vec<usize>> {
        if text.is_empty() {
            return Some(Vec::new());
        }
        let mut boundaries = vec![0];
        let mut i = 0;
        while i < text.len() {
            let is_terminator = matches!(text[i], 0x21 | 0x2E | 0x3F);
            i += 1;
            if is_terminator {
                let mut end = i;
                while end < text.len() && text[end] == u16::from(b' ') {
                    end += 1;
                }
                if end > i {
                    boundaries.push(end);
                    i = end;
                }
            }
        }
        if boundaries.last() != Some(&text.len()) {
            boundaries.push(text.len());
        }
        Some(boundaries)
    }

    fn is_print(&self, c: u16) -> bool {
        char::from_u32(u32::from(c)).is_some_and(|ch| !ch.is_control())
    }

    fn is_punct(&self, c: u16) -> bool {
        u8::try_from(c).is_ok_and(|b| b.is_ascii_punctuation())
    }

    fn is_alnum(&self, c: u16) -> bool {
        is_letter_or_digit(c)
    }

    fn is_symbol(&self, c: u16) -> bool {
        u8::try_from(c).is_ok_and(|b| b"$+<=>^`|~".contains(&b))
    }
}

/// `EnhancedNetworkTtsImplTest`.
struct Fixture {
    queue: TaskQueue,
    tts: EnhancedNetworkTtsImpl,
    network: Rc<FakeNetwork>,
    /// Keeps the remote end of the receiver pipe open.
    _remote: PendingRemote<dyn EnhancedNetworkTts>,
    observer: Rc<TestObserver>,
}

impl Fixture {
    fn new() -> Self {
        let queue = TaskQueue::default();
        let network = Rc::new(FakeNetwork::default());
        let text_breaks: Rc<dyn TextBreaks> = Rc::new(RuleBreaks);
        // The ReadAloud server is trusted by Google in these tests.
        let is_google_domain: Rc<dyn Fn(&GURL) -> bool> = Rc::new(|_url: &GURL| true);
        let tts = EnhancedNetworkTtsImpl::new(
            queue.clone(),
            API_KEY.to_string(),
            text_breaks,
            is_google_domain,
        );
        let (remote, receiver) = bindings::pipe::<dyn EnhancedNetworkTts>(&queue);
        tts.bind_receiver_and_url_factory(
            receiver,
            Rc::new(FakeUrlLoaderFactory {
                network: Rc::clone(&network),
            }),
        );
        Self {
            queue,
            tts,
            network,
            _remote: remote,
            observer: Rc::new(TestObserver::new()),
        }
    }

    fn run_until_idle(&self) {
        self.queue.run_until_idle();
    }

    /// Calls `GetAudioData` with `utterance`, the rate of the test and no voice
    /// or language, and binds the observer of the fixture.
    fn get_audio_data(&self, utterance: &str, rate: f32) {
        self.tts.get_audio_data(
            TtsRequest {
                utterance: utterance.to_string(),
                rate,
                voice: None,
                lang: None,
            },
            bind_observer(Rc::clone(&self.observer)),
        );
    }

    fn api_key_header(&self) -> Vec<(&'static str, Option<&'static str>)> {
        vec![(GOOG_API_KEY_HEADER, Some(API_KEY))]
    }

    fn expect_request(&self, body: &str, response: &str, code: u16) {
        let headers = self.api_key_header();
        self.network.expect_request_and_simulate_response(
            READ_ALOUD_SERVER_URL,
            &headers,
            body,
            response,
            code,
        );
    }
}

#[test]
fn get_audio_data_succeeds() {
    let fixture = Fixture::new();
    let input_text = "Hi.";
    let rate = 1.0;
    fixture.get_audio_data(input_text, rate);
    fixture.run_until_idle();

    let expected_body = create_correct_request(input_text, rate);
    // The output is arbitrary. It is encoded into the fake response, and the
    // real server sends the audio data back as a base64 encoded JSON string.
    let expected_output = [1u8, 2, 5];
    fixture.expect_request(
        &expected_body,
        &create_server_response(&expected_output),
        200,
    );
    fixture.run_until_idle();

    // We only get the data after the server's response.
    let (error, audio_data, timing_data) = unpack_result(fixture.observer.get_next_response());
    assert_eq!(error, None);
    assert_eq!(audio_data, expected_output);
    // The timing data is hardcoded in `kTemplateResponse`.
    assert_eq!(timing_data.len(), 2);
    assert_eq!(timing_data[0].text, "test1");
    assert_eq!(timing_data[0].time_offset, "0.01s");
    assert_eq!(timing_data[0].duration, "0.14s");
    assert_eq!(timing_data[0].text_offset, 0);
    assert_eq!(timing_data[1].text, "test2");
    assert_eq!(timing_data[1].time_offset, "0.16s");
    assert_eq!(timing_data[1].duration, "0.17s");
    assert_eq!(timing_data[1].text_offset, 6);
}

#[test]
fn get_audio_data_ignores_whitespaces_at_start() {
    let fixture = Fixture::new();
    let input_text = "    test1 test2";
    let input_text_trimmed = "test1 test2";
    let rate = 1.0;
    fixture.get_audio_data(input_text, rate);
    fixture.run_until_idle();

    let expected_body = create_correct_request(input_text_trimmed, rate);
    let expected_output = [1u8, 2, 5];
    fixture.expect_request(
        &expected_body,
        &create_server_response(&expected_output),
        200,
    );
    fixture.run_until_idle();

    let (_, _, timing_data) = unpack_result(fixture.observer.get_next_response());
    // The text offset will be compensated with whitespaces.
    assert_eq!(timing_data[0].text, "test1");
    assert_eq!(timing_data[0].text_offset, 4);
    assert_eq!(timing_data[1].text, "test2");
    assert_eq!(timing_data[1].text_offset, 10);
}

#[test]
fn get_audio_data_succeeds_with_faster_rate() {
    let fixture = Fixture::new();
    let input_text = "Rate will be capped to kMaxRate";
    let rate = MAX_RATE + 1.0;
    fixture.get_audio_data(input_text, rate);
    fixture.run_until_idle();

    let expected_body = create_correct_request(input_text, MAX_RATE);
    let expected_output = [1u8, 2, 5];
    fixture.expect_request(
        &expected_body,
        &create_server_response(&expected_output),
        200,
    );
    fixture.run_until_idle();

    let (_, audio_data, _) = unpack_result(fixture.observer.get_next_response());
    assert_eq!(audio_data, expected_output);
}

#[test]
fn get_audio_data_succeeds_with_slower_rate() {
    let fixture = Fixture::new();
    let input_text = "Rate will be floored to kMinRate";
    let rate = MIN_RATE - 0.1;
    fixture.get_audio_data(input_text, rate);
    fixture.run_until_idle();

    let expected_body = create_correct_request(input_text, MIN_RATE);
    let expected_output = [1u8, 2, 5];
    fixture.expect_request(
        &expected_body,
        &create_server_response(&expected_output),
        200,
    );
    fixture.run_until_idle();

    let (_, audio_data, _) = unpack_result(fixture.observer.get_next_response());
    assert_eq!(audio_data, expected_output);
}

#[test]
fn get_audio_data_with_long_utterance() {
    let fixture = Fixture::new();
    let input_text = "Sent 1. Hello world!";
    let rate = 1.0;
    // Sets the limit to cover the first sentence and every words in the second
    // sentence.
    fixture.tts.set_char_limit_per_request_for_testing(8);
    fixture.get_audio_data(input_text, rate);
    fixture.run_until_idle();

    let expected_output = [1u8, 2, 5];
    let response = create_server_response(&expected_output);

    // The first request contains the first sentence.
    fixture.expect_request(&create_correct_request("Sent 1. ", rate), &response, 200);
    fixture.run_until_idle();

    // The second request contains the first word in the second sentence.
    fixture.expect_request(&create_correct_request("Hello", rate), &response, 200);
    fixture.run_until_idle();

    // The third request contains the second word in the second sentence.
    fixture.expect_request(&create_correct_request(" world!", rate), &response, 200);
    fixture.run_until_idle();
}

#[test]
fn empty_utterance_error() {
    let fixture = Fixture::new();
    fixture.get_audio_data("", 1.0);
    fixture.run_until_idle();

    // The over length request is terminated before it is sent to the server.
    let (error, audio_data, timing_data) = unpack_result(fixture.observer.get_next_response());
    assert_eq!(error, Some(TtsRequestError::kEmptyUtterance));
    assert!(audio_data.is_empty());
    assert!(timing_data.is_empty());
}

#[test]
fn override_request() {
    let fixture = Fixture::new();
    let input_text = "request";
    let rate = 1.0;
    fixture.get_audio_data(input_text, rate);
    fixture.run_until_idle();

    // The second request, which has a new observer, comes in before the server
    // replies to the first one.
    let second_observer = Rc::new(TestObserver::new());
    fixture.tts.get_audio_data(
        TtsRequest {
            utterance: input_text.to_string(),
            rate,
            voice: None,
            lang: None,
        },
        bind_observer(Rc::clone(&second_observer)),
    );
    fixture.run_until_idle();

    // Assume the server replies to the requests in sequence.
    let expected_body = create_correct_request(input_text, rate);
    let expected_output = [1u8, 2, 5];
    let response = create_server_response(&expected_output);
    fixture.expect_request(&expected_body, &response, 200);
    fixture.run_until_idle();

    // Assume the server replies same message to both requests.
    fixture.expect_request(&expected_body, &response, 200);
    fixture.run_until_idle();

    // The first request gets an error message.
    let (error_first_request, audio_data_first_request, timing_data_first_request) =
        unpack_result(fixture.observer.get_next_response());
    assert_eq!(error_first_request, Some(TtsRequestError::kRequestOverride));
    assert_eq!(timing_data_first_request.len(), 0);
    assert_eq!(audio_data_first_request.len(), 0);

    // The second request gets the data.
    let (_, audio_data_second_request, _) = unpack_result(second_observer.get_next_response());
    assert_eq!(audio_data_second_request, expected_output);
}

#[test]
fn server_error() {
    let fixture = Fixture::new();
    let input_text = "Hi.";
    let rate = 1.0;
    fixture.get_audio_data(input_text, rate);
    fixture.run_until_idle();

    let expected_body = create_correct_request(input_text, rate);
    fixture.expect_request(&expected_body, "", 500);
    fixture.run_until_idle();

    // We only get the data after the server's response.
    let (error, _, _) = unpack_result(fixture.observer.get_next_response());
    assert_eq!(error, Some(TtsRequestError::kServerError));
}

#[test]
fn json_decoding_error() {
    let fixture = Fixture::new();
    let input_text = "Hi.";
    let rate = 1.0;
    fixture.get_audio_data(input_text, rate);
    fixture.run_until_idle();

    let expected_body = create_correct_request(input_text, rate);
    let response = r"[{some wired response";
    fixture.expect_request(&expected_body, response, 200);
    fixture.run_until_idle();

    let (error, _, _) = unpack_result(fixture.observer.get_next_response());
    assert_eq!(error, Some(TtsRequestError::kReceivedUnexpectedData));
}
