// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/subresource_filter/tools/rule_parser/rule.{h,cc}`: the
//! filtering and hiding rules parsed from EasyList, and their protobuf form.
//!
//! The C++ overloads `ToString` for the two protobuf rule types. Here they are
//! [`url_rule_to_string`] and [`style_rule_to_string`]. The C++
//! `operator<<` for the two rule types is the [`fmt::Display`] implementation.

use std::fmt;

use chromium_proto::components::url_pattern_index::proto::rules as proto;
use components_autofill_s10::rule_options::{
    type_mask_for_element, ACTIVATION_TYPES, ACTIVATION_TYPES_SHIFT, ALL_ACTIVATION_TYPES,
    ALL_ELEMENT_TYPES, DEFAULT_ELEMENT_TYPES, ELEMENT_TYPES,
};

pub use components_autofill_s10::rule_options::TypeMask;
pub use proto::{AnchorType, RuleType, UrlPatternType};

/// `subresource_filter::TriState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TriState {
    DontCare = 0,
    Yes = 1,
    No = 2,
}

/// `UrlRule`: a single URL filtering rule as parsed from EasyList.
#[derive(Clone, Debug)]
pub struct UrlRule {
    /// This is an allowlist rule (aka rule-level exception).
    pub is_allowlist: bool,
    /// An anchor used at the beginning of the URL pattern.
    pub anchor_left: AnchorType,
    /// The same for the end of the pattern. Never equals to
    /// `ANCHOR_TYPE_SUBDOMAIN`.
    pub anchor_right: AnchorType,
    /// Restriction to first-party/third-party requests.
    pub is_third_party: TriState,
    /// Apply the filter only to addresses with matching case.
    pub match_case: bool,
    /// A bitmask that reflects what element types to block or allow, and what
    /// kinds of activation types to associate this rule with.
    pub type_mask: TypeMask,
    /// The list of domains to be included or excluded from the filter's
    /// affected set. A string that starts with '~' excludes its domain.
    pub domains: Vec<String>,
    /// The type of the URL pattern's format.
    pub url_pattern_type: UrlPatternType,
    /// A URL pattern in either of the formats of `url_pattern_type`.
    pub url_pattern: String,
}

impl Default for UrlRule {
    /// `UrlRule::UrlRule()`: an empty blocklist rule. The URL pattern is empty,
    /// not case sensitive and not anchored, the domain list is empty, and the
    /// rule is associated with all element types except POPUP, and none of the
    /// activation types.
    fn default() -> Self {
        Self {
            is_allowlist: false,
            anchor_left: AnchorType::ANCHOR_TYPE_NONE,
            anchor_right: AnchorType::ANCHOR_TYPE_NONE,
            is_third_party: TriState::DontCare,
            match_case: false,
            type_mask: DEFAULT_ELEMENT_TYPES,
            domains: Vec::new(),
            url_pattern_type: UrlPatternType::URL_PATTERN_TYPE_SUBSTRING,
            url_pattern: String::new(),
        }
    }
}

impl PartialEq for UrlRule {
    /// `UrlRule::operator==`. As in C++, the anchors and `is_third_party` are
    /// compared only through what this function lists: `anchor_left` and
    /// `anchor_right` are not compared.
    fn eq(&self, other: &Self) -> bool {
        self.is_allowlist == other.is_allowlist
            && self.is_third_party == other.is_third_party
            && self.match_case == other.match_case
            && self.type_mask == other.type_mask
            && self.domains == other.domains
            && self.url_pattern_type == other.url_pattern_type
            && self.url_pattern == other.url_pattern
    }
}

impl UrlRule {
    /// `UrlRule::ToProtobuf`: the protobuf representation of the rule.
    pub fn to_protobuf(&self) -> proto::UrlRule {
        let mut result = proto::UrlRule {
            semantics: Some(if self.is_allowlist {
                proto::RuleSemantics::RULE_SEMANTICS_ALLOWLIST
            } else {
                proto::RuleSemantics::RULE_SEMANTICS_BLOCKLIST
            }),
            source_type: Some(match self.is_third_party {
                TriState::DontCare => proto::SourceType::SOURCE_TYPE_ANY,
                TriState::Yes => proto::SourceType::SOURCE_TYPE_THIRD_PARTY,
                TriState::No => proto::SourceType::SOURCE_TYPE_FIRST_PARTY,
            }),
            ..proto::UrlRule::default()
        };

        if self.type_mask & ALL_ELEMENT_TYPES != 0 {
            result.element_types = Some((self.type_mask & ALL_ELEMENT_TYPES) as i32);
        }
        if self.type_mask & ALL_ACTIVATION_TYPES != 0 {
            result.activation_types =
                Some(((self.type_mask & ALL_ACTIVATION_TYPES) >> ACTIVATION_TYPES_SHIFT) as i32);
        }

        for domain in &self.domains {
            let mut item = proto::DomainListItem::default();
            if !domain.is_empty() {
                if let Some(stripped) = domain.strip_prefix('~') {
                    item.domain = Some(stripped.to_string());
                    item.exclude = Some(true);
                } else {
                    item.domain = Some(domain.clone());
                }
            }
            result.initiator_domains.push(item);
        }

        result.url_pattern_type = Some(self.url_pattern_type);
        result.anchor_left = Some(self.anchor_left);
        result.anchor_right = Some(self.anchor_right);
        if self.match_case {
            result.match_case = Some(true);
        }
        if !self.url_pattern.is_empty() {
            result.url_pattern = Some(self.url_pattern.clone());
        }

        result
    }

    /// `UrlRule::Canonicalize`: sets `url_pattern_type` from the pattern and the
    /// anchors, canonicalizes the pattern, and orders the domains.
    pub fn canonicalize(&mut self) {
        self.url_pattern_type = get_url_pattern_type(self);
        self.canonicalize_url_pattern();
        canonicalize_domain_list(&mut self.domains);
    }

    /// `UrlRule::CanonicalizeUrlPattern`.
    pub fn canonicalize_url_pattern(&mut self) {
        if self.url_pattern_type == UrlPatternType::URL_PATTERN_TYPE_REGEXP {
            return;
        }
        // Squeezing runs of '*' down to one '*' is not done, as in the C++.
        if self.anchor_left != AnchorType::ANCHOR_TYPE_SUBDOMAIN
            && self.url_pattern.starts_with('*')
        {
            self.url_pattern.remove(0);
            self.anchor_left = AnchorType::ANCHOR_TYPE_NONE;
        }
        if self.url_pattern.ends_with('*') {
            self.url_pattern.pop();
            self.anchor_right = AnchorType::ANCHOR_TYPE_NONE;
        }
    }
}

/// `StyleRule`: a single CSS element hiding rule as parsed from EasyList.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StyleRule {
    /// This is an allowlist rule (aka rule-level exception).
    pub is_allowlist: bool,
    /// The list of domains, as in [`UrlRule::domains`].
    pub domains: Vec<String>,
    /// A CSS selector as specified in http://www.w3.org/TR/css3-selectors.
    pub selector: String,
}

impl StyleRule {
    /// `StyleRule::ToProtobuf`: the protobuf representation of the rule.
    pub fn to_protobuf(&self) -> proto::StyleRule {
        let mut result = proto::StyleRule {
            semantics: Some(if self.is_allowlist {
                proto::RuleSemantics::RULE_SEMANTICS_ALLOWLIST
            } else {
                proto::RuleSemantics::RULE_SEMANTICS_BLOCKLIST
            }),
            ..proto::StyleRule::default()
        };

        for domain in &self.domains {
            let mut item = proto::DomainListItem::default();
            if !domain.is_empty() {
                if let Some(stripped) = domain.strip_prefix('~') {
                    item.domain = Some(stripped.to_string());
                    item.exclude = Some(true);
                } else {
                    item.domain = Some(domain.clone());
                }
            }
            result.domains.push(item);
        }

        if !self.selector.is_empty() {
            result.selector = Some(self.selector.clone());
        }

        result
    }

    /// `StyleRule::Canonicalize`: orders the domains.
    pub fn canonicalize(&mut self) {
        canonicalize_domain_list(&mut self.domains);
    }
}

/// `GetUrlPatternType`: the simplest matching strategy that can be used for
/// `rule`.
fn get_url_pattern_type(rule: &UrlRule) -> UrlPatternType {
    let url_pattern = rule.url_pattern.as_bytes();
    let size = url_pattern.len();
    if size >= 2 && url_pattern.first() == Some(&b'/') && url_pattern.last() == Some(&b'/') {
        return UrlPatternType::URL_PATTERN_TYPE_REGEXP;
    }
    if rule.url_pattern.contains('^')
        || rule.anchor_right != AnchorType::ANCHOR_TYPE_NONE
        || rule.anchor_left != AnchorType::ANCHOR_TYPE_NONE
    {
        return UrlPatternType::URL_PATTERN_TYPE_WILDCARDED;
    }
    // The C++ `size() - 1` wraps around for an empty pattern, where it is
    // never compared with a found position, so `wrapping_sub` gives the same
    // results.
    let last = size.wrapping_sub(1);
    let Some(wildcard_pos) = position_of_star(url_pattern, 0) else {
        return UrlPatternType::URL_PATTERN_TYPE_SUBSTRING;
    };
    if wildcard_pos == last {
        return UrlPatternType::URL_PATTERN_TYPE_SUBSTRING;
    }

    if wildcard_pos == 0 {
        match position_of_star(url_pattern, 1) {
            None => return UrlPatternType::URL_PATTERN_TYPE_SUBSTRING,
            Some(next_wildcard) if next_wildcard == last => {
                return UrlPatternType::URL_PATTERN_TYPE_SUBSTRING;
            }
            Some(_) => {}
        }
    }
    UrlPatternType::URL_PATTERN_TYPE_WILDCARDED
}

/// `std::string::find('*', from)`.
fn position_of_star(bytes: &[u8], from: usize) -> Option<usize> {
    bytes
        .get(from..)?
        .iter()
        .position(|&b| b == b'*')
        .map(|pos| pos + from)
}

/// `DomainListJoin`: joins the items with `separator`, with '~' in front of
/// the excluded ones.
fn domain_list_join(domain_list: &[proto::DomainListItem], separator: char, output: &mut String) {
    for item in domain_list {
        if item.exclude() {
            output.push('~');
        }
        output.push_str(item.domain());
        output.push(separator);
    }
    // Remove the last separator. The list is never empty where this is called.
    output.pop();
}

/// `CanonicalizeDomainList`: sorts domain patterns in decreasing order of
/// length, and alphabetically within the groups of the same length.
pub fn canonicalize_domain_list(domains: &mut [String]) {
    domains.sort_by(|lhs, rhs| rhs.len().cmp(&lhs.len()).then_with(|| lhs.cmp(rhs)));
}

/// `ToString(const proto::UrlRule&)`: converts `rule` into its canonical
/// EasyList string.
///
/// # Panics
///
/// Panics where the C++ `LOG(FATAL)` is reached: for a semantics, anchor or
/// source type that the rule syntax does not have.
pub fn url_rule_to_string(rule: &proto::UrlRule) -> String {
    let mut result = String::new();

    match rule.semantics() {
        proto::RuleSemantics::RULE_SEMANTICS_BLOCKLIST => {}
        proto::RuleSemantics::RULE_SEMANTICS_ALLOWLIST => result.push_str("@@"),
        _ => panic!("unknown rule semantics"),
    }

    match rule.anchor_left() {
        proto::AnchorType::ANCHOR_TYPE_NONE => {}
        proto::AnchorType::ANCHOR_TYPE_BOUNDARY => result.push('|'),
        proto::AnchorType::ANCHOR_TYPE_SUBDOMAIN => result.push_str("||"),
        _ => panic!("unknown left anchor"),
    }
    result.push_str(rule.url_pattern());
    match rule.anchor_right() {
        proto::AnchorType::ANCHOR_TYPE_NONE => {}
        proto::AnchorType::ANCHOR_TYPE_BOUNDARY => result.push('|'),
        _ => panic!("unknown right anchor"),
    }

    let mut options: Vec<String> = Vec::new();
    let element_types = rule.element_types() as u32;

    if element_types != DEFAULT_ELEMENT_TYPES {
        // Try to print as few element types as possible.
        let mut balance: i32 = 0;
        for (element_type, _) in ELEMENT_TYPES.iter() {
            if element_types & type_mask_for_element(*element_type) != 0 {
                balance += 1;
            } else {
                balance -= 1;
            }
        }
        let print_positives = balance <= 0;

        for (element_type, name) in ELEMENT_TYPES.iter() {
            if *element_type == proto::ElementType::ELEMENT_TYPE_POPUP {
                continue;
            }
            let is_positive = element_types & type_mask_for_element(*element_type) != 0;
            if is_positive == print_positives {
                if is_positive {
                    options.push(name.to_string());
                } else {
                    options.push(format!("~{name}"));
                }
            }
        }

        // The POPUP type is excluded by default, therefore should be printed
        // last.
        if element_types & type_mask_for_element(proto::ElementType::ELEMENT_TYPE_POPUP) != 0 {
            let (popup_type, popup_name) = ELEMENT_TYPES[11];
            assert_eq!(popup_type, proto::ElementType::ELEMENT_TYPE_POPUP);
            options.push(popup_name.to_string());
        }
    }

    let activation_types = rule.activation_types() as u32;
    for (activation_type, name) in ACTIVATION_TYPES.iter() {
        if activation_types & activation_type.0 as u32 != 0 {
            options.push(name.to_string());
        }
    }

    // This workaround produces a text rule which, when parsed back from text,
    // results in the same URL rule. Otherwise the parsed rule would have
    // element_types == kDefaultElementTypes instead of 0.
    if element_types == 0 && activation_types == 0 {
        let (image_type, image_name) = ELEMENT_TYPES[2];
        assert_eq!(image_type, proto::ElementType::ELEMENT_TYPE_IMAGE);
        options.push(image_name.to_string());
        options.push(format!("~{image_name}"));
    }

    match rule.source_type() {
        proto::SourceType::SOURCE_TYPE_ANY => {}
        proto::SourceType::SOURCE_TYPE_FIRST_PARTY => options.push("~third-party".to_string()),
        proto::SourceType::SOURCE_TYPE_THIRD_PARTY => options.push("third-party".to_string()),
        _ => panic!("unknown source type"),
    }

    if rule.match_case() {
        options.push("match-case".to_string());
    }

    if !rule.initiator_domains.is_empty() {
        let mut domains = String::from("domain=");
        domain_list_join(&rule.initiator_domains, '|', &mut domains);
        options.push(domains);
    }

    if !options.is_empty() {
        result.push('$');
        result.push_str(&options.join(","));
    }

    result
}

/// `ToString(const proto::StyleRule&)`: the canonical string of a style rule.
///
/// # Panics
///
/// Panics where the C++ `LOG(FATAL)` is reached: for a semantics that the
/// style rule syntax does not have.
pub fn style_rule_to_string(rule: &proto::StyleRule) -> String {
    let mut result = String::new();
    if !rule.domains.is_empty() {
        domain_list_join(&rule.domains, ',', &mut result);
    }

    match rule.semantics() {
        proto::RuleSemantics::RULE_SEMANTICS_BLOCKLIST => result.push_str("##"),
        proto::RuleSemantics::RULE_SEMANTICS_ALLOWLIST => result.push_str("#@#"),
        _ => panic!("unknown rule semantics"),
    }

    result.push_str(rule.selector());
    result
}

impl fmt::Display for UrlRule {
    /// The C++ `operator<<` for `UrlRule`, for testing.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "UrlRule({})", url_rule_to_string(&self.to_protobuf()))
    }
}

impl fmt::Display for StyleRule {
    /// The C++ `operator<<` for `StyleRule`, for testing.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "StyleRule({})",
            style_rule_to_string(&self.to_protobuf())
        )
    }
}

/// `GetAnchorsIfSupported`: analyzes `selector` and extracts its anchors (the
/// classes and ids) if it is performant enough for the subresource filter.
/// Returns true if the selector is supported. The found classes and ids are
/// appended to `classes` and `ids`.
///
/// A selector is not performant if it has no anchor and is either a global
/// rule or a pseudo-class selector. Since this is not a perfect parser, the
/// output must not be used directly for matching; see the C++ header.
pub fn get_anchors_if_supported(
    selector: &str,
    is_site_specific: bool,
    classes: &mut Vec<String>,
    ids: &mut Vec<String>,
) -> bool {
    // Skip empty selectors and at-rules (e.g., @media).
    if selector.is_empty() || selector.starts_with('@') {
        return false;
    }

    // State variables for the parser.
    let mut has_pseudo = false;
    let mut in_attribute = false;
    let mut in_quotes = false;
    let mut quote_char = 0u8;

    let mut current_name: Vec<u8> = Vec::new();
    // '.' for class, '#' for ID, 0 for none.
    let mut identifier_type = 0u8;

    let mut in_escape = false;

    for c in selector.bytes() {
        // CSS identifiers allow a broad range of characters, especially if
        // escaped. Anything non-ASCII, alphanumeric, '-', '_', or escaped is
        // an identifier character.
        let is_id_char =
            (c & 0x80) != 0 || c.is_ascii_alphanumeric() || c == b'-' || c == b'_' || in_escape;

        // A delimiter that is not part of an escape sequence ends the
        // identifier being parsed.
        if identifier_type != 0 && !is_id_char && c != b'\\' {
            if !current_name.is_empty() {
                let name = take_name(&mut current_name);
                if identifier_type == b'.' {
                    classes.push(name);
                } else {
                    ids.push(name);
                }
            }
            identifier_type = 0;
        }

        // A backslash escapes the next character, which is part of the
        // identifier. The backslash itself is skipped.
        if c == b'\\' && !in_escape {
            in_escape = true;
            continue;
        }

        // Characters inside quotes are ignored for anchor extraction.
        if (c == b'"' || c == b'\'') && !in_escape {
            if !in_quotes {
                in_quotes = true;
                quote_char = c;
            } else if c == quote_char {
                in_quotes = false;
            }
        }
        // Characters inside [...] are ignored.
        else if !in_quotes && c == b'[' && !in_escape {
            in_attribute = true;
        } else if !in_quotes && c == b']' && !in_escape {
            in_attribute = false;
        }
        // Outside of quotes and attributes, look for anchors and
        // pseudo-classes.
        else if !in_attribute && !in_escape {
            if c == b'.' || c == b'#' {
                identifier_type = c;
            } else if c == b':' {
                has_pseudo = true;
            }
        }

        // Append the character to the current identifier, if inside one.
        if identifier_type != 0 && (is_id_char || in_escape) {
            current_name.push(c);
        }

        in_escape = false;
    }

    // The last identifier, if the selector ends with one.
    if identifier_type != 0 && !current_name.is_empty() {
        let name = take_name(&mut current_name);
        if identifier_type == b'.' {
            classes.push(name);
        } else {
            ids.push(name);
        }
    }

    if has_pseudo || !is_site_specific {
        return !classes.is_empty() || !ids.is_empty();
    }

    // Site-specific rules without pseudo-classes are allowed even without
    // anchors, e.g. tag selectors or attribute selectors of a site.
    true
}

/// Turns the bytes of an identifier into a string. An identifier starts after
/// an ASCII '.' or '#', and it takes whole characters: every byte of a
/// multi-byte character is an identifier byte, so the bytes are valid UTF-8.
fn take_name(name: &mut Vec<u8>) -> String {
    let bytes = std::mem::take(name);
    match String::from_utf8(bytes) {
        Ok(text) => text,
        Err(error) => String::from_utf8_lossy(error.as_bytes()).into_owned(),
    }
}

#[cfg(test)]
mod tests;
