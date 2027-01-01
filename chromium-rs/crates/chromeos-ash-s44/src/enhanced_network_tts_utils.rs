// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/enhanced_network_tts/enhanced_network_tts_utils.{h,cc}`.

use chromium_base::strings::base64_decode;
use chromium_base::value::{Dict, List, Value};
use chromium_mojom::chromeos::ash::components::enhanced_network_tts::mojom::enhanced_network_tts::{
    TimingInfo, TtsData, TtsRequest, TtsRequestError, TtsResponse,
};
use chromeos_ash_s10::enhanced_network_tts_constants::{
    MAX_RATE, MIN_RATE, SPEECH_FACTOR_PATH, TEXT_PARTS_PATH, VOICE_CRITERIA_AND_SELECTIONS_PATH,
    FORCE_LANGUAGE_PATH, DEFAULT_VOICE_KEY, LANGUAGE_KEY, SELECTION_KEY, CRITERIA_KEY,
};
use ui_accessibility_s3::ax_text_utils::{get_sentence_end_offsets, get_word_end_offsets, TextBreaks};

/// `ConvertOffsetsToIndexes`: the offsets point to the index after the end of
/// each break, so each one is moved back by one.
fn convert_offsets_to_indexes(offsets: Vec<i32>) -> Vec<i64> {
    offsets.into_iter().map(|end| i64::from(end) - 1).collect()
}

/// `ClampRateToLimits`: the server takes rates from 0.3 to 4.0 in steps of 0.1.
/// The rate is truncated to one decimal digit, as the C++ does with `int`.
fn clamp_rate_to_limits(rate: f32) -> f32 {
    let clamped_rate = rate.clamp(MIN_RATE, MAX_RATE);
    // Truncation of NaN gives 0 here; the C++ conversion is undefined for NaN.
    ((clamped_rate * 10.0) as i32) as f32 / 10.0
}

/// `base::DictValue::SetByDottedPath`. Missing intermediate dictionaries are
/// created, and an intermediate value that is not a dictionary is replaced.
fn set_by_dotted_path(dict: &mut Dict, path: &str, value: Value) {
    let keys: Vec<&str> = path.split('.').collect();
    set_by_keys(dict, &keys, value);
}

fn set_by_keys(dict: &mut Dict, keys: &[&str], value: Value) {
    match keys {
        [] => {}
        [last] => {
            dict.insert((*last).to_string(), value);
        }
        [first, rest @ ..] => {
            let entry = dict
                .entry((*first).to_string())
                .or_insert_with(|| Value::Dict(Dict::new()));
            if !matches!(entry, Value::Dict(_)) {
                *entry = Value::Dict(Dict::new());
            }
            if let Value::Dict(inner) = entry {
                set_by_keys(inner, rest, value);
            }
        }
    }
}

/// The value at a dotted path in a dictionary (`FindByDottedPath`).
fn find_by_dotted_path<'a>(dict: &'a Dict, path: &str) -> Option<&'a Value> {
    let mut keys = path.split('.');
    let first = keys.next()?;
    keys.try_fold(dict.get(first)?, |value, key| value.as_dict()?.get(key))
}

/// `FormatJsonRequest`: the JSON body that the ReadAloud server accepts.
pub fn format_json_request(tts_request: TtsRequest) -> String {
    let mut request = Dict::new();

    // The utterance is sent as {'text': {'text_parts': [<utterance>]} }.
    let text_parts = vec![Value::String(tts_request.utterance)];
    set_by_dotted_path(&mut request, TEXT_PARTS_PATH, Value::List(text_parts));

    // Speech rate. See https://goto.google.com/readaloud-proto for the format.
    let rate = clamp_rate_to_limits(tts_request.rate);
    set_by_dotted_path(
        &mut request,
        SPEECH_FACTOR_PATH,
        Value::Double(f64::from(rate)),
    );

    // The voice and language have to be set together to be valid.
    if let (Some(voice), Some(lang)) = (tts_request.voice, tts_request.lang) {
        // Force the server to produce audio based on the current lang.
        set_by_dotted_path(
            &mut request,
            FORCE_LANGUAGE_PATH,
            Value::String(lang.clone()),
        );

        // Produce 'voice_criteria_and_selections'.
        let mut selection = Dict::new();
        selection.insert(DEFAULT_VOICE_KEY.to_string(), Value::String(voice));
        let mut criteria = Dict::new();
        criteria.insert(LANGUAGE_KEY.to_string(), Value::String(lang));
        let mut voice_selection = Dict::new();
        voice_selection.insert(SELECTION_KEY.to_string(), Value::Dict(selection));
        voice_selection.insert(CRITERIA_KEY.to_string(), Value::Dict(criteria));
        let voice_criteria_and_selections: List = vec![Value::Dict(voice_selection)];
        set_by_dotted_path(
            &mut request,
            VOICE_CRITERIA_AND_SELECTIONS_PATH,
            Value::List(voice_criteria_and_selections),
        );
    }

    Value::Dict(request).to_json()
}

/// `FindTextBreaks`: the indexes where the utterance is cut into pieces that
/// are at most `length_limit` characters long, as the C++ does.
///
/// The word and sentence ends come from `breaks`, which the caller supplies
/// (ICU's break iterator in Chromium). The `utterance` must not start with
/// whitespace.
///
/// # Panics
///
/// Panics if `length_limit` is not positive, or if a break index does not fit
/// in a `u16`. The C++ checks both with `DCHECK_GT` and `checked_cast`.
pub fn find_text_breaks(breaks: &dyn TextBreaks, utterance: &[u16], length_limit: i32) -> Vec<u16> {
    let mut result: Vec<u16> = Vec::new();
    debug_assert!(length_limit > 0);

    if utterance.is_empty() {
        return result;
    }

    // The input utterance must be pre-trimmed so that it does not start with
    // whitespace. The ICU break iterator does not work well with text that
    // has whitespace at the start.
    debug_assert!(!char::from_u32(u32::from(utterance[0])).is_some_and(char::is_whitespace));

    let utterance_length = utterance.len() as i64;
    let length_limit = i64::from(length_limit);
    if utterance_length <= length_limit {
        // The C++ converts the value to uint16_t without a check.
        result.push((utterance_length - 1) as u16);
        return result;
    }

    if length_limit == 1 {
        for i in 1..utterance_length {
            result.push(checked_u16(i));
        }
        return result;
    }

    let sentence_ends = convert_offsets_to_indexes(get_sentence_end_offsets(breaks, utterance));
    let word_ends = convert_offsets_to_indexes(get_word_end_offsets(breaks, utterance));

    let mut cur_word_end_index = 0usize;
    let mut cur_sentence_end_index = 0usize;

    let mut text_start: i64;
    let mut text_end: i64 = -1;

    // Search for the end of each text piece while the end of the last piece is
    // before the last index of the utterance.
    while text_end < utterance_length - 1 {
        // The start of the current text piece is the end of the last piece plus one.
        text_start = text_end + 1;

        // Find the sentence end that is within |length_limit| of |text_start|.
        while cur_sentence_end_index < sentence_ends.len()
            && sentence_ends[cur_sentence_end_index] - text_start < length_limit
        {
            // Update |text_end| if this sentence end is past the prior |text_end|.
            text_end = text_end.max(sentence_ends[cur_sentence_end_index]);
            cur_sentence_end_index += 1;
        }
        // A sentence end ends this piece, so search again from there.
        if text_end >= text_start {
            result.push(checked_u16(text_end));
            continue;
        }

        // The sentence is longer than |length_limit|. Look for a word end that
        // is within |length_limit| of |text_start|.
        while cur_word_end_index < word_ends.len()
            && word_ends[cur_word_end_index] - text_start < length_limit
        {
            text_end = text_end.max(word_ends[cur_word_end_index]);
            cur_word_end_index += 1;
        }
        // A word end ends this piece, so search again from there.
        if text_end >= text_start {
            result.push(checked_u16(text_end));
            continue;
        }

        // No sentence end or word end: cut at |length_limit| or at the end of
        // the utterance. The current word is longer than |length_limit|.
        text_end = (text_start + length_limit - 1).min(utterance_length - 1);
        result.push(checked_u16(text_end));
    }

    result
}

/// `checked_cast<uint16_t>`: the C++ checks the range with a CHECK.
fn checked_u16(value: i64) -> u16 {
    match u16::try_from(value) {
        Ok(v) => v,
        Err(_) => panic!("break index {value} does not fit in uint16_t"),
    }
}

/// `GetResultOnError`: a response that holds only the error code.
pub fn get_result_on_error(error_code: TtsRequestError) -> TtsResponse {
    TtsResponse::ErrorCode(error_code)
}

/// `UnpackJsonResponse`: reads the JSON of one server response that starts at
/// `start_index` in the original utterance. `is_last_request` is set when this
/// is the last JSON data expected.
pub fn unpack_json_response(
    list_data: &List,
    start_index: i32,
    is_last_request: bool,
) -> TtsResponse {
    // With n input texts the list has 1 + 2n items. The first is "metadata",
    // then each text has a dictionary for "text" and one for "audio". Only one
    // input text is sent, so the list has three items.
    if list_data.len() != 3 {
        return get_result_on_error(TtsRequestError::kReceivedUnexpectedData);
    }

    // Decode the timing information from the "text" dictionary.
    let Some(text_dict) = list_data[1].as_dict() else {
        return get_result_on_error(TtsRequestError::kReceivedUnexpectedData);
    };
    let Some(timing_info_list) =
        find_by_dotted_path(text_dict, "text.timingInfo").and_then(Value::as_list)
    else {
        return get_result_on_error(TtsRequestError::kReceivedUnexpectedData);
    };

    let mut time_info: Vec<TimingInfo> = Vec::new();
    for (i, timing_info_value) in timing_info_list.iter().enumerate() {
        let Some(timing_info) = timing_info_value.as_dict() else {
            return get_result_on_error(TtsRequestError::kReceivedUnexpectedData);
        };
        let text = find_by_dotted_path(timing_info, "text").and_then(Value::as_str);
        let time_offset = find_by_dotted_path(timing_info, "location.timeLocation.timeOffset")
            .and_then(Value::as_str);
        let duration = find_by_dotted_path(timing_info, "location.timeLocation.duration")
            .and_then(Value::as_str);
        // If the first item has no text offset, the offset is 0. If the first
        // item starts with whitespace, the server sends the offset.
        let mut text_offset = find_by_dotted_path(timing_info, "location.textLocation.offset")
            .and_then(Value::as_int);
        if text_offset.is_none() && i == 0 {
            text_offset = Some(0);
        }

        let (Some(text), Some(text_offset), Some(time_offset), Some(duration)) =
            (text, text_offset, time_offset, duration)
        else {
            continue;
        };
        // The offset is compensated with the start index of this TtsData. The
        // C++ adds with `int`, and converts the sum to uint32_t.
        time_info.push(TimingInfo {
            text: text.to_string(),
            text_offset: text_offset.wrapping_add(start_index) as u32,
            time_offset: time_offset.to_string(),
            duration: duration.to_string(),
        });
    }

    // Decode the audio data from the "audio" dictionary.
    let Some(audio_dict) = list_data[2].as_dict() else {
        return get_result_on_error(TtsRequestError::kReceivedUnexpectedData);
    };
    let Some(audio_bytes) = find_by_dotted_path(audio_dict, "audio.bytes").and_then(Value::as_str)
    else {
        return get_result_on_error(TtsRequestError::kReceivedUnexpectedData);
    };
    let Some(audio) = base64_decode(audio_bytes) else {
        return get_result_on_error(TtsRequestError::kReceivedUnexpectedData);
    };

    TtsResponse::Data(TtsData {
        audio,
        time_info,
        last_data: is_last_request,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::strings::base64_encode;
    use chromium_base::value::JsonOptions;
    use third_party_api::icu::WordSegment;

    /// `kFullRequestTemplate` of the test utilities.
    fn create_correct_request_full(
        input_text: &str,
        rate: f32,
        voice_name: &str,
        lang: &str,
    ) -> String {
        format!(
            r#"{{
        "advanced_options": {{
          "audio_generation_options": {{"speed_factor": {rate:.1}}},
          "force_language": "{lang}"
        }},
        "text": {{
          "text_parts": ["{input_text}"]
        }},
        "voice_settings": {{
          "voice_criteria_and_selections": [{{
            "criteria": {{"language": "{lang}"}},
            "selection": {{"default_voice": "{voice_name}"}}
          }}]
        }}
      }}"#
        )
    }

    /// `kSimpleRequestTemplate` of the test utilities.
    fn create_correct_request(input_text: &str, rate: f32) -> String {
        format!(
            r#"{{"advanced_options": {{
          "audio_generation_options": {{"speed_factor": {rate:.1}}}
        }},
        "text": {{"text_parts": ["{input_text}"]}}}}"#
        )
    }

    /// `kTemplateResponse` of the test utilities, with the encoded audio.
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

    /// `HasOneDecimalDigit`.
    fn has_one_decimal_digit(rate: Option<f64>) -> bool {
        match rate {
            None => false,
            Some(rate) => ((rate * 10.0) as i64 as f64 - rate * 10.0).abs() < 0.000001,
        }
    }

    /// `base::DictValue::RemoveByDottedPath`.
    fn remove_by_keys(dict: &mut Dict, keys: &[&str]) {
        match keys {
            [] => {}
            [last] => {
                dict.remove(*last);
            }
            [first, rest @ ..] => {
                if let Some(Value::Dict(inner)) = dict.get_mut(*first) {
                    remove_by_keys(inner, rest);
                }
            }
        }
    }

    /// `AreRequestsEqual`: the speech rates are compared with one decimal digit,
    /// and the rest of the two requests must be equal.
    fn are_requests_equal(json_a: &str, json_b: &str) -> bool {
        let options = JsonOptions::CHROMIUM_EXTENSIONS;
        let (Some(Value::Dict(mut dict_a)), Some(Value::Dict(mut dict_b))) = (
            Value::from_json_with(json_a, options),
            Value::from_json_with(json_b, options),
        ) else {
            return false;
        };

        let rate_a = find_by_dotted_path(&dict_a, SPEECH_FACTOR_PATH).and_then(Value::as_double);
        let rate_b = find_by_dotted_path(&dict_b, SPEECH_FACTOR_PATH).and_then(Value::as_double);
        // Speech rates should have only one decimal digit.
        if !has_one_decimal_digit(rate_a) || !has_one_decimal_digit(rate_b) {
            return false;
        }
        let (Some(rate_a), Some(rate_b)) = (rate_a, rate_b) else {
            return false;
        };
        if (rate_a - rate_b).abs() > 0.000001 {
            return false;
        }

        // Compare the dictionaries without the speech rates.
        let keys: Vec<&str> = SPEECH_FACTOR_PATH.split('.').collect();
        remove_by_keys(&mut dict_a, &keys);
        remove_by_keys(&mut dict_b, &keys);
        dict_a == dict_b
    }

    fn request(utterance: &str, rate: f32, voice: Option<&str>, lang: Option<&str>) -> TtsRequest {
        TtsRequest {
            utterance: utterance.to_string(),
            rate,
            voice: voice.map(str::to_string),
            lang: lang.map(str::to_string),
        }
    }

    fn is_letter_or_digit(c: u16) -> bool {
        char::from_u32(u32::from(c)).is_some_and(char::is_alphanumeric)
    }

    /// Stands in for ICU's word and sentence break iterators for the ASCII text
    /// of `FindTextBreaks`. A word is a run of letters and digits. A sentence
    /// ends after `.`, `!` or `?` and the spaces that follow it, which is where
    /// ICU breaks these sentences.
    struct RuleBreaks;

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

    #[test]
    fn find_text_breaks_cases() {
        let breaks = RuleBreaks;
        let text = |s: &str| -> Vec<u16> { s.encode_utf16().collect() };

        let empty: Vec<u16> = Vec::new();
        assert_eq!(find_text_breaks(&breaks, &empty, 10), Vec::<u16>::new());

        let utterance = text("utterance is shorter than length_limit");
        assert_eq!(find_text_breaks(&breaks, &utterance, 1000), vec![37]);

        let utterance = text("limit is 1");
        assert_eq!(
            find_text_breaks(&breaks, &utterance, 1),
            vec![1, 2, 3, 4, 5, 6, 7, 8, 9]
        );

        // Index ref: 012345678901234
        // 3 = word end of "Sent", 7 = first sentence end, 11 = word end of
        // "Sent", 14 = second sentence end.
        let utterance = text("Sent 1! Sent 2!");
        assert_eq!(find_text_breaks(&breaks, &utterance, 4), vec![3, 7, 11, 14]);

        // Index ref: 01234567890123456789012
        // 7 = first sentence end, 15 = second, 22 = third.
        let utterance = text("Sent 1! Sent 2. Sent 3!");
        assert_eq!(find_text_breaks(&breaks, &utterance, 8), vec![7, 15, 22]);

        // Index ref: 01234567890123456
        // 2 = over the limit at 'n', 5 = word end of "1", 7 = first sentence
        // end, 10 = over the limit at 'n', 11 = word end of "Sent", 14 = over
        // the limit at 'w', 16 = second sentence end.
        let utterance = text("Sent 1! Sent two!");
        assert_eq!(
            find_text_breaks(&breaks, &utterance, 3),
            vec![2, 5, 7, 10, 11, 14, 16]
        );
    }

    #[test]
    fn format_json_request() {
        let utterance = "Hello, World!";
        let rate = 1.0;
        let voice = "test_name";
        let language = "en-US";
        let expected_text = create_correct_request_full(utterance, rate, voice, language);
        let formatted_text =
            super::format_json_request(request(utterance, rate, Some(voice), Some(language)));
        assert!(are_requests_equal(&formatted_text, &expected_text));
    }

    #[test]
    fn format_json_request_with_utterance_only() {
        let utterance = "Hello, World!";
        let rate = 1.0;
        let expected_text = create_correct_request(utterance, rate);
        let formatted_text = super::format_json_request(request(utterance, rate, None, None));
        assert!(are_requests_equal(&formatted_text, &expected_text));
    }

    #[test]
    fn format_json_request_with_quotes() {
        let quotes = "Hello, \"World!\"";
        let quotes_for_template = r#"Hello, \"World!\""#;
        let rate = 1.0;
        let expected_text = create_correct_request(quotes_for_template, rate);
        let formatted_text = super::format_json_request(request(quotes, rate, None, None));
        assert!(are_requests_equal(&formatted_text, &expected_text));
    }

    #[test]
    #[allow(clippy::excessive_precision)]
    fn format_json_request_with_different_rates() {
        let mut utterance = "Rate will be capped to kMaxRate";
        let mut rate = MAX_RATE + 1.0;
        let mut expected_text = create_correct_request(utterance, MAX_RATE);
        let mut formatted_text = super::format_json_request(request(utterance, rate, None, None));
        assert!(are_requests_equal(&formatted_text, &expected_text));

        utterance = "Rate will be floored to kMinRate";
        rate = MIN_RATE - 0.1;
        expected_text = create_correct_request(utterance, MIN_RATE);
        formatted_text = super::format_json_request(request(utterance, rate, None, None));
        assert!(are_requests_equal(&formatted_text, &expected_text));

        utterance = "Rate has precision of 0.1";
        rate = 3.5111111;
        expected_text = create_correct_request(utterance, 3.5);
        formatted_text = super::format_json_request(request(utterance, rate, None, None));
        assert!(are_requests_equal(&formatted_text, &expected_text));
    }

    #[test]
    fn get_result_on_error() {
        for code in [
            TtsRequestError::kReceivedUnexpectedData,
            TtsRequestError::kServerError,
            TtsRequestError::kRequestOverride,
            TtsRequestError::kEmptyUtterance,
        ] {
            assert_eq!(
                super::get_result_on_error(code),
                TtsResponse::ErrorCode(code)
            );
        }
    }

    fn parse_list(text: &str) -> List {
        match Value::from_json_with(text, JsonOptions::CHROMIUM_EXTENSIONS) {
            Some(Value::List(list)) => list,
            _ => panic!("test input is not a JSON list"),
        }
    }

    fn data_of(response: TtsResponse) -> TtsData {
        match response {
            TtsResponse::Data(data) => data,
            TtsResponse::ErrorCode(code) => panic!("unexpected error {code:?}"),
        }
    }

    #[test]
    fn unpack_json_response_succeed() {
        let response_data = [1u8, 2, 5];
        let server_response = create_server_response(&response_data);
        let json = parse_list(&server_response);

        let data = data_of(unpack_json_response(&json, 0, true));
        assert_eq!(data.audio, vec![1, 2, 5]);
        assert!(data.last_data);
        assert_eq!(data.time_info[0].text_offset, 0);

        let data = data_of(unpack_json_response(&json, 4, true));
        assert_eq!(data.audio, vec![1, 2, 5]);
        assert!(data.last_data);
        assert_eq!(data.time_info[0].text_offset, 4);

        let data = data_of(unpack_json_response(&json, 4, false));
        assert_eq!(data.audio, vec![1, 2, 5]);
        assert!(!data.last_data);
        assert_eq!(data.time_info[0].text_offset, 4);
    }

    #[test]
    fn unpack_json_response_fails_with_wrong_response_format() {
        let json = parse_list("[{}, {}, {}]");
        assert_eq!(
            unpack_json_response(&json, 0, true),
            TtsResponse::ErrorCode(TtsRequestError::kReceivedUnexpectedData)
        );
    }

    #[test]
    fn unpack_json_response_fails_with_wrong_data_format() {
        // The audio is not valid base64, so the response is rejected.
        let template = create_server_response(&[]);
        let encoded_response = template.replace("\"bytes\": \"\"", "\"bytes\": \"a b\"");
        let json = parse_list(&encoded_response);
        assert_eq!(
            unpack_json_response(&json, 0, true),
            TtsResponse::ErrorCode(TtsRequestError::kReceivedUnexpectedData)
        );
    }
}
