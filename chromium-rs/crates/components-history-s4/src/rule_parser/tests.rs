// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of the TESTs of `rule_parser_unittest.cc`.

use chromium_proto::components::url_pattern_index::proto::rules::{
    ActivationType, AnchorType, ElementType, UrlPatternType,
};
use components_autofill_s10::rule_options::{
    type_mask_for_activation, type_mask_for_element, TypeMask, DEFAULT_ELEMENT_TYPES, ELEMENT_TYPES,
};
use components_leveldb_proto_s3::rule::{RuleType, StyleRule, TriState, UrlRule};

use super::{ErrorCode, RuleParser};

fn assert_url_rule_eq(actual: &UrlRule, expected: &UrlRule) {
    assert_eq!(actual.is_allowlist, expected.is_allowlist);
    assert_eq!(actual.anchor_left, expected.anchor_left);
    assert_eq!(actual.anchor_right, expected.anchor_right);
    assert_eq!(actual.is_third_party, expected.is_third_party);
    assert_eq!(actual.match_case, expected.match_case);
    assert_eq!(actual.type_mask, expected.type_mask);
    assert_eq!(actual.domains, expected.domains);
    assert_eq!(actual.url_pattern_type, expected.url_pattern_type);
    assert_eq!(actual.url_pattern, expected.url_pattern);
}

fn assert_style_rule_eq(actual: &StyleRule, expected: &StyleRule) {
    assert_eq!(actual.is_allowlist, expected.is_allowlist);
    assert_eq!(actual.domains, expected.domains);
    assert_eq!(actual.selector, expected.selector);
}

fn parse_and_expect_url_rule(line: &str, expected_rule: &UrlRule) {
    let mut canonicalized_rule = expected_rule.clone();
    canonicalized_rule.canonicalize();

    let mut parser = RuleParser::new();
    assert_ne!(RuleType::RULE_TYPE_UNSPECIFIED, parser.parse(line));
    assert_eq!(ErrorCode::None, parser.parse_error().error_code);
    assert!(parser.parse_error().line.is_empty());
    assert_eq!(None, parser.parse_error().error_index);

    assert_eq!(RuleType::RULE_TYPE_URL, parser.rule_type());
    assert_url_rule_eq(parser.url_rule(), &canonicalized_rule);
}

fn parse_and_expect_style_rule(line: &str, expected_rule: &StyleRule) {
    let mut canonicalized_rule = expected_rule.clone();
    canonicalized_rule.canonicalize();

    let mut parser = RuleParser::new();
    assert_ne!(RuleType::RULE_TYPE_UNSPECIFIED, parser.parse(line));
    assert_eq!(ErrorCode::None, parser.parse_error().error_code);
    assert!(parser.parse_error().line.is_empty());
    assert_eq!(None, parser.parse_error().error_index);

    assert_eq!(RuleType::RULE_TYPE_STYLE, parser.rule_type());
    assert_style_rule_eq(parser.style_rule(), &canonicalized_rule);
}

fn type_mask_for_element_type(element_type: ElementType) -> TypeMask {
    type_mask_for_element(element_type)
}

#[test]
fn parse_comment() {
    let mut parser = RuleParser::new();
    let lines = [
        "! this is a comment",
        "   ! this is a comment too",
        "[ and this",
        "    [ as well as this",
    ];
    for line in lines {
        assert_eq!(RuleType::RULE_TYPE_COMMENT, parser.parse(line));
        assert_eq!(RuleType::RULE_TYPE_COMMENT, parser.rule_type());
    }
}

#[test]
fn parse_url_rule() {
    let line = "?param=";
    let expected_rule = UrlRule {
        url_pattern: line.to_string(),
        url_pattern_type: UrlPatternType::URL_PATTERN_TYPE_SUBSTRING,
        ..UrlRule::default()
    };
    parse_and_expect_url_rule(line, &expected_rule);
}

#[test]
fn url_rule_match_case() {
    let test_cases = [
        ("example.com$image", false),
        ("example.com$image,match-case", true),
    ];
    let mut parser = RuleParser::new();
    for (line, expected_match_case) in test_cases {
        assert_eq!(RuleType::RULE_TYPE_URL, parser.parse(line), "Rule: {line}");
        assert_eq!(
            expected_match_case,
            parser.url_rule().match_case,
            "Rule: {line}"
        );
    }
}

#[test]
fn parse_allowlist_url_rule() {
    let line = "@@?param=";
    let expected_rule = UrlRule {
        is_allowlist: true,
        url_pattern: line[2..].to_string(),
        url_pattern_type: UrlPatternType::URL_PATTERN_TYPE_SUBSTRING,
        ..UrlRule::default()
    };
    parse_and_expect_url_rule(line, &expected_rule);
}

#[test]
fn parse_empty_options() {
    let line = "&param=value$";
    let expected_rule = UrlRule {
        url_pattern: line[..line.len() - 1].to_string(),
        url_pattern_type: UrlPatternType::URL_PATTERN_TYPE_SUBSTRING,
        ..UrlRule::default()
    };
    parse_and_expect_url_rule(line, &expected_rule);
}

#[test]
fn parse_single_type_options() {
    let rule_prefix = "?param=$";
    for (element_type, name) in ELEMENT_TYPES {
        let expected_rule = UrlRule {
            url_pattern: "?param=".to_string(),
            url_pattern_type: UrlPatternType::URL_PATTERN_TYPE_SUBSTRING,
            type_mask: type_mask_for_element_type(element_type),
            ..UrlRule::default()
        };
        parse_and_expect_url_rule(&format!("{rule_prefix}{name}"), &expected_rule);
    }
}

// Port of the C++ test ParseSingleInverseTypeOptions. The C++ test has the same
// body as ParseSingleTypeOptions, so this port has that body too: it checks
// the plain type options, not the inverse ones. The inverse options (`$~type`)
// are checked by parse_single_inverse_type_options_removes_only_that_type.
#[test]
fn cpp_parse_single_inverse_type_options() {
    let rule_prefix = "?param=$";
    for (element_type, name) in ELEMENT_TYPES {
        let expected_rule = UrlRule {
            url_pattern: "?param=".to_string(),
            url_pattern_type: UrlPatternType::URL_PATTERN_TYPE_SUBSTRING,
            type_mask: type_mask_for_element_type(element_type),
            ..UrlRule::default()
        };
        parse_and_expect_url_rule(&format!("{rule_prefix}{name}"), &expected_rule);
    }
}

#[test]
fn parse_single_inverse_type_options_removes_only_that_type() {
    let rule_prefix = "?param=$~";
    for (element_type, name) in ELEMENT_TYPES {
        let expected_rule = UrlRule {
            url_pattern: "?param=".to_string(),
            url_pattern_type: UrlPatternType::URL_PATTERN_TYPE_SUBSTRING,
            type_mask: DEFAULT_ELEMENT_TYPES & !type_mask_for_element_type(element_type),
            ..UrlRule::default()
        };
        parse_and_expect_url_rule(&format!("{rule_prefix}{name}"), &expected_rule);
    }
}

#[test]
fn parse_multiple_type_options() {
    let line = "?param=$script,image,~stylesheet";
    let expected_rule = UrlRule {
        url_pattern: "?param=".to_string(),
        url_pattern_type: UrlPatternType::URL_PATTERN_TYPE_SUBSTRING,
        type_mask: type_mask_for_element(ElementType::ELEMENT_TYPE_SCRIPT)
            | type_mask_for_element(ElementType::ELEMENT_TYPE_IMAGE),
        ..UrlRule::default()
    };
    parse_and_expect_url_rule(line, &expected_rule);
}

#[test]
fn parse_contradicting_type_options() {
    let lines = ["?param=$image,~image", "?param=$popup,image,~image"];
    for (i, line) in lines.iter().enumerate() {
        let mut type_mask: TypeMask = 0;
        if i == 1 {
            type_mask |= type_mask_for_element(ElementType::ELEMENT_TYPE_POPUP);
        }
        let expected_rule = UrlRule {
            url_pattern: "?param=".to_string(),
            url_pattern_type: UrlPatternType::URL_PATTERN_TYPE_SUBSTRING,
            type_mask,
            ..UrlRule::default()
        };
        parse_and_expect_url_rule(line, &expected_rule);
    }
}

#[test]
fn parse_url_rule_options() {
    let line = "?param=$popup,match-case,domain=example1.com|example2.org,~third-party";
    let expected_rule = UrlRule {
        url_pattern: "?param=".to_string(),
        url_pattern_type: UrlPatternType::URL_PATTERN_TYPE_SUBSTRING,
        match_case: true,
        type_mask: type_mask_for_element(ElementType::ELEMENT_TYPE_POPUP),
        is_third_party: TriState::No,
        domains: vec!["example1.com".to_string(), "example2.org".to_string()],
        ..UrlRule::default()
    };
    parse_and_expect_url_rule(line, &expected_rule);
}

#[test]
fn parse_url_rule_anchors() {
    let line = "example.com";
    let anchors = [
        (AnchorType::ANCHOR_TYPE_NONE, ""),
        (AnchorType::ANCHOR_TYPE_BOUNDARY, "|"),
        (AnchorType::ANCHOR_TYPE_SUBDOMAIN, "||"),
    ];
    for (left_type, left_literal) in anchors {
        for (right_type, right_literal) in anchors {
            if right_type == AnchorType::ANCHOR_TYPE_SUBDOMAIN {
                continue;
            }
            let rule_line = format!("{left_literal}{line}{right_literal}");
            let url_pattern_type = if left_type != AnchorType::ANCHOR_TYPE_NONE
                || right_type != AnchorType::ANCHOR_TYPE_NONE
            {
                UrlPatternType::URL_PATTERN_TYPE_WILDCARDED
            } else {
                UrlPatternType::URL_PATTERN_TYPE_SUBSTRING
            };
            let expected_rule = UrlRule {
                url_pattern: line.to_string(),
                anchor_left: left_type,
                anchor_right: right_type,
                url_pattern_type,
                ..UrlRule::default()
            };
            parse_and_expect_url_rule(&rule_line, &expected_rule);
        }
    }
}

#[test]
fn parse_url_rule_with_bookmark() {
    let line = "@@example.com^*#-$image";
    let expected_rule = UrlRule {
        is_allowlist: true,
        type_mask: type_mask_for_element(ElementType::ELEMENT_TYPE_IMAGE),
        url_pattern: "example.com^*#-".to_string(),
        url_pattern_type: UrlPatternType::URL_PATTERN_TYPE_WILDCARDED,
        ..UrlRule::default()
    };
    parse_and_expect_url_rule(line, &expected_rule);
}

#[test]
fn parse_url_rule_with_element_and_activation_types() {
    let image = type_mask_for_element(ElementType::ELEMENT_TYPE_IMAGE);
    let font = type_mask_for_element(ElementType::ELEMENT_TYPE_FONT);
    let script = type_mask_for_element(ElementType::ELEMENT_TYPE_SCRIPT);
    let popup = type_mask_for_element(ElementType::ELEMENT_TYPE_POPUP);
    let document = type_mask_for_activation(ActivationType::ACTIVATION_TYPE_DOCUMENT);
    let generic_block = type_mask_for_activation(ActivationType::ACTIVATION_TYPE_GENERICBLOCK);

    let test_cases: [(&str, TypeMask); 16] = [
        ("ex.com", DEFAULT_ELEMENT_TYPES),
        ("ex.com$", DEFAULT_ELEMENT_TYPES),
        ("ex.com$popup", popup),
        ("ex.com$~popup", DEFAULT_ELEMENT_TYPES),
        ("ex.com$image", image),
        ("ex.com$~image", DEFAULT_ELEMENT_TYPES & !image),
        ("ex.com$image,font", image | font),
        ("ex.com$image,popup", image | popup),
        (
            "ex.com$~font,~script",
            DEFAULT_ELEMENT_TYPES & !font & !script,
        ),
        ("ex.com$subdocument,~subdocument", 0),
        ("@@ex.com$document", document),
        ("@@ex.com$document,genericblock", document | generic_block),
        ("@@ex.com$document,image", document | image),
        ("@@ex.com$document,image,popup", document | image | popup),
        ("@@ex.com$document,~image", document),
        (
            "@@ex.com$~image,document",
            (DEFAULT_ELEMENT_TYPES & !image) | document,
        ),
    ];

    let mut parser = RuleParser::new();
    for (rule, expected_type_mask) in test_cases {
        assert_eq!(RuleType::RULE_TYPE_URL, parser.parse(rule), "Rule: {rule}");
        assert_eq!(
            expected_type_mask,
            parser.url_rule().type_mask,
            "Rule: {rule}"
        );
    }
}

#[test]
fn parse_url_rule_with_regexp() {
    let test_cases = [
        ("/.*substring.*/", "/.*substring.*/"),
        ("/.*substring$/", "/.*substring$/"),
        ("/.*substring.*/$image", "/.*substring.*/"),
        ("/.*[$#].*/$image", "/.*[$#].*/"),
        ("/.*$script/$image", "/.*$script/"),
        ("@@/^.*$/$script,domain=example.com", "/^.*$/"),
    ];
    for (line, expected_url_pattern) in test_cases {
        let mut parser = RuleParser::new();
        assert_eq!(RuleType::RULE_TYPE_URL, parser.parse(line), "Rule: {line}");
        assert_eq!(
            UrlPatternType::URL_PATTERN_TYPE_REGEXP,
            parser.url_rule().url_pattern_type,
            "Rule: {line}"
        );
        assert_eq!(
            expected_url_pattern,
            parser.url_rule().url_pattern,
            "Rule: {line}"
        );
    }
}

#[test]
fn parse_style_rules() {
    let css_selector = "div.blocked_class";
    let test_domain = "example.com";

    let mut expected_rule = StyleRule {
        is_allowlist: false,
        domains: Vec::new(),
        selector: css_selector.to_string(),
    };

    parse_and_expect_style_rule(&format!("##{css_selector}"), &expected_rule);
    parse_and_expect_style_rule(&format!(" ##{css_selector}"), &expected_rule);
    parse_and_expect_style_rule(&format!(" \t\t##{css_selector}"), &expected_rule);

    expected_rule.domains.push(test_domain.to_string());
    parse_and_expect_style_rule(&format!("{test_domain}##{css_selector}"), &expected_rule);

    expected_rule.is_allowlist = true;
    parse_and_expect_style_rule(&format!("{test_domain}#@#{css_selector}"), &expected_rule);
}

#[test]
fn parse_errors() {
    // The C++ test checks the position and that an error occurred, but not
    // the error code. The codes are checked in `parse_error_codes`.
    let mut parser = RuleParser::new();
    let rules_and_expectations: [(&str, usize); 19] = [
        ("", 0),
        ("    ", 0),
        ("   \t ", 0),
        ("@", 1),
        ("@http://example.com", 1),
        ("?opt=$unknown_option", 6),
        ("example.com$image,dtd", 18),
        ("?opt=$elemhide", 6),
        ("?opt=$generichide", 6),
        ("?opt=$generblock", 6),
        ("?opt=$~document", 7),
        ("~host$sitekey=1", 6),
        ("?param=$~match-case", 9),
        ("?param=$domain", 8),
        ("#@!", 2),
        ("#@#", 3),
        ("example.com##", 13),
        ("example.com,~however.example.com##div.blocked_class", 12),
        ("example.com,~however.example.com#@#div.blocked_class", 12),
    ];

    for (rule, expected_index) in rules_and_expectations {
        assert_eq!(
            RuleType::RULE_TYPE_UNSPECIFIED,
            parser.parse(rule),
            "Rule: {rule}"
        );
        assert_ne!(
            ErrorCode::None,
            parser.parse_error().error_code,
            "Rule: {rule}"
        );
        assert_eq!(rule, parser.parse_error().line, "Rule: {rule}");
        assert_eq!(
            Some(expected_index),
            parser.parse_error().error_index,
            "Rule: {rule}"
        );
    }
}

// The error codes that the parser gives for the rules of `parse_errors`.
// The C++ test lists ALLOWLIST_ONLY_OPTION for "?opt=$generblock" and for
// "?opt=$~document", but the parser gives UNKNOWN_OPTION for the first (there
// is no option named "generblock") and NOT_A_TRISTATE_OPTION for the second
// (activation type options are not tristate), at the same positions.
#[test]
fn parse_error_codes() {
    let rules_and_codes = [
        ("", ErrorCode::EmptyRule),
        ("    ", ErrorCode::EmptyRule),
        ("   \t ", ErrorCode::EmptyRule),
        ("@", ErrorCode::BadAllowlistSyntax),
        ("@http://example.com", ErrorCode::BadAllowlistSyntax),
        ("?opt=$unknown_option", ErrorCode::UnknownOption),
        ("example.com$image,dtd", ErrorCode::DeprecatedOption),
        ("?opt=$elemhide", ErrorCode::AllowlistOnlyOption),
        ("?opt=$generichide", ErrorCode::AllowlistOnlyOption),
        ("?opt=$generblock", ErrorCode::UnknownOption),
        ("?opt=$~document", ErrorCode::NotATristateOption),
        ("~host$sitekey=1", ErrorCode::UnsupportedFeature),
        ("?param=$~match-case", ErrorCode::NotATristateOption),
        ("?param=$domain", ErrorCode::NoValueProvided),
        ("#@!", ErrorCode::WrongCssRuleDelim),
        ("#@#", ErrorCode::EmptyCssSelector),
        ("example.com##", ErrorCode::EmptyCssSelector),
        (
            "example.com,~however.example.com##div.blocked_class",
            ErrorCode::UnsupportedFeature,
        ),
        (
            "example.com,~however.example.com#@#div.blocked_class",
            ErrorCode::UnsupportedFeature,
        ),
    ];
    let mut parser = RuleParser::new();
    for (rule, expected_code) in rules_and_codes {
        assert_eq!(
            RuleType::RULE_TYPE_UNSPECIFIED,
            parser.parse(rule),
            "Rule: {rule}"
        );
        assert_eq!(
            expected_code,
            parser.parse_error().error_code,
            "Rule: {rule}"
        );
    }
}

#[test]
fn parse_non_empty_url_rule_with_empty_url_pattern() {
    let rules = [
        "|",
        "||",
        "|||",
        "@@",
        "@@|",
        "@@||",
        "@@|||",
        "$image",
        "@@|$image",
    ];
    let mut parser = RuleParser::new();
    for rule in rules {
        assert_eq!(RuleType::RULE_TYPE_URL, parser.parse(rule), "Rule: {rule}");
        assert!(parser.url_rule().url_pattern.is_empty(), "Rule: {rule}");
    }
}

#[test]
fn parse_error_display_points_at_the_error() {
    let mut parser = RuleParser::new();
    assert_eq!(RuleType::RULE_TYPE_URL, parser.parse("?param=$image"));
    assert_eq!("", parser.parse_error().to_string());

    assert_eq!(
        RuleType::RULE_TYPE_UNSPECIFIED,
        parser.parse("?opt=$unknown_option")
    );
    assert_eq!(
        "(error:7) Unknown URL rule option:\n?opt=$unknown_option\n      ^\n",
        parser.parse_error().to_string()
    );
}

#[test]
fn rule_type_is_unspecified_before_parse() {
    let parser = RuleParser::new();
    assert_eq!(RuleType::RULE_TYPE_UNSPECIFIED, parser.rule_type());
}
