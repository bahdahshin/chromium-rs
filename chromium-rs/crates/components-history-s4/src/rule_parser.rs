// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/subresource_filter/tools/rule_parser/rule_parser.{h,cc}`.
//!
//! The C++ nested types `RuleParser::ParseError` and
//! `RuleParser::ParseError::ErrorCode` are [`ParseError`] and [`ErrorCode`].
//! Where the C++ stores `std::string::npos` for "no error position", the
//! Rust stores `None`. The C++ `operator<<` is the [`fmt::Display`]
//! implementation of [`ParseError`].
//!
//! `RuleType` of a parser that has not parsed anything is
//! `RULE_TYPE_UNSPECIFIED`, as the C++ comment says. The C++ constructor does
//! not initialize that member.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::OnceLock;

use chromium_proto::components::url_pattern_index::proto::rules::{
    ActivationType, AnchorType, ElementType,
};
use components_autofill_s10::rule_options::{
    type_mask_for_activation, type_mask_for_element, ACTIVATION_TYPES, DEPRECATED_ELEMENT_TYPES,
    ELEMENT_TYPES,
};
use components_leveldb_proto_s3::rule::{RuleType, StyleRule, TriState, UrlRule};

/// `RuleParser::ParseError`: detailed information about a parse error.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ParseError {
    /// The error that occurred, or `ErrorCode::None` on success.
    pub error_code: ErrorCode,
    /// A copy of the parsed line. If no error occurred, it is empty.
    pub line: String,
    /// Position of the byte in `line` that introduced the error. `Some` if
    /// `error_code` is not `ErrorCode::None`.
    pub error_index: Option<usize>,
}

/// `RuleParser::ParseError::ErrorCode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ErrorCode {
    /// Parsing was successful.
    #[default]
    None,
    /// The parsed line does not contain any rule.
    EmptyRule,
    /// Used wrong syntax for an allowlist rule.
    BadAllowlistSyntax,
    /// Using of unknown option in a URL rule.
    UnknownOption,
    /// Used negation for a non-tristate option.
    NotATristateOption,
    /// Used a deprecated option.
    DeprecatedOption,
    /// The option applies to allowlist rules only.
    AllowlistOnlyOption,
    /// A valued option is used without a value.
    NoValueProvided,
    /// Using of a wrong delimiter in a CSS rule.
    WrongCssRuleDelim,
    /// No CSS selector specified in a CSS rule.
    EmptyCssSelector,
    /// Using not currently supported EasyList feature.
    UnsupportedFeature,
}

/// `RuleParser`: parses one line of an EasyList-style filter list.
#[derive(Clone, Debug)]
pub struct RuleParser {
    parse_error: ParseError,
    rule_type: RuleType,
    url_rule: UrlRule,
    style_rule: StyleRule,
}

impl Default for RuleParser {
    fn default() -> Self {
        Self::new()
    }
}

impl RuleParser {
    /// `RuleParser::RuleParser()`.
    pub fn new() -> Self {
        Self {
            parse_error: ParseError::default(),
            rule_type: RuleType::RULE_TYPE_UNSPECIFIED,
            url_rule: UrlRule::default(),
            style_rule: StyleRule {
                is_allowlist: false,
                domains: Vec::new(),
                selector: String::new(),
            },
        }
    }

    /// `RuleParser::GetParseErrorCodeDescription`: a human-readable
    /// explanation of a parsing error.
    pub fn get_parse_error_code_description(code: ErrorCode) -> &'static str {
        match code {
            ErrorCode::None => "Ok",
            ErrorCode::EmptyRule => "The rule is empty",
            ErrorCode::BadAllowlistSyntax => "Wrong allowlist rule syntax",
            ErrorCode::UnknownOption => "Unknown URL rule option",
            ErrorCode::NotATristateOption => "Unexpected '~', the option is not invertable",
            ErrorCode::DeprecatedOption => "The option is deprecated",
            ErrorCode::AllowlistOnlyOption => "The option can be used with allowlist rules only",
            ErrorCode::NoValueProvided => "Expected '=', the option requires a value",
            ErrorCode::WrongCssRuleDelim => "Wrong CSS rule delimiter",
            ErrorCode::EmptyCssSelector => "Expected non-empty CSS selector",
            ErrorCode::UnsupportedFeature => "The feature is not currently supported",
        }
    }

    /// `RuleParser::Parse`: parses a rule from `line`. Returns the type of the
    /// rule, or `RULE_TYPE_UNSPECIFIED` on error. When parsing a URL rule, the
    /// URL syntax is not verified. When parsing a CSS rule, the CSS selector
    /// syntax is not verified.
    pub fn parse(&mut self, line: &str) -> RuleType {
        self.rule_type = RuleType::RULE_TYPE_UNSPECIFIED;
        self.parse_error = ParseError::default();

        // Strip all leading and trailing whitespaces.
        let part = trim_whitespace_ascii(line);
        // Check whether it's a trivial rule.
        if part.is_empty() {
            self.set_parse_error(ErrorCode::EmptyRule, line, line);
            return RuleType::RULE_TYPE_UNSPECIFIED;
        }

        // Check whether it's a comment.
        if part.starts_with('!') || part.starts_with('[') {
            self.rule_type = RuleType::RULE_TYPE_COMMENT;
            return self.rule_type;
        }

        // Suppose it is a CSS rule if a CSS-selector separator character ('#')
        // is present, followed by '#' or '@'.
        let mut css_separator_pos = part.find('#');
        while let Some(pos) = css_separator_pos {
            match part.as_bytes().get(pos + 1) {
                None => {
                    css_separator_pos = None;
                    break;
                }
                // CSS rule starter.
                Some(&b'#') | Some(&b'@') => break,
                Some(_) => {
                    css_separator_pos = part
                        .get(pos + 1..)
                        .and_then(|rest| rest.find('#'))
                        .map(|p| p + pos + 1);
                }
            }
        }

        self.rule_type = match css_separator_pos {
            Some(start) => self.parse_style_rule(line, part, start),
            // Else assume we read a URL filtering rule.
            None => self.parse_url_rule(line, part),
        };
        self.rule_type
    }

    /// The error diagnostics for the latest parsed line.
    pub fn parse_error(&self) -> &ParseError {
        &self.parse_error
    }

    /// The type of the last parsed rule.
    pub fn rule_type(&self) -> RuleType {
        self.rule_type
    }

    /// The last parsed URL filtering rule. Its content is undefined if
    /// `rule_type()` is not `RULE_TYPE_URL`.
    pub fn url_rule(&self) -> &UrlRule {
        &self.url_rule
    }

    /// The last parsed CSS element hiding rule. Its content is undefined if
    /// `rule_type()` is not `RULE_TYPE_STYLE`.
    pub fn style_rule(&self) -> &StyleRule {
        &self.style_rule
    }

    /// `RuleParser::ParseUrlRule`: parses `part`, which is inside `origin`,
    /// into `url_rule`.
    fn parse_url_rule(&mut self, origin: &str, part: &str) -> RuleType {
        assert!(!part.is_empty());
        let mut part = part;
        self.url_rule = UrlRule::default();

        // Check whether it's an allowlist rule.
        if let Some(rest) = part.strip_prefix('@') {
            part = rest;
            match part.strip_prefix('@') {
                Some(rest) => part = rest,
                None => {
                    self.set_parse_error(ErrorCode::BadAllowlistSyntax, origin, part);
                    return RuleType::RULE_TYPE_UNSPECIFIED;
                }
            }
            self.url_rule.is_allowlist = true;
        }

        let mut options_start = part.rfind('$');
        // If the URL pattern is a regular expression, `options_start` might
        // point to a character inside the pattern. Such rules end with '/', so
        // they have no options.
        if part.ends_with('/') {
            options_start = None;
        }

        if let Some(start) = options_start {
            let options = part.get(start + 1..).unwrap_or_default();
            if !self.parse_url_rule_options(origin, options) {
                return RuleType::RULE_TYPE_UNSPECIFIED;
            }
            part = part.get(..start).unwrap_or_default();
        }

        // Check for a left anchor.
        if let Some(rest) = part.strip_prefix('|') {
            part = rest;
            if let Some(rest) = part.strip_prefix('|') {
                part = rest;
                self.url_rule.anchor_left = AnchorType::ANCHOR_TYPE_SUBDOMAIN;
            } else {
                self.url_rule.anchor_left = AnchorType::ANCHOR_TYPE_BOUNDARY;
            }
        }

        // Check for a right anchor.
        if let Some(rest) = part.strip_suffix('|') {
            part = rest;
            self.url_rule.anchor_right = AnchorType::ANCHOR_TYPE_BOUNDARY;
        }

        self.url_rule.url_pattern = part.to_string();
        self.url_rule.canonicalize();

        RuleType::RULE_TYPE_URL
    }

    /// `RuleParser::ParseUrlRuleOptions`: parses the `options` segment of a
    /// URL rule into `url_rule`. Returns false and sets the error if they are
    /// not well formed.
    fn parse_url_rule_options(&mut self, origin: &str, options: &str) -> bool {
        let mut has_seen_element_or_activation_type = false;
        for mut piece in split_nonempty_trimmed(options, ',') {
            let mut tri_state = TriState::Yes;
            if let Some(rest) = piece.strip_prefix('~') {
                piece = rest;
                tri_state = TriState::No;
            }

            let option_name_end = piece.find('=');
            let option_name = match option_name_end {
                Some(end) => piece.get(..end).unwrap_or(piece),
                None => piece,
            };

            let Some(option_details) = keyword_map().get(option_name).copied() else {
                self.set_parse_error(ErrorCode::UnknownOption, origin, option_name);
                return false;
            };

            if tri_state == TriState::No && !option_details.is_tristate() {
                self.set_parse_error(ErrorCode::NotATristateOption, origin, option_name);
                return false;
            }

            if option_details.requires_value() && option_name_end.is_none() {
                self.set_parse_error(ErrorCode::NoValueProvided, origin, option_name);
                return false;
            }

            if option_details.is_allowlist_only() && !self.url_rule.is_allowlist {
                self.set_parse_error(ErrorCode::AllowlistOnlyOption, origin, option_name);
                return false;
            }

            if option_details.is_deprecated() {
                self.set_parse_error(ErrorCode::DeprecatedOption, origin, option_name);
                return false;
            }

            if option_details.is_not_supported() {
                self.set_parse_error(ErrorCode::UnsupportedFeature, origin, option_name);
                return false;
            }

            match option_details.ty {
                OptionType::ElementType => {
                    // The sign of the first element type option encountered
                    // determines whether the unspecified element types will be
                    // included (if the first option is negated) or excluded
                    // (otherwise).
                    let mask = type_mask_for_element(option_details.element_type);
                    match tri_state {
                        TriState::No => self.url_rule.type_mask &= !mask,
                        _ => {
                            if !has_seen_element_or_activation_type {
                                self.url_rule.type_mask = 0;
                            }
                            self.url_rule.type_mask |= mask;
                        }
                    }
                    has_seen_element_or_activation_type = true;
                }
                OptionType::ActivationType => {
                    if !has_seen_element_or_activation_type {
                        self.url_rule.type_mask = 0;
                    }
                    self.url_rule.type_mask |=
                        type_mask_for_activation(option_details.activation_type);
                    has_seen_element_or_activation_type = true;
                }
                OptionType::ThirdParty => self.url_rule.is_third_party = tri_state,
                OptionType::MatchCase => self.url_rule.match_case = true,
                OptionType::Domain => {
                    let value = option_name_end
                        .and_then(|end| piece.get(end + 1..))
                        .unwrap_or_default();
                    self.url_rule.domains = split_nonempty_trimmed(value, '|')
                        .map(str::to_string)
                        .collect();
                }
                // The options that are not supported were rejected above, so
                // the C++ LOG(FATAL) cannot be reached.
                OptionType::Collapse | OptionType::Sitekey | OptionType::DoNotTrack => {
                    panic!("option without a handler reached ParseUrlRuleOptions")
                }
            }
        }

        true
    }

    /// `RuleParser::ParseStyleRule`: parses `part`, which is inside `origin`
    /// and has a '#' separator at `css_section_start`, into `style_rule`.
    fn parse_style_rule(&mut self, origin: &str, part: &str, css_section_start: usize) -> RuleType {
        let mut part = part;
        self.style_rule = StyleRule {
            is_allowlist: false,
            domains: Vec::new(),
            selector: String::new(),
        };

        // Check for a list of domains.
        if css_section_start != 0 {
            let domains = part.get(..css_section_start).unwrap_or_default();
            for domain in split_nonempty_trimmed(domains, ',') {
                // Style rules do not support domain exclusions (~).
                if domain.starts_with('~') {
                    self.set_parse_error(ErrorCode::UnsupportedFeature, origin, domain);
                    return RuleType::RULE_TYPE_UNSPECIFIED;
                }
                self.style_rule.domains.push(domain.to_string());
            }
        }

        part = part.get(css_section_start + 1..).unwrap_or_default();
        if part.is_empty() {
            self.set_parse_error(ErrorCode::WrongCssRuleDelim, origin, part);
            return RuleType::RULE_TYPE_UNSPECIFIED;
        }
        if let Some(rest) = part.strip_prefix('@') {
            self.style_rule.is_allowlist = true;
            part = rest;
        }
        let Some(rest) = part.strip_prefix('#') else {
            self.set_parse_error(ErrorCode::WrongCssRuleDelim, origin, part);
            return RuleType::RULE_TYPE_UNSPECIFIED;
        };
        part = rest;

        if part.is_empty() {
            self.set_parse_error(ErrorCode::EmptyCssSelector, origin, part);
            return RuleType::RULE_TYPE_UNSPECIFIED;
        }

        self.style_rule.selector = part.to_string();
        self.style_rule.canonicalize();
        RuleType::RULE_TYPE_STYLE
    }

    /// `RuleParser::SetParseError`: records `code` at the position of
    /// `error_begin`, which is inside `origin`.
    fn set_parse_error(&mut self, code: ErrorCode, origin: &str, error_begin: &str) {
        assert!(code != ErrorCode::None);
        self.parse_error.error_code = code;
        self.parse_error.line = origin.to_string();
        self.parse_error.error_index = Some(offset_in(origin, error_begin));
    }
}

impl fmt::Display for ParseError {
    /// The C++ `operator<<`: nothing for a successful parse, otherwise the
    /// description, the line, and a caret under the error.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.error_code == ErrorCode::None {
            return Ok(());
        }
        let index = self.error_index.unwrap_or(0);
        writeln!(
            f,
            "(error:{}) {}:",
            index + 1,
            RuleParser::get_parse_error_code_description(self.error_code)
        )?;
        writeln!(f, "{}", self.line)?;
        writeln!(f, "{}^", " ".repeat(index))
    }
}

/// `KeywordMap::OptionType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OptionType {
    ElementType,
    ActivationType,
    ThirdParty,
    Domain,
    Sitekey,
    MatchCase,
    Collapse,
    DoNotTrack,
}

/// `KeywordMap::OptionFlag`: the option requires a value, e.g. 'domain=x'.
const FLAG_REQUIRES_VALUE: u32 = 1;
/// The option allows inversion, e.g. 'image' and '~image'.
const FLAG_IS_TRISTATE: u32 = 2;
/// The option can be used with allowlist rules only.
const FLAG_IS_ALLOWLIST_ONLY: u32 = 4;
/// The option is not supposed to be used any more.
const FLAG_IS_DEPRECATED: u32 = 8;
/// The option is not supported yet.
const FLAG_IS_NOT_SUPPORTED: u32 = 16;
const FLAG_NONE: u32 = 0;

/// `KeywordMap::OptionDetails`: meta-information about one option keyword.
#[derive(Clone, Copy, Debug)]
struct OptionDetails {
    ty: OptionType,
    flags: u32,
    /// Set for `OptionType::ElementType`, otherwise `ELEMENT_TYPE_UNSPECIFIED`.
    element_type: ElementType,
    /// Set for `OptionType::ActivationType`, otherwise
    /// `ACTIVATION_TYPE_UNSPECIFIED`.
    activation_type: ActivationType,
}

impl OptionDetails {
    /// An option that defines a filter for `element_type`. `FLAG_IS_TRISTATE`
    /// is always set.
    fn element(element_type: ElementType, flags: u32) -> Self {
        Self {
            ty: OptionType::ElementType,
            flags: FLAG_IS_TRISTATE | flags,
            element_type,
            activation_type: ActivationType::ACTIVATION_TYPE_UNSPECIFIED,
        }
    }

    /// An option that includes `activation_type` in the rule.
    fn activation(activation_type: ActivationType) -> Self {
        Self {
            ty: OptionType::ActivationType,
            flags: FLAG_IS_ALLOWLIST_ONLY,
            element_type: ElementType::ELEMENT_TYPE_UNSPECIFIED,
            activation_type,
        }
    }

    /// A generic option. Element and activation options use the constructors
    /// above.
    fn generic(ty: OptionType, flags: u32) -> Self {
        assert!(ty != OptionType::ElementType && ty != OptionType::ActivationType);
        Self {
            ty,
            flags,
            element_type: ElementType::ELEMENT_TYPE_UNSPECIFIED,
            activation_type: ActivationType::ACTIVATION_TYPE_UNSPECIFIED,
        }
    }

    fn requires_value(&self) -> bool {
        self.flags & FLAG_REQUIRES_VALUE != 0
    }

    fn is_tristate(&self) -> bool {
        self.flags & FLAG_IS_TRISTATE != 0
    }

    fn is_allowlist_only(&self) -> bool {
        self.flags & FLAG_IS_ALLOWLIST_ONLY != 0
    }

    fn is_deprecated(&self) -> bool {
        self.flags & FLAG_IS_DEPRECATED != 0
    }

    fn is_not_supported(&self) -> bool {
        self.flags & FLAG_IS_NOT_SUPPORTED != 0
    }
}

/// `GetKeywordsMapSingleton()`: the keyword map, built once and shared.
fn keyword_map() -> &'static BTreeMap<&'static str, OptionDetails> {
    static MAP: OnceLock<BTreeMap<&'static str, OptionDetails>> = OnceLock::new();
    MAP.get_or_init(|| {
        let mut map = BTreeMap::new();
        let mut add = |name: &'static str, details: OptionDetails| {
            // `KeywordMap::AddOption`: CHECK that the name is new.
            assert!(map.insert(name, details).is_none());
        };

        // ElementType options.
        for &(element_type, name) in ELEMENT_TYPES.iter() {
            add(name, OptionDetails::element(element_type, FLAG_NONE));
        }
        // Deprecated ElementType options.
        for &(name, maps_to_type) in DEPRECATED_ELEMENT_TYPES.iter() {
            add(
                name,
                OptionDetails::element(maps_to_type, FLAG_IS_DEPRECATED),
            );
        }
        // ActivationType options.
        for &(activation_type, name) in ACTIVATION_TYPES.iter() {
            add(name, OptionDetails::activation(activation_type));
        }

        // Tristate options.
        add(
            "third-party",
            OptionDetails::generic(OptionType::ThirdParty, FLAG_IS_TRISTATE),
        );
        add(
            "collapse",
            OptionDetails::generic(
                OptionType::Collapse,
                FLAG_IS_TRISTATE | FLAG_IS_NOT_SUPPORTED,
            ),
        );
        // Flag options.
        add(
            "match-case",
            OptionDetails::generic(OptionType::MatchCase, FLAG_NONE),
        );
        add(
            "donottrack",
            OptionDetails::generic(OptionType::DoNotTrack, FLAG_IS_NOT_SUPPORTED),
        );
        // Value options.
        add(
            "sitekey",
            OptionDetails::generic(
                OptionType::Sitekey,
                FLAG_REQUIRES_VALUE | FLAG_IS_NOT_SUPPORTED,
            ),
        );
        add(
            "domain",
            OptionDetails::generic(OptionType::Domain, FLAG_REQUIRES_VALUE),
        );
        map
    })
}

/// `base::TrimWhitespaceASCII` with `TRIM_ALL`.
fn trim_whitespace_ascii(s: &str) -> &str {
    s.trim_matches(|c: char| matches!(c, ' ' | '\t' | '\n' | '\u{0B}' | '\u{0C}' | '\r'))
}

/// `base::SplitStringPiece` with `TRIM_WHITESPACE` and `SPLIT_WANT_NONEMPTY`:
/// each piece is trimmed, and the pieces that are empty after trimming are
/// dropped. The pieces are sub-slices of `s`.
fn split_nonempty_trimmed(s: &str, separator: char) -> impl Iterator<Item = &str> {
    s.split(separator)
        .map(trim_whitespace_ascii)
        .filter(|piece| !piece.is_empty())
}

/// The byte offset of `sub` inside `origin`. `sub` must be a sub-slice of
/// `origin`, as in the C++ pointer arithmetic.
fn offset_in(origin: &str, sub: &str) -> usize {
    let base = origin.as_ptr() as usize;
    let start = sub.as_ptr() as usize;
    assert!(start >= base && start - base <= origin.len());
    start - base
}

#[cfg(test)]
mod tests;
