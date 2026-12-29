// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/tracing/public/cpp/trace_json_event_parser.{h,cc}`: a
//! parser for the stream of JSON trace events that Perfetto's `ExportJson`
//! writes. The stream is cut into fragments of any size. Each complete event
//! object is returned as soon as the newline that ends its line arrives.
//!
//! Differences from the C++:
//! - The input is bytes (`&[u8]`), as the C++ `std::string_view` is. Bytes that
//!   are not UTF-8 are replaced by U+FFFD before the JSON is read, as
//!   `JSON_REPLACE_INVALID_CHARACTERS` does.
//! - `chromium_base::value` has no option that replaces an unpaired surrogate
//!   escape (`\uD800`). This module replaces such escapes with `\uFFFD` in the
//!   text, before the reader sees it. The reader then accepts them as U+FFFD,
//!   as the C++ reader does with the option.
//! - The `LOG(WARNING)` messages are not written.

use chromium_base::value::{Dict, JsonOptions, Value};

/// `TraceJsonEventParser::kDefaultMaxBufferSize`: 16 MB.
pub const DEFAULT_MAX_BUFFER_SIZE: usize = 16 * 1024 * 1024;

/// `tracing::TraceJsonEventParser`.
#[derive(Debug)]
pub struct TraceJsonEventParser {
    /// `max_buffer_size_`.
    max_buffer_size: usize,
    /// `data_`: the bytes after the last newline, which are not parsed yet.
    data: Vec<u8>,
    /// `corrupted_`: set once the stream is malformed, until `reset`.
    corrupted: bool,
}

impl Default for TraceJsonEventParser {
    fn default() -> Self {
        Self::new()
    }
}

impl TraceJsonEventParser {
    /// `TraceJsonEventParser()`, with the default buffer size.
    pub fn new() -> Self {
        Self::with_max_buffer_size(DEFAULT_MAX_BUFFER_SIZE)
    }

    /// `TraceJsonEventParser(size_t max_buffer_size)`.
    pub fn with_max_buffer_size(max_buffer_size: usize) -> Self {
        Self {
            max_buffer_size,
            data: Vec::new(),
            corrupted: false,
        }
    }

    /// `Append`. Appends the next raw stream fragment and returns the events
    /// that are complete, which are all the events before the last `'\n'`.
    /// Returns nothing if no newline was seen yet, or if the stream became
    /// malformed.
    pub fn append(&mut self, fragment: &[u8]) -> Vec<Dict> {
        if self.corrupted || fragment.is_empty() {
            return Vec::new();
        }

        // The invariant `data.len() <= max_buffer_size` holds here.
        if fragment.len() > self.max_buffer_size.saturating_sub(self.data.len()) {
            self.mark_corrupted();
            return Vec::new();
        }

        let Some(last_newline) = fragment.iter().rposition(|&byte| byte == b'\n') else {
            self.data.extend_from_slice(fragment);
            return Vec::new();
        };

        // Perfetto's ExportJson writes each event on one line and separates the
        // events with ",\n". Splitting only at '\n' keeps the JSON lexing away
        // from the untrusted bytes. The batch before the newline ends with a
        // trailing comma, which is allowed only here, mid-stream.
        let mut json_array = Vec::with_capacity(self.data.len() + last_newline + 2);
        json_array.push(b'[');
        json_array.extend_from_slice(&self.data);
        json_array.extend_from_slice(&fragment[..last_newline]);
        json_array.push(b']');

        // Replace `data` rather than clearing it, as the C++ does, so that a
        // large incomplete event does not keep its capacity.
        self.data = fragment[last_newline + 1..].to_vec();

        self.parse_json_array(&json_array, /*allow_trailing_comma=*/ true)
    }

    /// `Flush`. Parses the events that are left at the end of the stream. The
    /// last event has no newline after it, so it is parsed here. Clears the
    /// buffer.
    pub fn flush(&mut self) -> Vec<Dict> {
        if self.corrupted || self.data.is_empty() {
            return Vec::new();
        }

        let mut json_array = Vec::with_capacity(self.data.len() + 2);
        json_array.push(b'[');
        json_array.append(&mut self.data);
        json_array.push(b']');

        self.parse_json_array(&json_array, /*allow_trailing_comma=*/ false)
    }

    /// `Reset`. Clears the buffer and the corrupted state, for a new session.
    pub fn reset(&mut self) {
        self.data.clear();
        self.corrupted = false;
    }

    /// `ParseJsonArray`. Reads a JSON array, and returns its objects. A syntax
    /// error, or an entry that is not an object, marks the stream corrupted.
    fn parse_json_array(&mut self, json_array: &[u8], allow_trailing_comma: bool) -> Vec<Dict> {
        let text = escape_unpaired_surrogates(&String::from_utf8_lossy(json_array));
        let options = JsonOptions {
            trailing_commas: allow_trailing_comma,
            ..JsonOptions::default()
        };

        let Some(Value::List(items)) = Value::from_json_with(&text, options) else {
            self.mark_corrupted();
            return Vec::new();
        };

        let mut events = Vec::with_capacity(items.len());
        for item in items {
            let Value::Dict(dict) = item else {
                self.mark_corrupted();
                return Vec::new();
            };
            events.push(dict);
        }
        events
    }

    /// `MarkCorrupted`. Drops the buffer, and rejects the input until `reset`.
    fn mark_corrupted(&mut self) {
        self.reset();
        self.corrupted = true;
    }
}

/// Replaces each `\u` escape of a surrogate that has no pair with `\uFFFD`.
/// A pair of a high and a low surrogate is kept as it is. Other escapes, and
/// every other byte, are copied unchanged. A `\` that starts another escape
/// skips that escape, so `\\uD800` is not read as an escape.
fn escape_unpaired_surrogates(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'\\' || i + 1 >= bytes.len() {
            out.push(bytes[i]);
            i += 1;
            continue;
        }
        if bytes[i + 1] != b'u' {
            // A two-byte escape such as `\"` or `\\`.
            out.extend_from_slice(&bytes[i..i + 2]);
            i += 2;
            continue;
        }
        let Some(unit) = hex4(bytes, i + 2) else {
            out.push(bytes[i]);
            i += 1;
            continue;
        };
        match unit {
            0xD800..=0xDBFF => {
                let paired = bytes.get(i + 6..i + 8) == Some(&b"\\u"[..])
                    && hex4(bytes, i + 8).is_some_and(|low| (0xDC00..=0xDFFF).contains(&low));
                if paired {
                    out.extend_from_slice(&bytes[i..i + 12]);
                    i += 12;
                } else {
                    out.extend_from_slice(b"\\uFFFD");
                    i += 6;
                }
            }
            0xDC00..=0xDFFF => {
                out.extend_from_slice(b"\\uFFFD");
                i += 6;
            }
            _ => {
                out.extend_from_slice(&bytes[i..i + 6]);
                i += 6;
            }
        }
    }
    // Only whole escapes and whole UTF-8 sequences were copied, so the output
    // is valid UTF-8.
    String::from_utf8_lossy(&out).into_owned()
}

/// The value of the four hex digits at `start`, if there are four.
fn hex4(bytes: &[u8], start: usize) -> Option<u32> {
    let digits = bytes.get(start..start + 4)?;
    if !digits.iter().all(u8::is_ascii_hexdigit) {
        return None;
    }
    let text = std::str::from_utf8(digits).ok()?;
    u32::from_str_radix(text, 16).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn int(dict: &Dict, key: &str) -> Option<i32> {
        dict.get(key).and_then(Value::as_int)
    }

    fn string<'a>(dict: &'a Dict, key: &str) -> Option<&'a str> {
        dict.get(key).and_then(Value::as_str)
    }

    #[test]
    fn split_across_chunks_and_flush() {
        let mut parser = TraceJsonEventParser::new();

        // Mid-object split, followed by a chunk boundary right between ',' and '\n'.
        assert!(parser.append(br#"{"pid": 1, "#).is_empty());

        let batch1 = parser.append(b"\"args\": {}},\n{\"pid\": 2},");
        assert_eq!(batch1.len(), 1);
        assert_eq!(int(&batch1[0], "pid"), Some(1));

        let batch2 = parser.append(b"\n{\"pid\": 3}");
        assert_eq!(batch2.len(), 1);
        assert_eq!(int(&batch2[0], "pid"), Some(2));

        // The final event has no trailing newline and is emitted on Flush().
        let final_batch = parser.flush();
        assert_eq!(final_batch.len(), 1);
        assert_eq!(int(&final_batch[0], "pid"), Some(3));

        // Subsequent Flush() is a no-op.
        assert!(parser.flush().is_empty());
    }

    #[test]
    fn single_event_without_newline_emitted_on_flush() {
        let mut parser = TraceJsonEventParser::new();

        assert!(parser.flush().is_empty());

        assert!(parser.append(br#"{"pid": 1}"#).is_empty());
        let flushed = parser.flush();
        assert_eq!(flushed.len(), 1);
        assert_eq!(int(&flushed[0], "pid"), Some(1));
    }

    #[test]
    fn replaces_lone_unicode_surrogate() {
        let mut parser = TraceJsonEventParser::new();

        // Unpaired \uXXXX surrogate escapes from JS/DOM strings are replaced
        // with U+FFFD rather than corrupting the rest of the stream.
        let batch = parser.append(b"{\"name\":\"\\uD800\"},\n{\"name\":\"next\"}");
        assert_eq!(batch.len(), 1);
        assert_eq!(string(&batch[0], "name"), Some("\u{FFFD}"));

        let flushed = parser.flush();
        assert_eq!(flushed.len(), 1);
        assert_eq!(string(&flushed[0], "name"), Some("next"));
    }

    #[test]
    fn keeps_a_surrogate_pair() {
        let mut parser = TraceJsonEventParser::new();
        let batch = parser.append(b"{\"name\":\"\\uD83D\\uDE00\"},\n");
        assert_eq!(batch.len(), 1);
        assert_eq!(string(&batch[0], "name"), Some("\u{1F600}"));
    }

    #[test]
    fn escaped_backslash_before_u_is_not_an_escape() {
        let mut parser = TraceJsonEventParser::new();
        // The text is the characters `\\uD800`, which is an escaped backslash
        // followed by `uD800`.
        let batch = parser.append(b"{\"name\":\"\\\\uD800\"},\n");
        assert_eq!(batch.len(), 1);
        assert_eq!(string(&batch[0], "name"), Some("\\uD800"));
    }

    #[test]
    fn rejects_injection_and_latches_corrupted_until_reset() {
        let mut parser = TraceJsonEventParser::new();

        let valid = parser.append(b"{\"name\":\"ok\",\"ph\":\"I\",\"ts\":1},\n");
        assert_eq!(valid.len(), 1);

        // Malformed JSON / CDP envelope injection attempt must be rejected cleanly.
        assert!(parser
            .append(b"{}],\"method\":\"Evil.event\",\"params\":{\"x\":[{}]}},\n")
            .is_empty());

        // Subsequent valid chunks and Flush() are dropped while corrupted.
        assert!(parser.append(b"{\"name\":\"after_corrupt\"},\n").is_empty());
        assert!(parser.flush().is_empty());

        // Reset restores normal operation for the next session.
        parser.reset();
        let recovered = parser.append(b"{\"name\":\"recovered\"},\n");
        assert_eq!(recovered.len(), 1);
        assert_eq!(string(&recovered[0], "name"), Some("recovered"));
    }

    #[test]
    fn rejects_non_object_and_invalid_framing() {
        // Non-object JSON entry latches corruption.
        {
            let mut parser = TraceJsonEventParser::new();
            assert!(parser.append(b"123,\n").is_empty());
            assert!(parser.append(b"{\"name\":\"ignored\"},\n").is_empty());
        }

        // Embedded unescaped newline inside a string splits mid-event and
        // latches corruption.
        {
            let mut parser = TraceJsonEventParser::new();
            assert!(parser.append(b"{\"name\":\"bad\nline\"}").is_empty());
            assert!(parser.flush().is_empty());
            assert!(parser.append(b"{\"name\":\"ignored\"},\n").is_empty());
        }

        // Dangling trailing comma at EOF is rejected on Flush() and latches
        // corruption.
        {
            let mut parser = TraceJsonEventParser::new();
            assert!(parser.append(b"{\"name\":\"dangling\"},").is_empty());
            assert!(parser.flush().is_empty());
            assert!(parser.append(b"{\"name\":\"ignored\"},\n").is_empty());
        }
    }

    #[test]
    fn enforces_max_buffer_size() {
        let mut parser = TraceJsonEventParser::with_max_buffer_size(16);

        assert!(parser.append(b"{\"a\":\"1234").is_empty());

        // Pushing the buffered incomplete line past max_buffer_size marks the
        // stream corrupted and drops pending and subsequent data until Reset().
        assert!(parser.append(b"567890123").is_empty());
        assert!(parser.append(b"{\"a\":2},\n").is_empty());
        assert!(parser.flush().is_empty());

        parser.reset();
        let valid = parser.append(b"{\"a\":1},\n");
        assert_eq!(valid.len(), 1);
        assert_eq!(int(&valid[0], "a"), Some(1));
    }

    #[test]
    fn fragment_that_fits_exactly_is_accepted() {
        // A fragment of exactly the remaining space is not over the limit.
        let mut parser = TraceJsonEventParser::with_max_buffer_size(7);
        assert!(parser.append(b"{\"a\":1}").is_empty());
        assert_eq!(parser.flush().len(), 1);
    }

    /// The events of an export, one per line, with the separators of
    /// `ExportJson`. The names hold a newline and quotes, which are escaped.
    const EXPORTED: &str = concat!(
        r#"{"name":"thread_name","ph":"M","pid":42,"tid":7,"args":{"name":"Thread\nWithNewline"}},"#,
        "\n",
        r#"{"name":"Event\"One\"\nLine2","ph":"i","ts":1000,"pid":42,"tid":7,"args":{"detail":"line1\nline2{\"braces\"}"}},"#,
        "\n",
        r#"{"name":"EventTwo","ph":"i","ts":2000,"pid":42,"tid":7}"#,
    );

    #[test]
    fn parses_exported_events_in_any_chunk_size() {
        // The reference: the whole export as one array.
        let expected = match Value::from_json_with(&format!("[{EXPORTED}]"), JsonOptions::default())
        {
            Some(Value::List(items)) => items,
            _ => panic!("the export is not a JSON array"),
        };
        assert!(expected.len() >= 3);

        // The events the export holds: the thread name with a newline, the
        // event whose name has quotes and a newline with a detail that has
        // braces, and the plain event.
        let mut found_thread_name = false;
        let mut found_event1 = false;
        let mut found_event2 = false;
        for item in &expected {
            let Value::Dict(dict) = item else {
                panic!("an event is not a dictionary");
            };
            let args = dict.get("args").and_then(|args| match args {
                Value::Dict(args) => Some(args),
                _ => None,
            });
            match string(dict, "name") {
                Some("thread_name") => {
                    found_thread_name =
                        args.and_then(|args| string(args, "name")) == Some("Thread\nWithNewline");
                }
                Some("Event\"One\"\nLine2") => {
                    found_event1 = true;
                    assert_eq!(
                        args.and_then(|args| string(args, "detail")),
                        Some("line1\nline2{\"braces\"}")
                    );
                }
                Some("EventTwo") => found_event2 = true,
                _ => {}
            }
        }
        assert!(found_thread_name);
        assert!(found_event1);
        assert!(found_event2);

        let exported = EXPORTED.as_bytes();
        for chunk_size in [1, exported.len()] {
            let mut parser = TraceJsonEventParser::new();
            let mut all_events = Vec::new();
            for chunk in exported.chunks(chunk_size) {
                all_events.extend(parser.append(chunk));
            }
            // Events stream during Append(), not all at Flush().
            assert!(!all_events.is_empty(), "chunk_size={chunk_size}");
            all_events.extend(parser.flush());

            let got: Vec<Value> = all_events.into_iter().map(Value::Dict).collect();
            assert_eq!(got, expected, "chunk_size={chunk_size}");
        }
    }
}
