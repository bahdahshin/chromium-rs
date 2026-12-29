// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of `net/spdy/spdy_log_util.h` and `net/spdy/spdy_log_util.cc`:
//! the values that the NetLog gets from HTTP/2 GOAWAY frames and header blocks.
//!
//! The C++ `quiche::HttpHeaderBlock` is not in any crate. Its entries are taken
//! as a slice of (name, value) pairs, in the order in which the header block
//! iterates over them.

use chromium_base::value::{Dict, List, Value};
use net_http_s1::http_log_util::{elide_header_value_for_net_log, SplitAuthChallenge};
use net_log_s1::net_log_capture_mode::{net_log_capture_includes_sensitive, NetLogCaptureMode};
use net_log_s1::net_log_values::net_log_string_value;

/// `ElideGoAwayDebugDataForNetLog`. The debug data is kept only when the
/// capture mode includes sensitive values. Otherwise it is replaced by
/// `[N bytes were stripped]`.
pub fn elide_go_away_debug_data_for_net_log(
    capture_mode: NetLogCaptureMode,
    debug_data: &[u8],
) -> Value {
    if net_log_capture_includes_sensitive(capture_mode) {
        return net_log_string_value(debug_data);
    }
    let stripped = format!("[{} bytes were stripped]", debug_data.len());
    net_log_string_value(stripped.as_bytes())
}

/// `ElideHttpHeaderBlockForNetLog`: one string per header, `name: value`, with
/// the value elided for the capture mode.
pub fn elide_http_header_block_for_net_log(
    headers: &[(&[u8], &[u8])],
    capture_mode: NetLogCaptureMode,
    split_challenge: SplitAuthChallenge,
) -> List {
    headers
        .iter()
        .map(|(key, value)| {
            let elided = elide_header_value_for_net_log(capture_mode, key, value, split_challenge);
            let mut line = Vec::with_capacity(key.len() + 2 + elided.len());
            line.extend_from_slice(key);
            line.extend_from_slice(b": ");
            line.extend_from_slice(&elided);
            net_log_string_value(&line)
        })
        .collect()
}

/// `HttpHeaderBlockNetLogParams`: the event parameters, with the headers under
/// the key `headers`.
pub fn http_header_block_net_log_params(
    headers: &[(&[u8], &[u8])],
    capture_mode: NetLogCaptureMode,
    split_challenge: SplitAuthChallenge,
) -> Dict {
    let mut dict = Dict::new();
    dict.insert(
        "headers".to_owned(),
        Value::List(elide_http_header_block_for_net_log(
            headers,
            capture_mode,
            split_challenge,
        )),
    );
    dict
}

#[cfg(test)]
mod tests {
    use super::*;
    use net_http_s1::http_log_util::AuthChallengeParts;

    /// The header values in these tests are not auth challenges, so the
    /// splitter is never asked for parts.
    fn split_nothing(_challenge: &[u8]) -> AuthChallengeParts {
        AuthChallengeParts::default()
    }

    fn string_of(value: &Value) -> &str {
        match value {
            Value::String(text) => text,
            other => panic!("the value should be a string, not {other:?}"),
        }
    }

    fn elide_go_away_as_string(capture_mode: NetLogCaptureMode, debug_data: &[u8]) -> String {
        let value = elide_go_away_debug_data_for_net_log(capture_mode, debug_data);
        string_of(&value).to_owned()
    }

    fn list_strings(list: &List) -> Vec<String> {
        list.iter()
            .map(|value| string_of(value).to_owned())
            .collect()
    }

    fn sample_headers() -> Vec<(&'static [u8], &'static [u8])> {
        // Insertion order, which the header block keeps.
        vec![(b"foo", b"bar"), (b"cookie", b"name=value")]
    }

    #[test]
    fn test_elide_go_away_debug_data_for_net_log() {
        // Only elide for appropriate log level.
        assert_eq!(
            "[6 bytes were stripped]",
            elide_go_away_as_string(NetLogCaptureMode::Default, b"foobar")
        );
        assert_eq!(
            "foobar",
            elide_go_away_as_string(NetLogCaptureMode::IncludeSensitive, b"foobar")
        );
        assert_eq!(
            "%ESCAPED:\u{200B} %FE%FF",
            elide_go_away_as_string(NetLogCaptureMode::IncludeSensitive, b"\xfe\xff")
        );
    }

    #[test]
    fn test_elide_http_header_block_for_net_log() {
        let headers = sample_headers();
        let list = elide_http_header_block_for_net_log(
            &headers,
            NetLogCaptureMode::Default,
            split_nothing,
        );
        assert_eq!(2, list.len());
        assert_eq!(
            vec!["foo: bar", "cookie: [10 bytes were stripped]"],
            list_strings(&list)
        );

        let list = elide_http_header_block_for_net_log(
            &headers,
            NetLogCaptureMode::IncludeSensitive,
            split_nothing,
        );
        assert_eq!(2, list.len());
        assert_eq!(vec!["foo: bar", "cookie: name=value"], list_strings(&list));
    }

    #[test]
    fn test_http_header_block_net_log_params() {
        let headers = sample_headers();
        let dict =
            http_header_block_net_log_params(&headers, NetLogCaptureMode::Default, split_nothing);
        assert_eq!(1, dict.len());
        let Some(Value::List(header_list)) = dict.get("headers") else {
            panic!("the headers should be a list");
        };
        assert_eq!(2, header_list.len());
        assert_eq!(
            vec!["foo: bar", "cookie: [10 bytes were stripped]"],
            list_strings(header_list)
        );

        let dict = http_header_block_net_log_params(
            &headers,
            NetLogCaptureMode::IncludeSensitive,
            split_nothing,
        );
        assert_eq!(1, dict.len());
        let Some(Value::List(header_list)) = dict.get("headers") else {
            panic!("the headers should be a list");
        };
        assert_eq!(
            vec!["foo: bar", "cookie: name=value"],
            list_strings(header_list)
        );
    }

    /// Regression test for https://crbug.com/800282.
    #[test]
    fn test_elide_http_header_block_for_net_log_with_non_utf8_characters() {
        let headers: Vec<(&[u8], &[u8])> = vec![
            (b"foo", b"bar\x81"),
            (b"O\xe2", b"bar"),
            (b"\xde\xad", b"\xbe\xef"),
        ];
        let list = elide_http_header_block_for_net_log(
            &headers,
            NetLogCaptureMode::Default,
            split_nothing,
        );
        assert_eq!(3, list.len());
        assert_eq!(
            vec![
                "%ESCAPED:\u{200B} foo: bar%81",
                "%ESCAPED:\u{200B} O%E2: bar",
                "%ESCAPED:\u{200B} %DE%AD: %BE%EF",
            ],
            list_strings(&list)
        );
    }
}
