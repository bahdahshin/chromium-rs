// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/subresource_filter/tools/ruleset_converter/rule_stream.{h,cc}`.
//!
//! The rules come from, or go to, streams in one of the formats of
//! [`RulesetFormat`]. The C++ `std::istream` and `std::ostream` are
//! `BufRead` and `Write` here.
//!
//! The C++ `CHECK`s on the input of a stream end the process. Here a proto that
//! does not parse makes `create_rule_input_stream` return `None`, as an
//! unsupported format does. An unindexed ruleset that does not parse ends the
//! stream, as the C++ reader does.

use std::io::{BufRead, Cursor, Read, Write};

use chromium_proto::components::url_pattern_index::proto::rules::{
    ActivationType, ElementType, FilteringRules, RuleType, StyleRule, UrlPatternType, UrlRule,
};
use chromium_proto::wire::Message;
use components_history_s4::rule_parser::{ErrorCode, RuleParser};
use components_leveldb_proto_s3::rule::{
    get_anchors_if_supported, style_rule_to_string, url_rule_to_string,
};
use components_subresource_filter_s1::subresource_filter::ruleset_format::RulesetFormat;
use components_subresource_filter_s1::subresource_filter::unindexed_ruleset::{
    UnindexedRulesetReader, UnindexedRulesetWriter, DEFAULT_MAX_RULES_PER_CHUNK,
};

/// `kChrome54To58ElementTypes`: the element types that Chrome 54 to 58 knows.
const CHROME_54_TO_58_ELEMENT_TYPES: i32 = 2047;

// The element types of Chrome 54 to 58 are the ones that the constant has.
const _: () = assert!(CHROME_54_TO_58_ELEMENT_TYPES & ElementType::ELEMENT_TYPE_OTHER.0 != 0);
const _: () = assert!(CHROME_54_TO_58_ELEMENT_TYPES & ElementType::ELEMENT_TYPE_FONT.0 != 0);
const _: () = assert!(CHROME_54_TO_58_ELEMENT_TYPES & ElementType::ELEMENT_TYPE_WEBSOCKET.0 == 0);
const _: () =
    assert!(CHROME_54_TO_58_ELEMENT_TYPES & ElementType::ELEMENT_TYPE_WEBTRANSPORT.0 == 0);
const _: () = assert!(CHROME_54_TO_58_ELEMENT_TYPES & ElementType::ELEMENT_TYPE_WEBBUNDLE.0 == 0);
const _: () = assert!(CHROME_54_TO_58_ELEMENT_TYPES & ElementType::ELEMENT_TYPE_POPUP.0 == 0);

/// `RuleInputStream`: a source of rules.
pub trait RuleInputStream {
    /// Fetches the next rule and returns its type. Returns `RULE_TYPE_UNSPECIFIED`
    /// at the end of the stream, or on an error.
    fn fetch_next_rule(&mut self) -> RuleType;

    /// The latest fetched URL rule. Its value is undefined if the last
    /// `fetch_next_rule` did not return `RULE_TYPE_URL`.
    ///
    /// # Panics
    ///
    /// Panics if the last fetched rule is not a URL rule, as the C++ `CHECK`
    /// does.
    fn get_url_rule(&self) -> UrlRule;

    /// The latest fetched style rule.
    ///
    /// # Panics
    ///
    /// Panics if the last fetched rule is not a style rule, as the C++ `CHECK`
    /// does.
    fn get_style_rule(&self) -> StyleRule;

    /// The number of parse errors that the C++ reports with `LOG(ERROR)`. Only
    /// a filter list counts them, so the default is 0.
    fn reported_error_count(&self) -> usize {
        0
    }
}

/// `RuleOutputStream`: a sink for rules.
pub trait RuleOutputStream {
    /// Writes a URL rule. Returns `false` if an error occurred.
    fn put_url_rule(&mut self, rule: &UrlRule) -> bool;

    /// Writes a style rule. Returns `false` if an error occurred.
    fn put_style_rule(&mut self, rule: &StyleRule) -> bool;

    /// Finishes the serialization. Returns `false` on an error.
    fn finish(&mut self) -> bool;
}

/// `RuleInputStream::Create`: a stream that reads rules from `input` in
/// `format`. Returns `None` if the format is not supported, or if a proto in
/// `input` does not parse.
pub fn create_rule_input_stream(
    mut input: Box<dyn BufRead>,
    format: RulesetFormat,
) -> Option<Box<dyn RuleInputStream>> {
    match format {
        RulesetFormat::FilterList => Some(Box::new(FilterListRuleInputStream {
            parser: RuleParser::new(),
            input,
            reported_errors: 0,
        })),
        RulesetFormat::Proto => {
            let buffer = read_stream_to_bytes(&mut input);
            let rules = FilteringRules::decode(&buffer).ok()?;
            Some(Box::new(ProtobufRuleInputStream {
                cursor: RulesCursor::new(rules),
            }))
        }
        RulesetFormat::UnindexedRuleset => {
            let ruleset = read_stream_to_bytes(&mut input);
            Some(Box::new(UnindexedRulesetRuleInputStream {
                ruleset: Cursor::new(ruleset),
                chunk: None,
            }))
        }
        _ => None,
    }
}

/// `RuleOutputStream::Create`: a stream that writes rules to `output` in
/// `format`. Returns `None` if the format is not supported.
pub fn create_rule_output_stream(
    output: Box<dyn Write>,
    format: RulesetFormat,
) -> Option<Box<dyn RuleOutputStream>> {
    match format {
        RulesetFormat::FilterList => Some(Box::new(FilterListRuleOutputStream {
            output: Output::new(output),
        })),
        RulesetFormat::Proto => Some(Box::new(ProtobufRuleOutputStream {
            all_rules: FilteringRules::default(),
            output: Output::new(output),
        })),
        RulesetFormat::UnindexedRuleset => Some(Box::new(UnindexedRulesetRuleOutputStream {
            pending: Vec::new(),
            output: Output::new(output),
        })),
        _ => None,
    }
}

/// `ReadStreamToString`: everything that can be read from `input`. A read error
/// keeps what was read before it, as the C++ iterator does.
fn read_stream_to_bytes(input: &mut dyn Read) -> Vec<u8> {
    let mut buffer = Vec::new();
    let _ = input.read_to_end(&mut buffer);
    buffer
}

/// `IsTrivialParseError`: an empty line, or a line that parsed, is not an error
/// that is reported.
fn is_trivial_parse_error(error_code: ErrorCode) -> bool {
    matches!(error_code, ErrorCode::None | ErrorCode::EmptyRule)
}

/// `FilterListRuleInputStream`: reads the lines of a filter list.
struct FilterListRuleInputStream {
    parser: RuleParser,
    input: Box<dyn BufRead>,
    /// The number of parse errors that the C++ logs with `LOG(ERROR)`. The
    /// crate has no logger, so they are counted here.
    reported_errors: usize,
}

impl RuleInputStream for FilterListRuleInputStream {
    fn fetch_next_rule(&mut self) -> RuleType {
        let mut line = Vec::new();
        loop {
            line.clear();
            // `std::getline`: a line ends at '\n', which is not part of it.
            match self.input.read_until(b'\n', &mut line) {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }
            if line.last() == Some(&b'\n') {
                line.pop();
            }
            // The parser takes text. A line that is not UTF-8 is skipped, and
            // is not read as a rule. See the differences in the crate docs.
            let Ok(text) = std::str::from_utf8(&line) else {
                continue;
            };
            let rule_type = self.parser.parse(text);
            if rule_type != RuleType::RULE_TYPE_UNSPECIFIED {
                return rule_type;
            }
            // A line that is not a rule is skipped. A parse error that is not
            // trivial is reported, which is counted here.
            if !is_trivial_parse_error(self.parser.parse_error().error_code) {
                self.reported_errors += 1;
            }
        }
        RuleType::RULE_TYPE_UNSPECIFIED
    }

    fn get_url_rule(&self) -> UrlRule {
        assert!(
            self.parser.rule_type() == RuleType::RULE_TYPE_URL,
            "CHECK_EQ(RULE_TYPE_URL, rule_type) failed"
        );
        self.parser.url_rule().to_protobuf()
    }

    fn get_style_rule(&self) -> StyleRule {
        assert!(
            self.parser.rule_type() == RuleType::RULE_TYPE_STYLE,
            "CHECK_EQ(RULE_TYPE_STYLE, rule_type) failed"
        );
        self.parser.style_rule().to_protobuf()
    }

    fn reported_error_count(&self) -> usize {
        self.reported_errors
    }
}

/// The URL rules and then the style rules of a `FilteringRules` message, as
/// `ProtobufRuleInputStreamImpl` walks them.
struct RulesCursor {
    rules: FilteringRules,
    not_first_rule: bool,
    is_reading_url_rules: bool,
    rule_index: usize,
}

impl RulesCursor {
    fn new(rules: FilteringRules) -> Self {
        Self {
            rules,
            not_first_rule: false,
            is_reading_url_rules: true,
            rule_index: 0,
        }
    }

    fn fetch_next_rule(&mut self) -> RuleType {
        if self.not_first_rule {
            self.rule_index += 1;
        }
        self.not_first_rule = true;
        if self.is_reading_url_rules && self.rule_index >= self.rules.url_rules.len() {
            self.is_reading_url_rules = false;
            self.rule_index = 0;
        }
        if !self.is_reading_url_rules && self.rule_index >= self.rules.style_rules.len() {
            return RuleType::RULE_TYPE_UNSPECIFIED;
        }
        if self.is_reading_url_rules {
            RuleType::RULE_TYPE_URL
        } else {
            RuleType::RULE_TYPE_STYLE
        }
    }

    /// # Panics
    ///
    /// Panics if the current rule is not a URL rule, as the C++ `CHECK` does.
    fn get_url_rule(&self) -> UrlRule {
        let rule = self
            .rules
            .url_rules
            .get(self.rule_index)
            .filter(|_| self.is_reading_url_rules);
        match rule {
            Some(rule) => rule.clone(),
            None => panic!("CHECK(is_reading_url_rules && rule_index < size) failed"),
        }
    }

    /// # Panics
    ///
    /// Panics if the current rule is not a style rule, as the C++ `CHECK` does.
    fn get_style_rule(&self) -> StyleRule {
        let rule = self
            .rules
            .style_rules
            .get(self.rule_index)
            .filter(|_| !self.is_reading_url_rules);
        match rule {
            Some(rule) => rule.clone(),
            None => panic!("CHECK(!is_reading_url_rules && rule_index < size) failed"),
        }
    }
}

/// `ProtobufRuleInputStream`: reads a serialized `FilteringRules`.
struct ProtobufRuleInputStream {
    cursor: RulesCursor,
}

impl RuleInputStream for ProtobufRuleInputStream {
    fn fetch_next_rule(&mut self) -> RuleType {
        self.cursor.fetch_next_rule()
    }

    fn get_url_rule(&self) -> UrlRule {
        self.cursor.get_url_rule()
    }

    fn get_style_rule(&self) -> StyleRule {
        self.cursor.get_style_rule()
    }
}

/// `UnindexedRulesetRuleInputStream`: reads the chunks of an unindexed ruleset,
/// one at a time.
struct UnindexedRulesetRuleInputStream {
    /// The whole ruleset. The reader of each chunk reads from it in turn.
    ruleset: Cursor<Vec<u8>>,
    /// The rules of the current chunk. `None` at the end of the ruleset.
    chunk: Option<RulesCursor>,
}

impl UnindexedRulesetRuleInputStream {
    /// `ReadNextChunk`: makes the next chunk current. Returns `false` at the end
    /// of the ruleset, or if a chunk does not parse.
    fn read_next_chunk(&mut self) -> bool {
        let mut rules_chunk = FilteringRules::default();
        // A reader holds no state that the stream needs: the position of the
        // ruleset is kept in `ruleset`.
        let mut reader = UnindexedRulesetReader::new(&mut self.ruleset);
        if reader.read_next_chunk(&mut rules_chunk) {
            self.chunk = Some(RulesCursor::new(rules_chunk));
            true
        } else {
            self.chunk = None;
            false
        }
    }
}

impl RuleInputStream for UnindexedRulesetRuleInputStream {
    fn fetch_next_rule(&mut self) -> RuleType {
        if self.chunk.is_none() && !self.read_next_chunk() {
            return RuleType::RULE_TYPE_UNSPECIFIED;
        }
        let mut rule_type = self.fetch_from_chunk();
        while rule_type == RuleType::RULE_TYPE_UNSPECIFIED && self.read_next_chunk() {
            rule_type = self.fetch_from_chunk();
        }
        rule_type
    }

    fn get_url_rule(&self) -> UrlRule {
        match &self.chunk {
            Some(chunk) => chunk.get_url_rule(),
            None => panic!("GetUrlRule before a chunk was read"),
        }
    }

    fn get_style_rule(&self) -> StyleRule {
        match &self.chunk {
            Some(chunk) => chunk.get_style_rule(),
            None => panic!("GetStyleRule before a chunk was read"),
        }
    }
}

impl UnindexedRulesetRuleInputStream {
    fn fetch_from_chunk(&mut self) -> RuleType {
        match self.chunk.as_mut() {
            Some(chunk) => chunk.fetch_next_rule(),
            None => RuleType::RULE_TYPE_UNSPECIFIED,
        }
    }
}

/// What a stream writes, kept in the order it was put.
enum PendingRule {
    Url(UrlRule),
    Style(StyleRule),
}

/// The destination of an output stream. After a write error, nothing more is
/// written, and the stream reports the error, as the C++ `std::ostream` does
/// with its bad bit.
struct Output {
    output: Box<dyn Write>,
    bad: bool,
}

impl Output {
    fn new(output: Box<dyn Write>) -> Self {
        Self { output, bad: false }
    }

    fn write(&mut self, bytes: &[u8]) {
        if !self.bad && self.output.write_all(bytes).is_err() {
            self.bad = true;
        }
    }

    fn flush(&mut self) {
        if !self.bad && self.output.flush().is_err() {
            self.bad = true;
        }
    }

    fn is_good(&self) -> bool {
        !self.bad
    }
}

/// `FilterListRuleOutputStream`: writes one rule per line.
struct FilterListRuleOutputStream {
    output: Output,
}

impl RuleOutputStream for FilterListRuleOutputStream {
    fn put_url_rule(&mut self, rule: &UrlRule) -> bool {
        let line = format!("{}\n", url_rule_to_string(rule));
        self.output.write(line.as_bytes());
        self.output.is_good()
    }

    fn put_style_rule(&mut self, rule: &StyleRule) -> bool {
        let line = format!("{}\n", style_rule_to_string(rule));
        self.output.write(line.as_bytes());
        self.output.is_good()
    }

    fn finish(&mut self) -> bool {
        self.output.flush();
        self.output.is_good()
    }
}

/// `ProtobufRuleOutputStream`: collects the rules, and writes them as one
/// serialized `FilteringRules` at the end.
struct ProtobufRuleOutputStream {
    all_rules: FilteringRules,
    output: Output,
}

impl RuleOutputStream for ProtobufRuleOutputStream {
    fn put_url_rule(&mut self, rule: &UrlRule) -> bool {
        self.all_rules.url_rules.push(rule.clone());
        true
    }

    fn put_style_rule(&mut self, rule: &StyleRule) -> bool {
        self.all_rules.style_rules.push(rule.clone());
        true
    }

    fn finish(&mut self) -> bool {
        // Move the site-specific rules, which have domains, to the front. A
        // rule with an explicit selector then stands before the generic rules,
        // which can use it. A stable partition keeps the order in each group.
        let style_rules = std::mem::take(&mut self.all_rules.style_rules);
        let (mut site_specific, generic): (Vec<StyleRule>, Vec<StyleRule>) = style_rules
            .into_iter()
            .partition(|rule| !rule.domains.is_empty());
        site_specific.extend(generic);
        self.all_rules.style_rules = site_specific;

        if !self.all_rules.is_initialized() {
            return false;
        }
        let buffer = self.all_rules.encode();
        self.output.write(&buffer);
        self.output.flush();
        self.output.is_good()
    }
}

/// `UnindexedRulesetRuleOutputStream`: the rules are written as an unindexed
/// ruleset when the stream is finished.
///
/// The C++ writes each chunk as it fills. This port keeps the rules until
/// `finish`, and then gives them to the writer in the same order. The bytes are
/// the same. The writer holds a borrow of its buffer, which a struct cannot hold
/// next to the buffer, so the writer is made at `finish`.
struct UnindexedRulesetRuleOutputStream {
    pending: Vec<PendingRule>,
    output: Output,
}

impl RuleOutputStream for UnindexedRulesetRuleOutputStream {
    fn put_url_rule(&mut self, rule: &UrlRule) -> bool {
        self.pending.push(PendingRule::Url(rule.clone()));
        true
    }

    fn put_style_rule(&mut self, rule: &StyleRule) -> bool {
        self.pending.push(PendingRule::Style(rule.clone()));
        true
    }

    fn finish(&mut self) -> bool {
        let pending = std::mem::take(&mut self.pending);
        let mut ruleset = Vec::new();
        {
            let mut writer = UnindexedRulesetWriter::new(&mut ruleset, DEFAULT_MAX_RULES_PER_CHUNK);
            for rule in &pending {
                let added = match rule {
                    PendingRule::Url(rule) => writer.add_url_rule(rule),
                    PendingRule::Style(rule) => writer.add_style_rule(rule),
                };
                if !added {
                    return false;
                }
            }
            if !writer.finish() {
                return false;
            }
        }
        self.output.write(&ruleset);
        self.output.flush();
        self.output.is_good()
    }
}

/// `TransferRules`: copies the rules of `input` to the outputs. URL rules go to
/// `url_rules_output`, and style rules to `style_rules_output`. A rule that is
/// not wanted by its output is not read. A rule that can be dropped for
/// `chrome_version` is dropped, and one that can be amended is amended.
///
/// Returns `false` for a rule of a type that cannot be transferred.
pub fn transfer_rules(
    input: &mut dyn RuleInputStream,
    mut url_rules_output: Option<&mut dyn RuleOutputStream>,
    mut style_rules_output: Option<&mut dyn RuleOutputStream>,
    chrome_version: i32,
) -> bool {
    loop {
        let rule_type = input.fetch_next_rule();
        if rule_type == RuleType::RULE_TYPE_UNSPECIFIED {
            break;
        }
        if rule_type == RuleType::RULE_TYPE_URL {
            let Some(output) = url_rules_output.as_deref_mut() else {
                continue;
            };
            let mut url_rule = input.get_url_rule();
            if !delete_url_rule_or_amend(&mut url_rule, chrome_version) {
                let _ = output.put_url_rule(&url_rule);
            }
        } else if rule_type == RuleType::RULE_TYPE_STYLE {
            let Some(output) = style_rules_output.as_deref_mut() else {
                continue;
            };
            let mut style_rule = input.get_style_rule();
            if !delete_style_rule_or_amend(&mut style_rule) {
                let _ = output.put_style_rule(&style_rule);
            }
        } else if rule_type == RuleType::RULE_TYPE_COMMENT {
            // Comments are ignored.
        } else {
            return false;
        }
    }
    true
}

/// `DeleteUrlRuleOrAmend`: changes `rule` so that `lowest_chrome_version` can
/// use it. Returns `true` if the rule must not be kept, because it targets no
/// element type or activation type that Chrome supports.
///
/// A `lowest_chrome_version` of 0 keeps every rule.
pub fn delete_url_rule_or_amend(rule: &mut UrlRule, lowest_chrome_version: i32) -> bool {
    if lowest_chrome_version == 0 {
        return false;
    }
    // REGEXP rules are not supported in Chrome's subresource_filter.
    if rule.url_pattern_type() == UrlPatternType::URL_PATTERN_TYPE_REGEXP {
        return true;
    }
    // The POPUP type is deprecated, because Chrome blocks popups by default.
    rule.element_types = Some(rule.element_types() & !ElementType::ELEMENT_TYPE_POPUP.0);
    // Only these activation types are supported in Chrome.
    rule.activation_types = Some(
        rule.activation_types()
            & (ActivationType::ACTIVATION_TYPE_DOCUMENT.0
                | ActivationType::ACTIVATION_TYPE_GENERICBLOCK.0),
    );
    if rule.activation_types() == 0 {
        rule.activation_types = None;
    }
    // Chrome 54 to 58 ignores a rule with unknown element types, such as
    // websocket. The unknown types are removed, so that the rule is not ignored.
    if lowest_chrome_version == 54 {
        rule.element_types = Some(rule.element_types() & CHROME_54_TO_58_ELEMENT_TYPES);
    }
    if rule.element_types() == 0 {
        rule.element_types = None;
    }
    // A rule that has no element type or activation type targets nothing.
    rule.element_types() == 0 && rule.activation_types() == 0
}

/// `DeleteStyleRuleOrAmend`: fills in the class and id anchors of `rule` when
/// its selector allows it. Returns `true` if the rule must be dropped, because
/// its selector is not supported.
pub fn delete_style_rule_or_amend(rule: &mut StyleRule) -> bool {
    let is_site_specific = rule.domains.iter().any(|domain| !domain.exclude());
    let mut classes = Vec::new();
    let mut ids = Vec::new();
    if !get_anchors_if_supported(rule.selector(), is_site_specific, &mut classes, &mut ids) {
        return true;
    }
    // Fill in the anchors, unless the rule already has them.
    if rule.classes.is_empty() && rule.ids.is_empty() {
        rule.classes.extend(classes);
        rule.ids.extend(ids);
    }
    false
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::fs::{self, File};
    use std::io::BufReader;
    use std::path::{Path, PathBuf};
    use std::rc::Rc;

    use chromium_proto::components::url_pattern_index::proto::rules::DomainListItem;
    use components_history_s4::rule_parser::RuleParser as TextRuleParser;

    use super::*;

    /// `TestRulesetContents`: the rules of a test ruleset.
    #[derive(Clone, Default)]
    struct TestRulesetContents {
        url_rules: Vec<UrlRule>,
        style_rules: Vec<StyleRule>,
    }

    impl TestRulesetContents {
        /// Parses `text_rules`, and appends them. A style rule that
        /// `delete_style_rule_or_amend` drops is not appended.
        fn append_rules(&mut self, text_rules: &[String], allow_errors: bool) {
            let mut parser = TextRuleParser::new();
            for text_rule in text_rules {
                let rule_type = parser.parse(text_rule);
                if rule_type == RuleType::RULE_TYPE_URL {
                    self.url_rules.push(parser.url_rule().to_protobuf());
                } else if rule_type == RuleType::RULE_TYPE_STYLE {
                    let mut proto = parser.style_rule().to_protobuf();
                    if !delete_style_rule_or_amend(&mut proto) {
                        self.style_rules.push(proto);
                    }
                } else if rule_type == RuleType::RULE_TYPE_UNSPECIFIED {
                    assert!(allow_errors, "a rule did not parse: {text_rule:?}");
                } else {
                    panic!("unexpected rule type for {text_rule:?}");
                }
            }
        }

        /// `operator==`: the URL rules are equal as serialized, and the style
        /// rules are equal after their anchors are filled in.
        fn equals(&self, other: &Self) -> bool {
            if self.url_rules.len() != other.url_rules.len()
                || self.style_rules.len() != other.style_rules.len()
            {
                return false;
            }
            let urls_equal = self
                .url_rules
                .iter()
                .zip(&other.url_rules)
                .all(|(first, second)| are_url_rules_equal(first, second));
            let styles_equal = self
                .style_rules
                .iter()
                .zip(&other.style_rules)
                .all(|(first, second)| are_style_rules_equal(first, second));
            urls_equal && styles_equal
        }
    }

    /// `AreUrlRulesEqual`: the serialized rules are the same.
    fn are_url_rules_equal(first: &UrlRule, second: &UrlRule) -> bool {
        first.encode() == second.encode()
    }

    /// `AreStyleRulesEqual`: the serialized rules are the same, after the
    /// anchors of each are filled in.
    fn are_style_rules_equal(first: &StyleRule, second: &StyleRule) -> bool {
        let mut first_copy = first.clone();
        let mut second_copy = second.clone();
        delete_style_rule_or_amend(&mut first_copy);
        delete_style_rule_or_amend(&mut second_copy);
        first_copy.encode() == second_copy.encode()
    }

    /// A temporary ruleset file in its own directory, which is removed when the
    /// value is dropped.
    struct ScopedTempRulesetFile {
        dir: PathBuf,
        ruleset_path: PathBuf,
        format: RulesetFormat,
    }

    impl ScopedTempRulesetFile {
        fn new(format: RulesetFormat) -> Self {
            static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            let index = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "components-metrics-s6-rule-stream-{}-{index}",
                std::process::id()
            ));
            fs::create_dir_all(&dir).expect("create the test directory");
            let ruleset_path = dir.join("ruleset");
            Self {
                dir,
                ruleset_path,
                format,
            }
        }

        fn ruleset_path(&self) -> &Path {
            &self.ruleset_path
        }

        /// Creates an output stream to the file, which is truncated.
        fn open_for_output(&self) -> Box<dyn RuleOutputStream> {
            let file = File::create(&self.ruleset_path).expect("create the ruleset");
            create_rule_output_stream(Box::new(std::io::BufWriter::new(file)), self.format)
                .expect("the format is supported")
        }

        fn open_for_input(&self) -> Box<dyn RuleInputStream> {
            let file = File::open(&self.ruleset_path).expect("open the ruleset");
            create_rule_input_stream(Box::new(BufReader::new(file)), self.format)
                .expect("the ruleset parses in its format")
        }

        /// Writes `contents` to the file, in its format.
        fn write_ruleset(&self, contents: &TestRulesetContents) {
            let mut output = self.open_for_output();
            for rule in &contents.url_rules {
                assert!(output.put_url_rule(rule));
            }
            for rule in &contents.style_rules {
                assert!(output.put_style_rule(rule));
            }
            assert!(output.finish());
        }

        fn read_contents(&self) -> TestRulesetContents {
            let mut input = self.open_for_input();
            let mut contents = TestRulesetContents::default();
            loop {
                let rule_type = input.fetch_next_rule();
                if rule_type == RuleType::RULE_TYPE_UNSPECIFIED {
                    break;
                }
                if rule_type == RuleType::RULE_TYPE_URL {
                    contents.url_rules.push(input.get_url_rule());
                } else {
                    assert_eq!(RuleType::RULE_TYPE_STYLE, rule_type);
                    contents.style_rules.push(input.get_style_rule());
                }
            }
            contents
        }
    }

    impl Drop for ScopedTempRulesetFile {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }

    /// Two arguments of `transfer_rules` may be the same stream: this adapter
    /// lets both point at one output.
    struct SharedOutput(Rc<RefCell<Box<dyn RuleOutputStream>>>);

    impl RuleOutputStream for SharedOutput {
        fn put_url_rule(&mut self, rule: &UrlRule) -> bool {
            self.0.borrow_mut().put_url_rule(rule)
        }

        fn put_style_rule(&mut self, rule: &StyleRule) -> bool {
            self.0.borrow_mut().put_style_rule(rule)
        }

        fn finish(&mut self) -> bool {
            self.0.borrow_mut().finish()
        }
    }

    fn get_some_rules() -> Vec<String> {
        [
            "example.com",
            "||ex.com$image",
            "|http://example.com/?key=value$~third-party,domain=ex.com",
            "&key1=value1&key2=value2|$script,image,font",
            "@@allowlisted.com$document,domain=example.com|~sub.example.com",
            "@@allowlisted.com$match-case,document,domain=another.example.com",
            "host$websocket",
            "###absolute_evil_id",
            "#@#absolute_good_id",
            "domain1.com,domain1.com###id",
        ]
        .map(str::to_owned)
        .to_vec()
    }

    fn get_some_chrome_unfriendly_rules() -> Vec<String> {
        [
            "/a[0-9].com/$image",
            "a.com$image,popup",
            "a.com$popup",
            "a.com$~image",
            "a.com$~popup",
            "a.com$~image,~popup",
            "@@a.com$subdocument,document",
            "@@a.com$document,generichide",
            "@@a.com$document",
            "@@a.com$genericblock",
            "@@a.com$elemhide",
            "@@a.com$generichide",
            "@@a.com$elemhide,generichide",
            "@@a.com$image,elemhide,generichide",
            "a.com$image,~image",
        ]
        .map(str::to_owned)
        .to_vec()
    }

    fn get_many_rules() -> Vec<String> {
        const NUMBER_OF_URL_RULES: usize = 10_123;
        const NUMBER_OF_STYLE_RULES: usize = 5_321;
        let mut text_rules = Vec::new();
        for i in 0..NUMBER_OF_URL_RULES {
            let mut text_rule = String::new();
            if i & 3 == 0 {
                text_rule += "@@";
            }
            if i & 1 == 1 {
                text_rule += "sub.";
            }
            text_rule += &format!("example{i}.com");
            text_rule.push('$');
            text_rule += if i & 7 != 0 { "script" } else { "image" };
            if i & 1 == 1 {
                text_rule += ",domain=example.com|~but_not.example.com";
            }
            text_rules.push(text_rule);
        }
        for i in 0..NUMBER_OF_STYLE_RULES {
            let mut text_rule = "domain.com".to_owned();
            text_rule += if i & 3 != 0 { "##" } else { "#@#" };
            text_rule += &format!("#id{i}");
            text_rules.push(text_rule);
        }
        text_rules
    }

    /// `ReadHalfRulesOfTestRulesetAndExpectContents`: takes every other rule of
    /// each kind, while the stream is read.
    fn read_half_rules_and_expect_contents(
        ruleset_file: &ScopedTempRulesetFile,
        expected_contents: &TestRulesetContents,
    ) {
        let mut input = ruleset_file.open_for_input();
        let mut contents = TestRulesetContents::default();
        let mut take_url_rule = true;
        let mut take_style_rule = true;
        loop {
            let rule_type = input.fetch_next_rule();
            if rule_type == RuleType::RULE_TYPE_UNSPECIFIED {
                break;
            }
            if rule_type == RuleType::RULE_TYPE_URL {
                if take_url_rule {
                    contents.url_rules.push(input.get_url_rule());
                }
                take_url_rule = !take_url_rule;
            } else {
                assert_eq!(RuleType::RULE_TYPE_STYLE, rule_type);
                if take_style_rule {
                    contents.style_rules.push(input.get_style_rule());
                }
                take_style_rule = !take_style_rule;
            }
        }
        assert!(contents.equals(expected_contents));
    }

    const ALL_FORMATS: [RulesetFormat; 3] = [
        RulesetFormat::FilterList,
        RulesetFormat::Proto,
        RulesetFormat::UnindexedRuleset,
    ];

    #[test]
    fn write_and_read_ruleset() {
        for small_or_big in [false, true] {
            let mut contents = TestRulesetContents::default();
            if small_or_big {
                contents.append_rules(&get_many_rules(), false);
            } else {
                contents.append_rules(&get_some_rules(), false);
            }
            // The style rules that have domains come first.
            let (mut site_specific, generic): (Vec<StyleRule>, Vec<StyleRule>) = contents
                .style_rules
                .clone()
                .into_iter()
                .partition(|rule| !rule.domains.is_empty());
            site_specific.extend(generic);
            contents.style_rules = site_specific;

            for format in ALL_FORMATS {
                let ruleset_file = ScopedTempRulesetFile::new(format);
                ruleset_file.write_ruleset(&contents);
                assert!(ruleset_file.read_contents().equals(&contents));
            }
        }
    }

    #[test]
    fn sort_style_rules_in_proto() {
        let generic_rule = StyleRule {
            selector: Some(".generic".to_owned()),
            ..StyleRule::default()
        };
        let site_rule = StyleRule {
            selector: Some(".site".to_owned()),
            domains: vec![DomainListItem {
                domain: Some("example.com".to_owned()),
                ..DomainListItem::default()
            }],
            ..StyleRule::default()
        };
        let mut contents = TestRulesetContents::default();
        // The site rule is added first, then the generic rule.
        contents.style_rules.push(site_rule);
        contents.style_rules.push(generic_rule);

        let ruleset_file = ScopedTempRulesetFile::new(RulesetFormat::Proto);
        ruleset_file.write_ruleset(&contents);
        let read_contents = ruleset_file.read_contents();
        assert_eq!(2, read_contents.style_rules.len());
        // The site-specific rule is moved to the front.
        assert_eq!(".site", read_contents.style_rules[0].selector());
        assert_eq!(".generic", read_contents.style_rules[1].selector());
    }

    #[test]
    fn write_and_read_half_ruleset() {
        let mut contents = TestRulesetContents::default();
        contents.append_rules(&get_many_rules(), false);

        let mut half_contents = TestRulesetContents::default();
        for rule in contents.url_rules.iter().step_by(2) {
            half_contents.url_rules.push(rule.clone());
        }
        for rule in contents.style_rules.iter().step_by(2) {
            half_contents.style_rules.push(rule.clone());
        }

        for format in ALL_FORMATS {
            let ruleset_file = ScopedTempRulesetFile::new(format);
            ruleset_file.write_ruleset(&contents);
            read_half_rules_and_expect_contents(&ruleset_file, &half_contents);
        }
    }

    #[test]
    fn transfer_all_rules_to_same_stream() {
        let mut contents = TestRulesetContents::default();
        contents.append_rules(&get_many_rules(), false);
        let source_ruleset = ScopedTempRulesetFile::new(RulesetFormat::FilterList);
        let target_ruleset = ScopedTempRulesetFile::new(RulesetFormat::FilterList);
        source_ruleset.write_ruleset(&contents);

        let mut input = source_ruleset.open_for_input();
        let shared = Rc::new(RefCell::new(target_ruleset.open_for_output()));
        let mut url_output = SharedOutput(shared.clone());
        let mut style_output = SharedOutput(shared.clone());
        assert!(transfer_rules(
            &mut *input,
            Some(&mut url_output),
            Some(&mut style_output),
            0
        ));
        assert!(shared.borrow_mut().finish());
        drop(input);
        drop(url_output);
        drop(style_output);
        drop(shared);
        assert!(target_ruleset.read_contents().equals(&contents));
    }

    #[test]
    fn transfer_url_rules_to_one_stream() {
        let mut contents = TestRulesetContents::default();
        contents.append_rules(&get_many_rules(), false);
        let source_ruleset = ScopedTempRulesetFile::new(RulesetFormat::FilterList);
        let target_ruleset = ScopedTempRulesetFile::new(RulesetFormat::FilterList);
        source_ruleset.write_ruleset(&contents);

        let mut input = source_ruleset.open_for_input();
        let mut output = target_ruleset.open_for_output();
        assert!(transfer_rules(&mut *input, Some(&mut *output), None, 0));
        assert!(output.finish());
        drop(input);
        drop(output);

        contents.style_rules.clear();
        assert!(target_ruleset.read_contents().equals(&contents));
    }

    #[test]
    fn transfer_style_rules_to_one_stream() {
        let mut contents = TestRulesetContents::default();
        contents.append_rules(&get_many_rules(), false);
        let source_ruleset = ScopedTempRulesetFile::new(RulesetFormat::FilterList);
        let target_ruleset = ScopedTempRulesetFile::new(RulesetFormat::FilterList);
        source_ruleset.write_ruleset(&contents);

        let mut input = source_ruleset.open_for_input();
        let mut output = target_ruleset.open_for_output();
        assert!(transfer_rules(&mut *input, None, Some(&mut *output), 0));
        assert!(output.finish());
        drop(input);
        drop(output);

        contents.url_rules.clear();
        assert!(target_ruleset.read_contents().equals(&contents));
    }

    #[test]
    fn transfer_all_rules_to_different_streams() {
        let mut contents = TestRulesetContents::default();
        contents.append_rules(&get_many_rules(), false);
        let source_ruleset = ScopedTempRulesetFile::new(RulesetFormat::FilterList);
        let target_ruleset_url = ScopedTempRulesetFile::new(RulesetFormat::FilterList);
        let target_ruleset_css = ScopedTempRulesetFile::new(RulesetFormat::FilterList);
        source_ruleset.write_ruleset(&contents);

        let mut input = source_ruleset.open_for_input();
        let mut output_url = target_ruleset_url.open_for_output();
        let mut output_css = target_ruleset_css.open_for_output();
        assert!(transfer_rules(
            &mut *input,
            Some(&mut *output_url),
            Some(&mut *output_css),
            0
        ));
        assert!(output_url.finish());
        assert!(output_css.finish());
        drop(input);
        drop(output_url);
        drop(output_css);

        let only_url_rules = TestRulesetContents {
            url_rules: contents.url_rules.clone(),
            style_rules: Vec::new(),
        };
        assert!(target_ruleset_url.read_contents().equals(&only_url_rules));
        contents.url_rules.clear();
        assert!(target_ruleset_css.read_contents().equals(&contents));
    }

    #[test]
    fn transfer_rules_and_discard_regexp_rules() {
        let mut contents = TestRulesetContents::default();
        contents.append_rules(&get_many_rules(), false);
        let source_ruleset = ScopedTempRulesetFile::new(RulesetFormat::FilterList);
        let target_ruleset = ScopedTempRulesetFile::new(RulesetFormat::FilterList);
        source_ruleset.write_ruleset(&contents);

        let mut input = source_ruleset.open_for_input();
        let mut output = target_ruleset.open_for_output();
        assert!(transfer_rules(&mut *input, Some(&mut *output), None, 54));
        assert!(output.finish());
        drop(input);
        drop(output);

        contents
            .url_rules
            .retain(|rule| rule.url_pattern_type() != UrlPatternType::URL_PATTERN_TYPE_REGEXP);
        contents.style_rules.clear();
        assert!(target_ruleset.read_contents().equals(&contents));
    }

    #[test]
    fn transfer_rules_chrome_version() {
        let mut contents = TestRulesetContents::default();
        contents.append_rules(&get_some_chrome_unfriendly_rules(), false);
        contents.append_rules(&get_many_rules(), false);
        let source_ruleset = ScopedTempRulesetFile::new(RulesetFormat::FilterList);
        source_ruleset.write_ruleset(&contents);

        for chrome_version in [0, 54, 59] {
            let mut expected_contents = TestRulesetContents::default();
            for mut url_rule in contents.url_rules.clone() {
                if delete_url_rule_or_amend(&mut url_rule, chrome_version) {
                    continue;
                }
                expected_contents.url_rules.push(url_rule);
            }

            let target_ruleset = ScopedTempRulesetFile::new(RulesetFormat::FilterList);
            let mut output = target_ruleset.open_for_output();
            let mut input = source_ruleset.open_for_input();
            assert!(transfer_rules(
                &mut *input,
                Some(&mut *output),
                None,
                chrome_version
            ));
            assert!(output.finish());
            drop(input);
            drop(output);
            assert!(target_ruleset.read_contents().equals(&expected_contents));
        }
    }

    #[test]
    fn transfer_rules_from_filter_list_with_unsupported_options() {
        let mut text_rules = get_some_rules();
        // One rule, `#@#absolute_good_id`, is dropped: it is a global rule
        // without anchors, which is unsupported and slow.
        let number_of_correct_rules = text_rules.len() - 1;
        // Several rules have non-critical parse errors.
        text_rules.insert(0, "host1$donottrack".to_owned());
        text_rules.push(String::new());
        let middle = text_rules.len() / 2;
        text_rules.insert(middle, "host3$collapse".to_owned());
        // A style rule with `~` is unsupported, and is ignored.
        text_rules.push("example.com,~however.example.com##div.blocked_class".to_owned());

        let source_ruleset = ScopedTempRulesetFile::new(RulesetFormat::FilterList);
        let target_ruleset = ScopedTempRulesetFile::new(RulesetFormat::FilterList);
        // All the rules are written to the source file.
        fs::write(source_ruleset.ruleset_path(), text_rules.join("\n"))
            .expect("write the source rules");

        // The rules that have no errors are kept.
        let mut contents = TestRulesetContents::default();
        contents.append_rules(&text_rules, true);
        {
            let mut input = source_ruleset.open_for_input();
            let shared = Rc::new(RefCell::new(target_ruleset.open_for_output()));
            let mut url_output = SharedOutput(shared.clone());
            let mut style_output = SharedOutput(shared.clone());
            assert!(transfer_rules(
                &mut *input,
                Some(&mut url_output),
                Some(&mut style_output),
                0
            ));
            assert!(shared.borrow_mut().finish());
        }
        assert_eq!(
            number_of_correct_rules,
            contents.url_rules.len() + contents.style_rules.len()
        );
        assert!(target_ruleset.read_contents().equals(&contents));
    }

    #[test]
    fn filter_style_rules() {
        let text_rules: Vec<String> = [
            "##.class",          // Supported: global with class anchor.
            "###id",             // Supported: global with id anchor.
            "example.com##div",  // Supported: site-specific tag.
            "##div",             // Unsupported: global tag.
            "~example.com##div", // Unsupported: `~` in domains is not allowed
            // for style rules.
            "##div:hover", // Unsupported: global pseudo.
            "example.com##:hover", // Unsupported: site-specific pseudo without
                           // an anchor.
        ]
        .map(str::to_owned)
        .to_vec();

        let mut contents = TestRulesetContents::default();
        contents.append_rules(&text_rules, true);
        // Only the first three rules are kept.
        assert_eq!(3, contents.style_rules.len());
        assert_eq!(".class", contents.style_rules[0].selector());
        assert_eq!("#id", contents.style_rules[1].selector());
        assert_eq!("div", contents.style_rules[2].selector());
        // The anchors are extracted.
        assert_eq!(vec!["class".to_owned()], contents.style_rules[0].classes);
        assert_eq!(vec!["id".to_owned()], contents.style_rules[1].ids);

        // The raw unsupported rules are transferred too.
        let source_ruleset = ScopedTempRulesetFile::new(RulesetFormat::FilterList);
        fs::write(source_ruleset.ruleset_path(), text_rules.join("\n"))
            .expect("write the source rules");
        for format in ALL_FORMATS {
            let target_ruleset = ScopedTempRulesetFile::new(format);
            let mut input = source_ruleset.open_for_input();
            let mut output = target_ruleset.open_for_output();
            assert!(transfer_rules(&mut *input, None, Some(&mut *output), 0));
            assert!(output.finish());
            drop(input);
            drop(output);

            let target_contents = target_ruleset.read_contents();
            assert_eq!(3, target_contents.style_rules.len(), "format {format:?}");
            if format == RulesetFormat::Proto {
                assert_eq!("div", target_contents.style_rules[0].selector());
                assert_eq!(".class", target_contents.style_rules[1].selector());
                assert_eq!("#id", target_contents.style_rules[2].selector());
                assert_eq!(
                    vec!["class".to_owned()],
                    target_contents.style_rules[1].classes
                );
                assert_eq!(vec!["id".to_owned()], target_contents.style_rules[2].ids);
            } else {
                assert_eq!(".class", target_contents.style_rules[0].selector());
                assert_eq!("#id", target_contents.style_rules[1].selector());
                assert_eq!("div", target_contents.style_rules[2].selector());
                if format == RulesetFormat::UnindexedRuleset {
                    assert_eq!(
                        vec!["class".to_owned()],
                        target_contents.style_rules[0].classes
                    );
                    assert_eq!(vec!["id".to_owned()], target_contents.style_rules[1].ids);
                }
            }
        }
    }

    #[test]
    fn delete_url_rule_or_amend_cases() {
        struct TestCase {
            rule: &'static str,
            /// `None` means that the rule is dropped for Chrome 54.
            chrome_54_rule: Option<&'static str>,
            chrome_59_rule: Option<&'static str>,
        }
        // "#0" stands for the rule itself, and "#54" for the Chrome 54 rule.
        let test_cases = [
            TestCase {
                rule: "/a[0-9].com/$image",
                chrome_54_rule: None,
                chrome_59_rule: None,
            },
            TestCase {
                rule: "a.com$image,popup",
                chrome_54_rule: Some("a.com$image,~popup"),
                chrome_59_rule: Some("#54"),
            },
            TestCase {
                rule: "a.com$popup",
                chrome_54_rule: None,
                chrome_59_rule: None,
            },
            TestCase {
                rule: "a.com$~image",
                chrome_54_rule: Some("a.com$~image,~popup,~websocket,~webtransport,~webbundle"),
                chrome_59_rule: Some("#0"),
            },
            TestCase {
                rule: "a.com$~popup",
                chrome_54_rule: Some("a.com$~popup,~websocket,~webtransport,~webbundle"),
                chrome_59_rule: Some("a.com"),
            },
            TestCase {
                rule: "a.com$~image,~popup",
                chrome_54_rule: Some("a.com$~image,~popup,~websocket,~webtransport,~webbundle"),
                chrome_59_rule: Some("#0"),
            },
            TestCase {
                rule: "@@a.com$subdocument,document",
                chrome_54_rule: Some("#0"),
                chrome_59_rule: Some("#0"),
            },
            TestCase {
                rule: "@@a.com$document,generichide",
                chrome_54_rule: Some("@@a.com$document"),
                chrome_59_rule: Some("#54"),
            },
            TestCase {
                rule: "@@a.com$document",
                chrome_54_rule: Some("#0"),
                chrome_59_rule: Some("#0"),
            },
            TestCase {
                rule: "@@a.com$genericblock",
                chrome_54_rule: Some("#0"),
                chrome_59_rule: Some("#0"),
            },
            TestCase {
                rule: "@@a.com$elemhide",
                chrome_54_rule: None,
                chrome_59_rule: None,
            },
            TestCase {
                rule: "@@a.com$generichide",
                chrome_54_rule: None,
                chrome_59_rule: None,
            },
            TestCase {
                rule: "@@a.com$elemhide,generichide",
                chrome_54_rule: None,
                chrome_59_rule: None,
            },
            TestCase {
                rule: "@@a.com$image,elemhide,generichide",
                chrome_54_rule: Some("@@a.com$image"),
                chrome_59_rule: Some("#54"),
            },
            TestCase {
                rule: "a.com$image,~image",
                chrome_54_rule: None,
                chrome_59_rule: None,
            },
        ];

        let get_target_rule = |test: &TestCase, target: &str| -> UrlRule {
            let text = match target {
                "#0" => test.rule,
                "#54" => test.chrome_54_rule.unwrap_or_default(),
                other => other,
            };
            let mut parser = TextRuleParser::new();
            assert_eq!(RuleType::RULE_TYPE_URL, parser.parse(text));
            parser.url_rule().to_protobuf()
        };

        for test in &test_cases {
            let mut parser = TextRuleParser::new();
            assert_eq!(RuleType::RULE_TYPE_URL, parser.parse(test.rule));
            let current_rule = parser.url_rule().to_protobuf();

            let mut modified_rule = current_rule.clone();
            assert!(!delete_url_rule_or_amend(&mut modified_rule, 0));
            assert!(are_url_rules_equal(&modified_rule, &current_rule));

            modified_rule = current_rule.clone();
            assert_eq!(
                test.chrome_54_rule.is_none(),
                delete_url_rule_or_amend(&mut modified_rule, 54),
                "rule {}",
                test.rule
            );
            if let Some(target) = test.chrome_54_rule {
                assert!(are_url_rules_equal(
                    &modified_rule,
                    &get_target_rule(test, target)
                ));
            }

            modified_rule = current_rule.clone();
            assert_eq!(
                test.chrome_59_rule.is_none(),
                delete_url_rule_or_amend(&mut modified_rule, 59),
                "rule {}",
                test.rule
            );
            if let Some(target) = test.chrome_59_rule {
                assert!(are_url_rules_equal(
                    &modified_rule,
                    &get_target_rule(test, target)
                ));
            }
        }
    }

    #[test]
    fn output_stream_reports_a_failed_write() {
        // A writer that fails: the stream then reports the error.
        struct FailingWriter;
        impl Write for FailingWriter {
            fn write(&mut self, _buf: &[u8]) -> std::io::Result<usize> {
                Err(std::io::Error::other("disk full"))
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let mut output =
            create_rule_output_stream(Box::new(FailingWriter), RulesetFormat::FilterList)
                .expect("the format is supported");
        let mut parser = TextRuleParser::new();
        assert_eq!(RuleType::RULE_TYPE_URL, parser.parse("a.com"));
        let rule = parser.url_rule().to_protobuf();
        assert!(!output.put_url_rule(&rule));
        assert!(!output.finish());
    }

    #[test]
    fn unsupported_format_gives_no_stream() {
        assert!(
            create_rule_output_stream(Box::new(Vec::new()), RulesetFormat::Undefined).is_none()
        );
        assert!(
            create_rule_input_stream(Box::new(std::io::empty()), RulesetFormat::Undefined)
                .is_none()
        );
    }

    #[test]
    fn is_trivial_parse_error_counts_only_real_errors() {
        // An empty line is a trivial error, which is not reported.
        let mut input = create_rule_input_stream(
            Box::new(Cursor::new(b"\n".to_vec())),
            RulesetFormat::FilterList,
        )
        .expect("the format is supported");
        assert_eq!(RuleType::RULE_TYPE_UNSPECIFIED, input.fetch_next_rule());
        assert!(is_trivial_parse_error(ErrorCode::EmptyRule));
        assert!(is_trivial_parse_error(ErrorCode::None));
        assert!(!is_trivial_parse_error(ErrorCode::UnknownOption));

        let mut stream = FilterListRuleInputStream {
            parser: RuleParser::new(),
            input: Box::new(Cursor::new(b"host$notanoption\n".to_vec())),
            reported_errors: 0,
        };
        assert_eq!(RuleType::RULE_TYPE_UNSPECIFIED, stream.fetch_next_rule());
        assert_eq!(1, stream.reported_error_count());
    }

    #[test]
    fn proto_input_that_does_not_parse_gives_no_stream() {
        let bytes: &[u8] = &[0xff, 0xff, 0xff];
        assert!(
            create_rule_input_stream(Box::new(BufReader::new(bytes)), RulesetFormat::Proto)
                .is_none()
        );
    }
}
