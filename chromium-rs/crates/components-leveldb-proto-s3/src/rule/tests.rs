// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `rule.rs`, from `rule_unittest.cc`.

use chromium_proto::components::url_pattern_index::proto::rules as proto;
use components_autofill_s10::rule_options::{type_mask_for_activation, type_mask_for_element};

use super::*;

/// The raw bit of an element type, as the C++ tests use it.
fn bit(element_type: proto::ElementType) -> TypeMask {
    element_type.0 as TypeMask
}

const SCRIPT: proto::ElementType = proto::ElementType::ELEMENT_TYPE_SCRIPT;
const IMAGE: proto::ElementType = proto::ElementType::ELEMENT_TYPE_IMAGE;
const POPUP: proto::ElementType = proto::ElementType::ELEMENT_TYPE_POPUP;
const WEBSOCKET: proto::ElementType = proto::ElementType::ELEMENT_TYPE_WEBSOCKET;
const ANCHOR_NONE: AnchorType = AnchorType::ANCHOR_TYPE_NONE;

#[test]
fn default_url_rule() {
    let rule = UrlRule::default();
    assert!(rule.url_pattern.is_empty());
    assert_eq!(
        UrlPatternType::URL_PATTERN_TYPE_SUBSTRING,
        rule.url_pattern_type
    );
    assert!(!rule.match_case);
    assert_eq!(ANCHOR_NONE, rule.anchor_left);
    assert_eq!(ANCHOR_NONE, rule.anchor_right);
    assert!(rule.domains.is_empty());
    assert_ne!(
        rule.type_mask & type_mask_for_element(proto::ElementType::ELEMENT_TYPE_OTHER),
        0
    );
    assert_ne!(rule.type_mask & type_mask_for_element(SCRIPT), 0);
    assert_ne!(rule.type_mask & type_mask_for_element(IMAGE), 0);
    assert_eq!(rule.type_mask & type_mask_for_element(POPUP), 0);
    assert_ne!(rule.type_mask & type_mask_for_element(WEBSOCKET), 0);
    assert_eq!(
        rule.type_mask & type_mask_for_activation(proto::ActivationType::ACTIVATION_TYPE_DOCUMENT),
        0
    );
    assert_eq!(
        rule.type_mask & type_mask_for_activation(proto::ActivationType::ACTIVATION_TYPE_ELEMHIDE),
        0
    );
    assert_eq!(
        rule.type_mask
            & type_mask_for_activation(proto::ActivationType::ACTIVATION_TYPE_GENERICBLOCK),
        0
    );
    assert_eq!(
        rule.type_mask
            & type_mask_for_activation(proto::ActivationType::ACTIVATION_TYPE_GENERICHIDE),
        0
    );
}

/// The C++ `CanonicalizeUrlPattern` test parses each rule text with
/// `RuleParser`, whose implementation is in no slice, so it is not ported. This
/// test gives the fields that the parser sets for the same rules and checks
/// the expected values of that test. The inputs are written by hand from the
/// rule syntax, not produced by a parser.
#[test]
fn canonicalize_url_pattern_expected_values() {
    let cases: [(&str, AnchorType, &str, AnchorType, AnchorType); 8] = [
        (
            "*/text/*",
            ANCHOR_NONE,
            "*/text/*",
            ANCHOR_NONE,
            ANCHOR_NONE,
        ),
        ("*/text", ANCHOR_NONE, "*/text", ANCHOR_NONE, ANCHOR_NONE),
        ("text/*", ANCHOR_NONE, "text/*", ANCHOR_NONE, ANCHOR_NONE),
        ("*te*xt*", ANCHOR_NONE, "*te*xt*", ANCHOR_NONE, ANCHOR_NONE),
        (
            "|*te*xt*",
            AnchorType::ANCHOR_TYPE_BOUNDARY,
            "*te*xt*",
            ANCHOR_NONE,
            ANCHOR_NONE,
        ),
        (
            "*te*xt*|",
            ANCHOR_NONE,
            "*te*xt*",
            AnchorType::ANCHOR_TYPE_BOUNDARY,
            ANCHOR_NONE,
        ),
        (
            "|*te*xt*|",
            AnchorType::ANCHOR_TYPE_BOUNDARY,
            "*te*xt*",
            AnchorType::ANCHOR_TYPE_BOUNDARY,
            ANCHOR_NONE,
        ),
        (
            "||*te*xt*",
            AnchorType::ANCHOR_TYPE_SUBDOMAIN,
            "*te*xt*",
            ANCHOR_NONE,
            AnchorType::ANCHOR_TYPE_SUBDOMAIN,
        ),
    ];
    // Each case: the rule text, the parsed left anchor, the parsed pattern, the
    // parsed right anchor, then the expected left and right anchors and pattern.
    let expected: [(&str, AnchorType, AnchorType); 8] = [
        ("/text/", ANCHOR_NONE, ANCHOR_NONE),
        ("/text", ANCHOR_NONE, ANCHOR_NONE),
        ("text/", ANCHOR_NONE, ANCHOR_NONE),
        ("te*xt", ANCHOR_NONE, ANCHOR_NONE),
        ("te*xt", ANCHOR_NONE, ANCHOR_NONE),
        ("te*xt", ANCHOR_NONE, ANCHOR_NONE),
        ("te*xt", ANCHOR_NONE, ANCHOR_NONE),
        ("*te*xt", AnchorType::ANCHOR_TYPE_SUBDOMAIN, ANCHOR_NONE),
    ];
    for ((rule_text, left, pattern, right, _), (want_pattern, want_left, want_right)) in
        cases.iter().zip(expected.iter())
    {
        let mut rule = UrlRule {
            anchor_left: *left,
            url_pattern: pattern.to_string(),
            anchor_right: *right,
            ..UrlRule::default()
        };
        rule.canonicalize_url_pattern();
        assert_eq!(*want_pattern, rule.url_pattern, "rule {rule_text}");
        assert_eq!(*want_left, rule.anchor_left, "rule {rule_text}");
        assert_eq!(*want_right, rule.anchor_right, "rule {rule_text}");
    }
}

#[test]
fn canonicalize_domain_list() {
    let test_cases: [[&str; 3]; 5] = [
        ["a.com", "c.com", "b.com"],
        ["a.com", "aa.aa.com", "long-example.com"],
        ["~sub.ex1.com", "ex2.com", "ex1.com"],
        ["example.com", "b.exmpl.com", "~a.b.example.com"],
        ["~example.com", "b.example.com", "~a.b.example.com"],
    ];
    for case in test_cases {
        let mut domains: Vec<String> = case.iter().map(|d| d.to_string()).collect();
        super::canonicalize_domain_list(&mut domains);
        for pair in domains.windows(2) {
            let (prev, curr) = (&pair[0], &pair[1]);
            assert!(prev.len() >= curr.len());
            if prev.len() == curr.len() {
                assert!(prev <= curr);
            }
        }
    }
}

#[test]
fn url_rule_to_string_cases() {
    let mut rule = UrlRule {
        url_pattern: "domain*.example.com^".to_string(),
        anchor_left: AnchorType::ANCHOR_TYPE_SUBDOMAIN,
        url_pattern_type: UrlPatternType::URL_PATTERN_TYPE_WILDCARDED,
        is_allowlist: true,
        is_third_party: TriState::No,
        type_mask: bit(SCRIPT) | bit(IMAGE),
        domains: vec![
            "example.com".to_string(),
            "~exception.example.com".to_string(),
        ],
        ..UrlRule::default()
    };
    assert_eq!(
        "@@||domain*.example.com^$script,image,~third-party,\
         domain=example.com|~exception.example.com",
        url_rule_to_string(&rule.to_protobuf())
    );

    rule = UrlRule {
        url_pattern: "example.com".to_string(),
        type_mask: bit(proto::ElementType::ELEMENT_TYPE_ALL) & !bit(IMAGE) & !bit(POPUP),
        ..UrlRule::default()
    };
    let check = |rule: &UrlRule, want: &str| {
        assert_eq!(want, url_rule_to_string(&rule.to_protobuf()));
    };
    check(&rule, "example.com$~image");
    rule.type_mask = bit(proto::ElementType::ELEMENT_TYPE_ALL) & !bit(POPUP);
    check(&rule, "example.com");
    rule.type_mask = bit(proto::ElementType::ELEMENT_TYPE_ALL) & !bit(IMAGE);
    check(&rule, "example.com$~image,popup");
    rule.type_mask = bit(proto::ElementType::ELEMENT_TYPE_ALL) & !bit(WEBSOCKET);
    check(&rule, "example.com$~websocket,popup");
    rule.type_mask = bit(POPUP);
    check(&rule, "example.com$popup");
    rule.type_mask = bit(POPUP) | bit(IMAGE);
    check(&rule, "example.com$image,popup");
    rule.type_mask = bit(POPUP) | bit(WEBSOCKET);
    check(&rule, "example.com$websocket,popup");
    rule.type_mask = bit(proto::ElementType::ELEMENT_TYPE_SUBDOCUMENT)
        | type_mask_for_activation(proto::ActivationType::ACTIVATION_TYPE_DOCUMENT);
    check(&rule, "example.com$subdocument,document");
    rule.type_mask = type_mask_for_activation(proto::ActivationType::ACTIVATION_TYPE_DOCUMENT);
    check(&rule, "example.com$document");
    rule.type_mask = (bit(proto::ElementType::ELEMENT_TYPE_ALL) & !bit(IMAGE) & !bit(POPUP))
        | type_mask_for_activation(proto::ActivationType::ACTIVATION_TYPE_DOCUMENT);
    check(&rule, "example.com$~image,document");
    // A workaround for when no type is specified. This avoids ambiguity with
    // the pure "example.com" rule, which targets a bunch of default element
    // types.
    rule.type_mask = 0;
    check(&rule, "example.com$image,~image");
}

#[test]
fn style_rule_to_string_cases() {
    let mut rule = StyleRule {
        is_allowlist: true,
        domains: vec![
            "example.com".to_string(),
            "~exception.example.com".to_string(),
        ],
        selector: "#example-id".to_string(),
    };
    assert_eq!(
        "example.com,~exception.example.com#@##example-id",
        style_rule_to_string(&rule.to_protobuf())
    );

    // Blocklist rule with domains.
    rule.is_allowlist = false;
    assert_eq!(
        "example.com,~exception.example.com###example-id",
        style_rule_to_string(&rule.to_protobuf())
    );

    // Global blocklist rule (no domains).
    rule = StyleRule {
        selector: ".ad".to_string(),
        ..StyleRule::default()
    };
    assert_eq!("##.ad", style_rule_to_string(&rule.to_protobuf()));

    // Global allowlist rule (no domains).
    rule.is_allowlist = true;
    assert_eq!("#@#.ad", style_rule_to_string(&rule.to_protobuf()));
}

#[test]
fn equality_ignores_anchors() {
    let a = UrlRule::default();
    let b = UrlRule {
        anchor_left: AnchorType::ANCHOR_TYPE_BOUNDARY,
        ..UrlRule::default()
    };
    assert!(a == b);
    let c = UrlRule {
        match_case: true,
        ..UrlRule::default()
    };
    assert!(a != c);
}

/// (selector, is_site_specific, supported, classes, ids)
type Case = (
    &'static str,
    bool,
    bool,
    Vec<&'static str>,
    Vec<&'static str>,
);

#[test]
fn get_anchors_if_supported_cases() {
    let cases: Vec<Case> = vec![
        // Global rules (no site-specific domains).
        ("#ad", false, true, vec![], vec!["ad"]),
        (".ad", false, true, vec!["ad"], vec![]),
        // Global tag selector is too slow.
        ("div", false, false, vec![], vec![]),
        ("", false, false, vec![], vec![]),
        ("@rule", false, false, vec![], vec![]),
        // Site-specific rules.
        ("#ad", true, true, vec![], vec!["ad"]),
        (".ad", true, true, vec!["ad"], vec![]),
        // Site-specific tag is fast enough.
        ("div", true, true, vec![], vec![]),
        // Combinators.
        ("div .ad", false, true, vec!["ad"], vec![]),
        ("div .ad", true, true, vec!["ad"], vec![]),
        // Attribute selectors.
        (".ad[title='ad']", false, true, vec!["ad"], vec![]),
        ("div[title='ad']", true, true, vec![], vec![]),
        ("div[title='ad']", false, false, vec![], vec![]),
        // Pseudo-classes (require an anchor even if site-specific).
        (".ad:hover", false, true, vec!["ad"], vec![]),
        (".ad:hover", true, true, vec!["ad"], vec![]),
        ("div:hover", false, false, vec![], vec![]),
        ("div:hover", true, false, vec![], vec![]),
        (":empty", false, false, vec![], vec![]),
        (".ad:not(body)", false, true, vec!["ad"], vec![]),
        // Wildcard selectors.
        ("*.ad", false, true, vec!["ad"], vec![]),
        ("*.ad", true, true, vec!["ad"], vec![]),
        ("*", false, false, vec![], vec![]),
        ("*", true, true, vec![], vec![]),
        // Extraction of multiple identifiers.
        (
            ".class1 #id1 .class2",
            true,
            true,
            vec!["class1", "class2"],
            vec!["id1"],
        ),
        (".🚀 #ad-🔥", true, true, vec!["🚀"], vec!["ad-🔥"]),
        // Handling of escaped characters in identifiers.
        (
            ".class\\.with\\.dots",
            true,
            true,
            vec!["class.with.dots"],
            vec![],
        ),
        (
            "#id\\#with\\#hashes",
            true,
            true,
            vec![],
            vec!["id#with#hashes"],
        ),
        (".class\\ name", true, true, vec!["class name"], vec![]),
        // Attribute noise is ignored by the anchor extractor.
        (
            "div[attr=\".not-a-class\"]#real-id",
            true,
            true,
            vec![],
            vec!["real-id"],
        ),
        (
            "[id=\"#not-an-id\"].real-class",
            true,
            true,
            vec!["real-class"],
            vec![],
        ),
        // Pseudo-elements and pseudo-classes extraction.
        (".class:hover", true, true, vec!["class"], vec![]),
        (".class::after", true, true, vec!["class"], vec![]),
        // Tricky characters inside attribute quotes.
        ("div[attr=\"]\"]#id", true, true, vec![], vec!["id"]),
        ("[attr=']']#id", true, true, vec![], vec!["id"]),
        (
            "[attr=\"#not-an-id\"]#real-id",
            true,
            true,
            vec![],
            vec!["real-id"],
        ),
        // Multiple identifiers without whitespace separation.
        (
            "#id.class1.class2",
            true,
            true,
            vec!["class1", "class2"],
            vec!["id"],
        ),
        // Selectors with only anchor characters but no identifiers.
        (".", false, false, vec![], vec![]),
        // Allowed if specific, but no anchor.
        ("#", true, true, vec![], vec![]),
        (". ", false, false, vec![], vec![]),
        // Pseudo-class requires an anchor.
        ("# :hover", true, false, vec![], vec![]),
        // Contains operator in attribute selectors.
        ("[class*=\"ad-\"]", false, false, vec![], vec![]),
        ("div[class*=\"ad-\"]", true, true, vec![], vec![]),
        (".ad[class*=\"ad-\"]", false, true, vec!["ad"], vec![]),
    ];
    for (selector, site_specific, supported, classes, ids) in cases {
        let mut got_classes = Vec::new();
        let mut got_ids = Vec::new();
        let is_fast =
            get_anchors_if_supported(selector, site_specific, &mut got_classes, &mut got_ids);
        assert_eq!(is_fast, supported, "selector {selector}");
        if is_fast {
            assert_eq!(got_classes, classes, "selector {selector}");
            assert_eq!(got_ids, ids, "selector {selector}");
        }
    }
}
