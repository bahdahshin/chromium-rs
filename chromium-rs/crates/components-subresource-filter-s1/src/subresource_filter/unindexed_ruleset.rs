// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/subresource_filter/core/common/unindexed_ruleset.h` and
//! `.cc`.
//!
//! An unindexed ruleset is a sequence of chunks. Each chunk is a
//! `url_pattern_index::proto::FilteringRules` message, preceded by its length as
//! a protobuf varint, so that a reader needs to hold only one chunk at a time.
//!
//! The protobuf `CodedInputStream` and `CodedOutputStream` are not ported. The
//! reader and writer below write the same bytes: a varint for the length, then
//! the message in the protobuf wire format.

use std::io::{Read, Write};

use chromium_proto::components::url_pattern_index::proto::rules::{
    FilteringRules, StyleRule, UrlRule,
};
use chromium_proto::wire::Message;

/// The default `max_rules_per_chunk` of [`UnindexedRulesetWriter::new`].
pub const DEFAULT_MAX_RULES_PER_CHUNK: i32 = 64;

/// Reads one varint32 from `stream`, as `CodedInputStream::ReadVarint32` does.
/// Reads up to ten bytes. The value is cut to 32 bits, and a varint that is still
/// continued after ten bytes is an error.
fn read_varint32(stream: &mut dyn Read, consumed: &mut usize) -> Option<u32> {
    let mut value: u64 = 0;
    for index in 0..10u32 {
        let byte = read_byte(stream, consumed)?;
        value |= u64::from(byte & 0x7f) << (7 * index);
        if byte & 0x80 == 0 {
            // Cut to 32 bits, as the C++ does.
            return Some(value as u32);
        }
    }
    None
}

/// Reads one byte, or `None` at the end of the stream or on an error.
fn read_byte(stream: &mut dyn Read, consumed: &mut usize) -> Option<u8> {
    let mut buffer = [0u8; 1];
    loop {
        match stream.read(&mut buffer) {
            Ok(0) => return None,
            Ok(_) => {
                *consumed += 1;
                return Some(buffer[0]);
            }
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return None,
        }
    }
}

/// Writes a varint32, as `CodedOutputStream::WriteVarint32` does.
fn encode_varint32(mut value: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity(5);
    while value >= 0x80 {
        out.push((value as u8) | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
    out
}

/// Reads an unindexed ruleset from a stream, one chunk at a time.
pub struct UnindexedRulesetReader<'a> {
    stream: &'a mut dyn Read,
    /// How many bytes of the stream have been consumed.
    consumed: usize,
}

impl<'a> UnindexedRulesetReader<'a> {
    /// The stream should outlive the reader.
    pub fn new(stream: &'a mut dyn Read) -> Self {
        Self {
            stream,
            consumed: 0,
        }
    }

    /// Reads the next chunk. Returns false at the end of the stream or on an
    /// error. Once it returned false, further reads are not meaningful, as in C++.
    ///
    /// The chunk is only overwritten when it parses. The length of the chunk
    /// does not decide how much memory is used: the bytes are read as they come.
    pub fn read_next_chunk(&mut self, chunk: &mut FilteringRules) -> bool {
        let Some(chunk_size) = read_varint32(&mut *self.stream, &mut self.consumed) else {
            return false;
        };
        let mut bytes = Vec::new();
        let read = (&mut *self.stream)
            .take(u64::from(chunk_size))
            .read_to_end(&mut bytes);
        // The bytes that were read count as consumed, even when the read fails.
        self.consumed += bytes.len();
        if read.is_err() {
            return false;
        }
        if bytes.len() != usize::try_from(chunk_size).unwrap_or(usize::MAX) {
            return false;
        }
        match FilteringRules::decode(&bytes) {
            Ok(parsed) => {
                *chunk = parsed;
                true
            }
            Err(_) => false,
        }
    }

    /// How many bytes of the stream have been consumed.
    pub fn num_bytes_read(&self) -> usize {
        self.consumed
    }
}

/// Divides an unindexed ruleset into chunks and writes them to a stream.
///
/// A write that fails makes the writer broken: the write methods then return
/// false, and must not be used further.
pub struct UnindexedRulesetWriter<'a> {
    stream: &'a mut dyn Write,
    had_error: bool,
    max_rules_per_chunk: i32,
    pending_chunk: FilteringRules,
}

impl<'a> UnindexedRulesetWriter<'a> {
    /// Writes chunks with up to `max_rules_per_chunk` rules each.
    pub fn new(stream: &'a mut dyn Write, max_rules_per_chunk: i32) -> Self {
        Self {
            stream,
            had_error: false,
            max_rules_per_chunk,
            pending_chunk: FilteringRules::default(),
        }
    }

    /// The number of rules in a chunk.
    pub fn max_rules_per_chunk(&self) -> i32 {
        self.max_rules_per_chunk
    }

    /// Whether a write error occurred since this writer was created.
    pub fn had_error(&self) -> bool {
        self.had_error
    }

    /// Adds `rule` to the current chunk, and writes the chunk if it is full.
    ///
    /// # Panics
    ///
    /// Panics if a write error occurred before, as the C++ CHECK does.
    pub fn add_url_rule(&mut self, rule: &UrlRule) -> bool {
        assert!(!self.had_error, "write after an error");
        self.pending_chunk.url_rules.push(rule.clone());
        self.write_chunk_if_full()
    }

    /// Adds `rule` to the current chunk, and writes the chunk if it is full.
    ///
    /// # Panics
    ///
    /// Panics if a write error occurred before, as the C++ CHECK does.
    pub fn add_style_rule(&mut self, rule: &StyleRule) -> bool {
        assert!(!self.had_error, "write after an error");
        self.pending_chunk.style_rules.push(rule.clone());
        self.write_chunk_if_full()
    }

    /// Writes the last chunk, if it has rules. Call this once, when the writer
    /// is no longer used. Returns false on an error.
    ///
    /// # Panics
    ///
    /// Panics if a write error occurred before, as the C++ CHECK does.
    pub fn finish(&mut self) -> bool {
        assert!(!self.had_error, "finish after an error");
        let success = self.is_pending_chunk_empty() || self.write_pending_chunk();
        if success && self.stream.flush().is_err() {
            self.had_error = true;
        }
        success
    }

    /// Writes the pending chunk, if it is full.
    fn write_chunk_if_full(&mut self) -> bool {
        let rules = self.pending_chunk.url_rules.len() + self.pending_chunk.style_rules.len();
        let limit = usize::try_from(self.max_rules_per_chunk).unwrap_or(0);
        if rules >= limit {
            return self.write_pending_chunk();
        }
        true
    }

    fn is_pending_chunk_empty(&self) -> bool {
        self.pending_chunk.url_rules.is_empty() && self.pending_chunk.style_rules.is_empty()
    }

    /// Writes the pending chunk, and leaves it empty, even on an error.
    ///
    /// # Panics
    ///
    /// Panics if the chunk is empty, or if its size does not fit in 32 bits, as
    /// the C++ CHECKs do.
    fn write_pending_chunk(&mut self) -> bool {
        assert!(!self.had_error, "write after an error");
        assert!(!self.is_pending_chunk_empty(), "empty chunk");
        let chunk = std::mem::take(&mut self.pending_chunk);
        let bytes = chunk.encode();
        let Ok(size) = u32::try_from(bytes.len()) else {
            panic!("chunk of {} bytes does not fit a varint32", bytes.len());
        };
        if self.stream.write_all(&encode_varint32(size)).is_err() {
            self.had_error = true;
        }
        if !self.had_error && self.stream.write_all(&bytes).is_err() {
            self.had_error = true;
        }
        !self.had_error
    }
}

impl Drop for UnindexedRulesetWriter<'_> {
    /// # Panics
    ///
    /// Panics if chunk rules were not written by [`Self::finish`], as the C++
    /// destructor CHECKs.
    fn drop(&mut self) {
        assert!(self.is_pending_chunk_empty(), "finish was not called");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_proto::components::url_pattern_index::proto::rules::{
        AnchorType, DomainListItem, ElementType, RuleSemantics, SourceType, UrlPatternType,
    };

    /// `testing::MakeUrlRule(UrlPattern(pattern))`: a blocklist rule for any
    /// source, with all element types, and a wildcarded pattern with no anchors
    /// that is not case-sensitive. The tests then set the semantics and the
    /// source type, as the C++ tests do.
    fn make_url_rule(pattern: &str) -> UrlRule {
        UrlRule {
            semantics: Some(RuleSemantics::RULE_SEMANTICS_BLOCKLIST),
            source_type: Some(SourceType::SOURCE_TYPE_ANY),
            element_types: Some(ElementType::ELEMENT_TYPE_ALL.0),
            url_pattern_type: Some(UrlPatternType::URL_PATTERN_TYPE_WILDCARDED),
            anchor_left: Some(AnchorType::ANCHOR_TYPE_NONE),
            anchor_right: Some(AnchorType::ANCHOR_TYPE_NONE),
            match_case: Some(false),
            url_pattern: Some(pattern.to_owned()),
            ..UrlRule::default()
        }
    }

    /// An output that fails when it would hold more than `limit` bytes. It is
    /// `ArrayOutputStream` in C++.
    struct LimitedOutput {
        bytes: Vec<u8>,
        limit: usize,
    }

    impl Write for LimitedOutput {
        fn write(&mut self, buffer: &[u8]) -> std::io::Result<usize> {
            if self.bytes.len() + buffer.len() > self.limit {
                return Err(std::io::Error::other("no space left"));
            }
            self.bytes.extend_from_slice(buffer);
            Ok(buffer.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// The rules that a test wrote, as the C++ `UnindexedRulesetTestBuilder` keeps
    /// them.
    #[derive(Default)]
    struct Expected {
        url_rules: Vec<UrlRule>,
        style_rules: Vec<StyleRule>,
    }

    fn add_url_rule(
        writer: &mut UnindexedRulesetWriter<'_>,
        expected: &mut Expected,
        pattern: &str,
        source_type: SourceType,
        is_allowlist: bool,
    ) -> bool {
        let mut rule = make_url_rule(pattern);
        if is_allowlist {
            rule.semantics = Some(RuleSemantics::RULE_SEMANTICS_ALLOWLIST);
        }
        rule.source_type = Some(source_type);
        expected.url_rules.push(rule.clone());
        !writer.had_error() && writer.add_url_rule(&rule)
    }

    fn add_url_rules(
        writer: &mut UnindexedRulesetWriter<'_>,
        expected: &mut Expected,
        number: i32,
    ) -> bool {
        for i in 0..number {
            let pattern = format!("example{i}.com");
            let allowlist = i & 1 == 1;
            if !add_url_rule(
                writer,
                expected,
                &pattern,
                SourceType::SOURCE_TYPE_ANY,
                allowlist,
            ) {
                return false;
            }
        }
        true
    }

    fn add_style_rule(
        writer: &mut UnindexedRulesetWriter<'_>,
        expected: &mut Expected,
        selector: &str,
        domains: &[&str],
    ) -> bool {
        let mut rule = StyleRule {
            semantics: Some(RuleSemantics::RULE_SEMANTICS_BLOCKLIST),
            selector: Some(selector.to_owned()),
            ..StyleRule::default()
        };
        for domain in domains {
            let item = match domain.strip_prefix('~') {
                Some(stripped) => DomainListItem {
                    domain: Some(stripped.to_owned()),
                    exclude: Some(true),
                    ..DomainListItem::default()
                },
                None => DomainListItem {
                    domain: Some((*domain).to_owned()),
                    ..DomainListItem::default()
                },
            };
            rule.domains.push(item);
        }
        // Simulates what the real tool does by populating the pre-parsed fields.
        if selector == "#id" {
            rule.ids.push("id".to_owned());
        } else if selector == ".class" {
            rule.classes.push("class".to_owned());
        }
        expected.style_rules.push(rule.clone());
        !writer.had_error() && writer.add_style_rule(&rule)
    }

    fn same_message<M: Message>(a: &M, b: &M) -> bool {
        a.encode() == b.encode()
    }

    fn is_ruleset_valid(contents: &[u8], expected: &Expected) -> bool {
        let mut input: &[u8] = contents;
        let mut reader = UnindexedRulesetReader::new(&mut input);
        let mut chunk = FilteringRules::default();
        let mut read_url_rules = Vec::new();
        let mut read_style_rules = Vec::new();
        while reader.read_next_chunk(&mut chunk) {
            read_url_rules.extend(chunk.url_rules.iter().cloned());
            read_style_rules.extend(chunk.style_rules.iter().cloned());
        }
        if reader.num_bytes_read() != contents.len() {
            return false;
        }
        if expected.url_rules.len() != read_url_rules.len() {
            return false;
        }
        if !expected
            .url_rules
            .iter()
            .zip(&read_url_rules)
            .all(|(a, b)| same_message(a, b))
        {
            return false;
        }
        if expected.style_rules.len() != read_style_rules.len() {
            return false;
        }
        expected
            .style_rules
            .iter()
            .zip(&read_style_rules)
            .all(|(a, b)| same_message(a, b))
    }

    /// Runs `body` on a writer with a `limit` on the output, then finishes the
    /// writer if no error occurred. Returns the bytes written and whether all the
    /// writes and the finish succeeded.
    fn write_ruleset(
        limit: usize,
        expected: &mut Expected,
        body: impl FnOnce(&mut UnindexedRulesetWriter<'_>, &mut Expected) -> bool,
    ) -> (Vec<u8>, bool) {
        let mut output = LimitedOutput {
            bytes: Vec::new(),
            limit,
        };
        let mut writer = UnindexedRulesetWriter::new(&mut output, DEFAULT_MAX_RULES_PER_CHUNK);
        let mut ok = body(&mut writer, expected);
        if ok {
            ok = writer.finish();
        }
        drop(writer);
        (output.bytes, ok)
    }

    fn write_url_rules(number: i32) -> (Vec<u8>, Expected, bool) {
        let mut expected = Expected::default();
        let (bytes, ok) = write_ruleset(usize::MAX, &mut expected, |w, e| {
            add_url_rules(w, e, number)
        });
        (bytes, expected, ok)
    }

    #[test]
    fn empty_ruleset() {
        let (bytes, expected, ok) = write_url_rules(0);
        assert!(ok);
        assert!(is_ruleset_valid(&bytes, &expected));
    }

    #[test]
    fn one_url_rule() {
        let mut expected = Expected::default();
        let (bytes, ok) = write_ruleset(usize::MAX, &mut expected, |w, e| {
            add_url_rule(
                w,
                e,
                "example.com",
                SourceType::SOURCE_TYPE_THIRD_PARTY,
                false,
            )
        });
        assert!(ok);
        assert!(is_ruleset_valid(&bytes, &expected));
    }

    #[test]
    fn one_style_rule() {
        let mut expected = Expected::default();
        let (bytes, ok) = write_ruleset(usize::MAX, &mut expected, |w, e| {
            add_style_rule(w, e, "#id", &["example.com"])
        });
        assert!(ok);
        assert!(is_ruleset_valid(&bytes, &expected));
    }

    #[test]
    fn pre_parsed_style_rule() {
        let mut expected = Expected::default();
        let (bytes, ok) = write_ruleset(usize::MAX, &mut expected, |w, e| {
            add_style_rule(w, e, ".class", &[])
        });
        assert!(ok);
        // The pre-parsed anchor was actually stored.
        let mut input: &[u8] = &bytes;
        let mut reader = UnindexedRulesetReader::new(&mut input);
        let mut chunk = FilteringRules::default();
        assert!(reader.read_next_chunk(&mut chunk));
        assert_eq!(1, chunk.style_rules.len());
        assert_eq!(1, chunk.style_rules[0].classes.len());
        assert_eq!("class", chunk.style_rules[0].classes[0]);
    }

    #[test]
    fn many_url_rules() {
        let (bytes, expected, ok) = write_url_rules(1234);
        assert!(ok);
        assert!(is_ruleset_valid(&bytes, &expected));
    }

    #[test]
    fn exactly_max_rules_per_chunk() {
        let (bytes, expected, ok) = write_url_rules(DEFAULT_MAX_RULES_PER_CHUNK);
        assert!(ok);
        assert!(is_ruleset_valid(&bytes, &expected));
    }

    #[test]
    fn max_rules_per_chunk_plus_one() {
        let (bytes, expected, ok) = write_url_rules(DEFAULT_MAX_RULES_PER_CHUNK + 1);
        assert!(ok);
        assert!(is_ruleset_valid(&bytes, &expected));
    }

    #[test]
    fn error_on_write() {
        let mut expected = Expected::default();
        let (_bytes, ok) = write_ruleset(1000, &mut expected, |w, e| add_url_rules(w, e, 1234));
        assert!(!ok);
    }

    #[test]
    fn read_corrupted_input() {
        let (bytes, expected, ok) = write_url_rules(1000);
        assert!(ok);
        assert!(bytes.len() >= 2000);
        {
            let mut corrupted = bytes.clone();
            corrupted[100] ^= 239;
            corrupted[1000] ^= 3;
            assert!(!is_ruleset_valid(&corrupted, &expected));
        }
        {
            let mut truncated = bytes.clone();
            assert!(truncated.len() > 100);
            truncated.truncate(100);
            assert!(!is_ruleset_valid(&truncated, &expected));
        }
    }

    /// A stream that gives `data`, and then fails every read.
    struct FailsAfter {
        data: Vec<u8>,
        position: usize,
    }

    impl Read for FailsAfter {
        fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
            let rest = self.data.get(self.position..).unwrap_or_default();
            if rest.is_empty() {
                return Err(std::io::Error::other("read failed"));
            }
            let count = buffer.len().min(rest.len());
            buffer[..count].copy_from_slice(&rest[..count]);
            self.position += count;
            Ok(count)
        }
    }

    // A chunk of 10 bytes, of which 4 are read before the stream fails. The
    // varint and the 4 bytes are consumed, as the C++ count of consumed bytes
    // includes them.
    #[test]
    fn bytes_read_before_a_failure_are_counted() {
        let mut stream = FailsAfter {
            data: vec![10, 1, 2, 3, 4],
            position: 0,
        };
        let mut reader = UnindexedRulesetReader::new(&mut stream);
        let mut chunk = FilteringRules::default();
        assert!(!reader.read_next_chunk(&mut chunk));
        assert_eq!(5, reader.num_bytes_read());
    }

    #[test]
    fn varint_round_trip() {
        for value in [0u32, 1, 127, 128, 300, 16_383, 16_384, u32::MAX] {
            let encoded = encode_varint32(value);
            let mut input: &[u8] = &encoded;
            let mut consumed = 0;
            assert_eq!(Some(value), read_varint32(&mut input, &mut consumed));
            assert_eq!(encoded.len(), consumed);
        }
    }

    #[test]
    fn varint_continued_after_ten_bytes_fails() {
        let bytes = [0x80u8; 10];
        let mut input: &[u8] = &bytes;
        let mut consumed = 0;
        assert_eq!(None, read_varint32(&mut input, &mut consumed));
    }
}
