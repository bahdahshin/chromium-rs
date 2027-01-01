// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `merchant_page_classifier_unittest.cc`.
//!
//! RE2 is not in the tree, so the tests use a small backtracking matcher for
//! the subset of RE2 syntax that the patterns use: literals, `.`, classes,
//! `\b`, `^`, `$`, `\w`, `\d`, `\s`, groups `(?:...)` and `(?-i:...)`,
//! alternation, and the repetitions `*`, `+` and `?`. A pattern that RE2 would
//! reject (a repetition with nothing before it, an unclosed class or group)
//! is rejected here too.

use std::any::Any;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use components_payments_s1::features::CHECKOUT_TELEMETRY;
use url_parse_s1::gurl;

use super::{
    MerchantClassificationResult, MerchantNavigationInfo, MerchantPageClassifier,
    MerchantPageNavigationTracker, MerchantPageType, Regex, RegexCompiler, SupportsUserData,
    WebPaymentsClassifierResult,
};

use MerchantPageType::{CheckoutPage, None as NoPage, OrderConfirmationPage};
use WebPaymentsClassifierResult::{BothUrlAndTitle, NoMatch, TitleOnly, UrlOnly};

// ---------------------------------------------------------------------------
// A small regular expression matcher for the tests (not for production).

#[derive(Clone, Debug)]
enum Node {
    Char(char, bool),
    Any,
    Class(Vec<ClassItem>, bool, bool),
    StartText,
    EndText,
    WordBoundary,
    Alt(Vec<Vec<Node>>),
    Repeat(Box<Node>, usize, usize),
}

#[derive(Clone, Debug)]
enum ClassItem {
    Range(char, char),
    Word,
    Digit,
    Space,
}

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn chars_equal(a: char, b: char, case_insensitive: bool) -> bool {
    if a == b {
        return true;
    }
    case_insensitive && a.to_lowercase().eq(b.to_lowercase())
}

fn class_item_matches(item: &ClassItem, c: char) -> bool {
    match item {
        ClassItem::Range(lo, hi) => *lo <= c && c <= *hi,
        ClassItem::Word => is_word(c),
        ClassItem::Digit => c.is_ascii_digit(),
        ClassItem::Space => matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0b' | '\x0c'),
    }
}

/// `[...]` with `negated`, and `case_insensitive` applied to the letters.
fn class_matches(items: &[ClassItem], negated: bool, case_insensitive: bool, c: char) -> bool {
    let mut found = items.iter().any(|item| class_item_matches(item, c));
    if !found && case_insensitive {
        found = c
            .to_lowercase()
            .chain(c.to_uppercase())
            .any(|variant| items.iter().any(|item| class_item_matches(item, variant)));
    }
    found != negated
}

struct Parser<'a> {
    chars: &'a [char],
    pos: usize,
}

impl Parser<'_> {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn next(&mut self) -> Option<char> {
        let c = self.peek();
        self.pos += 1;
        c
    }

    /// Alternatives up to a `)` or the end.
    fn parse_alt(&mut self, case_insensitive: bool) -> Result<Vec<Vec<Node>>, ()> {
        let mut alts = vec![Vec::new()];
        loop {
            match self.peek() {
                None | Some(')') => return Ok(alts),
                Some('|') => {
                    self.pos += 1;
                    alts.push(Vec::new());
                }
                Some(_) => {
                    let atom = self.parse_atom(case_insensitive)?;
                    let atom = self.parse_repetition(atom)?;
                    alts.last_mut().ok_or(())?.push(atom);
                }
            }
        }
    }

    fn parse_repetition(&mut self, atom: Node) -> Result<Node, ()> {
        let (min, max) = match self.peek() {
            Some('*') => (0, usize::MAX),
            Some('+') => (1, usize::MAX),
            Some('?') => (0, 1),
            _ => return Ok(atom),
        };
        self.pos += 1;
        if matches!(atom, Node::StartText | Node::EndText | Node::WordBoundary) {
            return Err(());
        }
        Ok(Node::Repeat(Box::new(atom), min, max))
    }

    fn parse_atom(&mut self, case_insensitive: bool) -> Result<Node, ()> {
        match self.next().ok_or(())? {
            '*' | '+' | '?' => Err(()),
            '.' => Ok(Node::Any),
            '^' => Ok(Node::StartText),
            '$' => Ok(Node::EndText),
            '(' => self.parse_group(case_insensitive),
            '[' => self.parse_class(case_insensitive),
            '\\' => self.parse_escape(case_insensitive),
            c => Ok(Node::Char(c, case_insensitive)),
        }
    }

    fn parse_group(&mut self, case_insensitive: bool) -> Result<Node, ()> {
        let mut case_insensitive = case_insensitive;
        if self.peek() == Some('?') {
            self.pos += 1;
            if self.peek() == Some('-') {
                // `(?-i:...)`: the letters inside are case sensitive.
                self.pos += 1;
                if self.next() != Some('i') || self.next() != Some(':') {
                    return Err(());
                }
                case_insensitive = false;
            } else {
                match self.next() {
                    Some(':') => {}
                    Some('i') if self.peek() == Some(':') => {
                        self.pos += 1;
                        case_insensitive = true;
                    }
                    _ => return Err(()),
                }
            }
        }
        let alts = self.parse_alt(case_insensitive)?;
        if self.next() != Some(')') {
            return Err(());
        }
        Ok(Node::Alt(alts))
    }

    fn parse_class(&mut self, case_insensitive: bool) -> Result<Node, ()> {
        let mut negated = false;
        if self.peek() == Some('^') {
            self.pos += 1;
            negated = true;
        }
        let mut items = Vec::new();
        let mut first = true;
        loop {
            let c = self.next().ok_or(())?;
            if c == ']' && !first {
                break;
            }
            first = false;
            let lo = if c == '\\' {
                match self.next().ok_or(())? {
                    'w' => {
                        items.push(ClassItem::Word);
                        continue;
                    }
                    'd' => {
                        items.push(ClassItem::Digit);
                        continue;
                    }
                    's' => {
                        items.push(ClassItem::Space);
                        continue;
                    }
                    other => other,
                }
            } else {
                c
            };
            if self.peek() == Some('-') && self.chars.get(self.pos + 1).is_some_and(|c| *c != ']') {
                self.pos += 1;
                let hi = self.next().ok_or(())?;
                if hi < lo {
                    return Err(());
                }
                items.push(ClassItem::Range(lo, hi));
            } else {
                items.push(ClassItem::Range(lo, lo));
            }
        }
        Ok(Node::Class(items, negated, case_insensitive))
    }

    fn parse_escape(&mut self, case_insensitive: bool) -> Result<Node, ()> {
        let c = self.next().ok_or(())?;
        Ok(match c {
            'b' => Node::WordBoundary,
            'w' => Node::Class(vec![ClassItem::Word], false, case_insensitive),
            'W' => Node::Class(vec![ClassItem::Word], true, case_insensitive),
            'd' => Node::Class(vec![ClassItem::Digit], false, case_insensitive),
            'D' => Node::Class(vec![ClassItem::Digit], true, case_insensitive),
            's' => Node::Class(vec![ClassItem::Space], false, case_insensitive),
            'S' => Node::Class(vec![ClassItem::Space], true, case_insensitive),
            c if c.is_ascii_alphanumeric() => return Err(()),
            c => Node::Char(c, case_insensitive),
        })
    }
}

fn match_alt(
    alts: &[Vec<Node>],
    text: &[char],
    pos: usize,
    k: &mut dyn FnMut(usize) -> bool,
) -> bool {
    alts.iter().any(|seq| match_seq(seq, 0, text, pos, k))
}

fn match_seq(
    seq: &[Node],
    i: usize,
    text: &[char],
    pos: usize,
    k: &mut dyn FnMut(usize) -> bool,
) -> bool {
    if i == seq.len() {
        return k(pos);
    }
    match_node(&seq[i], text, pos, &mut |next| {
        match_seq(seq, i + 1, text, next, k)
    })
}

fn match_node(node: &Node, text: &[char], pos: usize, k: &mut dyn FnMut(usize) -> bool) -> bool {
    match node {
        Node::Char(c, ci) => pos < text.len() && chars_equal(text[pos], *c, *ci) && k(pos + 1),
        Node::Any => pos < text.len() && text[pos] != '\n' && k(pos + 1),
        Node::Class(items, negated, ci) => {
            pos < text.len() && class_matches(items, *negated, *ci, text[pos]) && k(pos + 1)
        }
        Node::StartText => pos == 0 && k(pos),
        Node::EndText => pos == text.len() && k(pos),
        Node::WordBoundary => {
            let before = pos > 0 && is_word(text[pos - 1]);
            let after = pos < text.len() && is_word(text[pos]);
            before != after && k(pos)
        }
        Node::Alt(alts) => match_alt(alts, text, pos, k),
        Node::Repeat(inner, min, max) => match_repeat(inner, *min, *max, 0, text, pos, k),
    }
}

fn match_repeat(
    inner: &Node,
    min: usize,
    max: usize,
    count: usize,
    text: &[char],
    pos: usize,
    k: &mut dyn FnMut(usize) -> bool,
) -> bool {
    // Greedy: one more repetition first, then the rest.
    if count < max {
        let more = match_node(inner, text, pos, &mut |next| {
            if next == pos {
                // An empty repetition cannot make progress.
                return false;
            }
            match_repeat(inner, min, max, count + 1, text, next, k)
        });
        if more {
            return true;
        }
    }
    count >= min && k(pos)
}

/// A compiled test pattern.
struct TestRegex {
    alts: Vec<Vec<Node>>,
}

impl Regex for TestRegex {
    fn partial_match(&self, text: &str) -> bool {
        let chars: Vec<char> = text.chars().collect();
        (0..=chars.len()).any(|start| match_alt(&self.alts, &chars, start, &mut |_| true))
    }
}

/// Compiles with the test matcher. Patterns that it rejects give `None`.
struct TestRegexCompiler;

impl RegexCompiler for TestRegexCompiler {
    fn compile(&self, pattern: &str, case_sensitive: bool) -> Option<Box<dyn Regex>> {
        let chars: Vec<char> = pattern.chars().collect();
        let mut parser = Parser {
            chars: &chars,
            pos: 0,
        };
        let alts = parser.parse_alt(!case_sensitive).ok()?;
        if parser.pos != chars.len() {
            return None;
        }
        Some(Box::new(TestRegex { alts }))
    }
}

// ---------------------------------------------------------------------------
// Fixtures.

/// `TestUserData`: a `SupportsUserData` that keeps its data in a map.
#[derive(Default)]
struct TestUserData {
    data: RefCell<HashMap<String, Rc<dyn Any>>>,
}

impl SupportsUserData for TestUserData {
    fn get_user_data(&self, key: &str) -> Option<Rc<dyn Any>> {
        self.data.borrow().get(key).cloned()
    }

    fn set_user_data(&self, key: &str, data: Rc<dyn Any>) {
        self.data.borrow_mut().insert(key.to_string(), data);
    }
}

/// A feature list with `CHECKOUT_TELEMETRY` enabled, and the given parameters.
fn features_with_params(params: &[(&str, &str)]) -> FeatureList {
    let mut features = FeatureList::default();
    features.set_enabled(&CHECKOUT_TELEMETRY, true);
    for (name, value) in params {
        features.set_param(&CHECKOUT_TELEMETRY, name, value);
    }
    features
}

fn utf16(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// `MerchantPageClassifierTest::CreateClassifier`.
fn create_classifier(params: &[(&str, &str)]) -> MerchantPageClassifier {
    MerchantPageClassifier::new(&TestRegexCompiler, &features_with_params(params))
}

fn classify(
    classifier: &MerchantPageClassifier,
    url: &str,
    title: &str,
) -> MerchantClassificationResult {
    classifier.classify(&gurl(url), &utf16(title))
}

fn result(
    page_type: MerchantPageType,
    match_source: WebPaymentsClassifierResult,
) -> MerchantClassificationResult {
    MerchantClassificationResult {
        page_type,
        match_source,
    }
}

/// `MerchantPageClassifierTest::classifier_`: the default patterns.
fn default_classifier() -> MerchantPageClassifier {
    create_classifier(&[])
}

// ---------------------------------------------------------------------------
// Classifier tests.

#[test]
fn match_sources_and_case_insensitivity() {
    let classifier = default_classifier();
    assert_eq!(
        classify(
            &classifier,
            "https://store.example/products/shoes",
            "Running Shoes"
        ),
        result(NoPage, NoMatch)
    );
    assert_eq!(
        classify(&classifier, "http://store.example/CHECKOUT?step=2", ""),
        result(CheckoutPage, UrlOnly)
    );
    assert_eq!(
        classify(&classifier, "https://store.example/", "SECURE CHECKOUT"),
        result(CheckoutPage, TitleOnly)
    );
    assert_eq!(
        classify(
            &classifier,
            "https://store.example/checkout",
            "Secure Checkout"
        ),
        result(CheckoutPage, BothUrlAndTitle)
    );
    assert_eq!(
        classify(&classifier, "https://store.example/Order-Confirmation", ""),
        result(OrderConfirmationPage, UrlOnly)
    );
    assert_eq!(
        classify(&classifier, "https://store.example/", "ORDER CONFIRMATION"),
        result(OrderConfirmationPage, TitleOnly)
    );
    assert_eq!(
        classify(
            &classifier,
            "https://store.example/order-confirmation",
            "Order Confirmation"
        ),
        result(OrderConfirmationPage, BothUrlAndTitle)
    );
}

#[test]
fn order_confirmation_precedes_checkout() {
    let classifier = default_classifier();
    assert_eq!(
        classify(
            &classifier,
            "https://store.example/checkout/thank-you",
            "Checkout"
        ),
        result(OrderConfirmationPage, UrlOnly)
    );
    assert_eq!(
        classify(
            &classifier,
            "https://store.example/checkout/thank-you",
            "Thank You - Checkout"
        ),
        result(OrderConfirmationPage, BothUrlAndTitle)
    );
    assert_eq!(
        classify(
            &classifier,
            "https://store.example/checkout/complete",
            "Order Confirmation"
        ),
        result(OrderConfirmationPage, TitleOnly)
    );
}

#[test]
fn ignores_invalid_and_non_http_urls() {
    let classifier = default_classifier();
    for url in [
        "",
        "https://:invalid_port/checkout",
        "chrome://checkout/payment",
        "about:blank",
        "data:text/html,/checkout",
        "file:///checkout",
    ] {
        assert_eq!(
            classify(&classifier, url, "Order Confirmation"),
            result(NoPage, NoMatch),
            "{url}"
        );
    }
}

#[test]
fn matches_full_url_including_query_and_ref() {
    let classifier = default_classifier();
    assert_eq!(
        classify(
            &classifier,
            "http://store.example.com/login?and_then=http://store.example.com/checkout",
            ""
        ),
        result(CheckoutPage, UrlOnly)
    );
    assert_eq!(
        classify(&classifier, "https://store.example/login?next=checkout", ""),
        result(NoPage, NoMatch)
    );
    assert_eq!(
        classify(&classifier, "https://checkout.store.example/cart", ""),
        result(NoPage, NoMatch)
    );
    assert_eq!(
        classify(
            &classifier,
            "https://checkout:payment@store.example/cart",
            ""
        ),
        result(NoPage, NoMatch)
    );
    assert_eq!(
        classify(&classifier, "https://store.example/cart#/checkouts", ""),
        result(CheckoutPage, UrlOnly)
    );
    assert_eq!(
        classify(&classifier, "https://store.example/shop#/thankyou", ""),
        result(OrderConfirmationPage, UrlOnly)
    );
    assert_eq!(
        classify(&classifier, "https://store.example/checkout#shipping", ""),
        result(CheckoutPage, UrlOnly)
    );
}

#[test]
fn handles_empty_and_malformed_utf16_titles() {
    let classifier = default_classifier();
    assert_eq!(
        classify(
            &classifier,
            "https://store.example/",
            "Caf\u{e9} \u{b7} Checkout"
        ),
        result(CheckoutPage, TitleOnly)
    );
    // An unpaired surrogate becomes U+FFFD, and the rest of the title matches.
    let mut malformed = vec![0xD800u16];
    malformed.extend(utf16("Order Confirmation"));
    assert_eq!(
        classifier.classify(&gurl("https://store.example/"), &malformed),
        result(OrderConfirmationPage, TitleOnly)
    );

    let classifier = create_classifier(&[("checkout_title_regex", ".*")]);
    assert_eq!(
        classify(&classifier, "https://store.example/", ""),
        result(NoPage, NoMatch)
    );
    assert_eq!(
        classify(&classifier, "https://store.example/", "x"),
        result(CheckoutPage, TitleOnly)
    );
}

#[test]
fn overrides_regexes_via_feature_params() {
    let classifier = create_classifier(&[
        ("checkout_url_regex", ".*/bag(?:[/?#].*|$)"),
        (
            "order_confirmation_url_regex",
            ".*/(?-i:Confirmed)(?:[/?#].*|$)",
        ),
        ("checkout_title_regex", r"\bpanier\b"),
        (
            "order_confirmation_title_regex",
            "\\bcommande confirm\u{e9}e\\b",
        ),
    ]);
    assert_eq!(
        classify(&classifier, "https://store.example/checkout", "Checkout"),
        result(NoPage, NoMatch)
    );
    assert_eq!(
        classify(&classifier, "https://store.example/bag", "Panier"),
        result(CheckoutPage, BothUrlAndTitle)
    );
    assert_eq!(
        classify(&classifier, "https://store.example/confirmed", ""),
        result(NoPage, NoMatch)
    );
    assert_eq!(
        classify(
            &classifier,
            "https://store.example/Confirmed",
            "Commande Confirm\u{c9}e"
        ),
        result(OrderConfirmationPage, BothUrlAndTitle)
    );
}

#[test]
fn ignores_invalid_and_empty_regex_params() {
    let broken_classifier = create_classifier(&[
        ("checkout_url_regex", "[unclosed"),
        ("order_confirmation_title_regex", "*invalid"),
    ]);
    assert_eq!(
        classify(&broken_classifier, "https://store.example/checkout", ""),
        result(NoPage, NoMatch)
    );
    assert_eq!(
        classify(
            &broken_classifier,
            "https://store.example/checkout",
            "Checkout"
        ),
        result(CheckoutPage, TitleOnly)
    );
    assert_eq!(
        classify(
            &broken_classifier,
            "https://store.example/order-confirmation",
            "Order Confirmation"
        ),
        result(OrderConfirmationPage, UrlOnly)
    );

    let empty_param_classifier = create_classifier(&[("checkout_url_regex", "")]);
    assert_eq!(
        classify(
            &empty_param_classifier,
            "https://store.example/checkout",
            ""
        ),
        result(NoPage, NoMatch)
    );
    assert_eq!(
        classify(
            &empty_param_classifier,
            "https://store.example/order-confirmation",
            ""
        ),
        result(OrderConfirmationPage, UrlOnly)
    );
}

// ---------------------------------------------------------------------------
// Navigation tracker tests.

fn eligible_navigation() -> MerchantNavigationInfo {
    MerchantNavigationInfo {
        is_http_or_https: true,
        ..Default::default()
    }
}

fn enabled_features() -> FeatureList {
    features_with_params(&[])
}

#[test]
fn caches_classifier_per_user_data() {
    let user_data = TestUserData::default();
    let bag_features = features_with_params(&[("checkout_url_regex", ".*/bag")]);
    {
        let mut tracker = MerchantPageNavigationTracker::new(&user_data);
        tracker.on_navigation_committed(&bag_features, &eligible_navigation());
        tracker.on_title_updated(
            &TestRegexCompiler,
            &bag_features,
            &gurl("https://store.example/bag"),
            &utf16(""),
        );
        assert!(tracker.classified_checkout_for_testing());
    }

    // Changing the feature param keeps the cached classifier on `user_data`,
    // while a separate `TestUserData` picks up the new regex.
    let trolley_features = features_with_params(&[("checkout_url_regex", ".*/trolley")]);
    let mut same_user_data_tracker = MerchantPageNavigationTracker::new(&user_data);
    same_user_data_tracker.on_navigation_committed(&trolley_features, &eligible_navigation());
    same_user_data_tracker.on_title_updated(
        &TestRegexCompiler,
        &trolley_features,
        &gurl("https://store.example/trolley"),
        &utf16(""),
    );
    assert!(!same_user_data_tracker.classified_checkout_for_testing());
    same_user_data_tracker.on_title_updated(
        &TestRegexCompiler,
        &trolley_features,
        &gurl("https://store.example/bag"),
        &utf16(""),
    );
    assert!(same_user_data_tracker.classified_checkout_for_testing());

    let other_user_data = TestUserData::default();
    let mut other_user_data_tracker = MerchantPageNavigationTracker::new(&other_user_data);
    other_user_data_tracker.on_navigation_committed(&trolley_features, &eligible_navigation());
    other_user_data_tracker.on_title_updated(
        &TestRegexCompiler,
        &trolley_features,
        &gurl("https://store.example/bag"),
        &utf16(""),
    );
    assert!(!other_user_data_tracker.classified_checkout_for_testing());
    other_user_data_tracker.on_title_updated(
        &TestRegexCompiler,
        &trolley_features,
        &gurl("https://store.example/trolley"),
        &utf16(""),
    );
    assert!(other_user_data_tracker.classified_checkout_for_testing());
}

#[test]
fn ignores_titles_when_not_tracking() {
    let user_data = TestUserData::default();
    let features = enabled_features();
    let mut tracker = MerchantPageNavigationTracker::new(&user_data);
    tracker.on_title_updated(
        &TestRegexCompiler,
        &features,
        &gurl("https://store.example/checkout"),
        &utf16("Checkout"),
    );
    assert!(!tracker.classified_checkout_for_testing());
    assert!(!tracker.classified_order_confirmation_for_testing());
}

#[test]
fn classifies_stages_and_resets_across_navigations() {
    let user_data = TestUserData::default();
    let features = enabled_features();
    let mut tracker = MerchantPageNavigationTracker::new(&user_data);
    tracker.on_navigation_committed(&features, &eligible_navigation());
    tracker.on_title_updated(
        &TestRegexCompiler,
        &features,
        &gurl("https://store.example/checkout"),
        &utf16("Checkout"),
    );
    assert!(tracker.classified_checkout_for_testing());
    assert!(!tracker.classified_order_confirmation_for_testing());

    // A subsequent eligible navigation resets classification immediately.
    tracker.on_navigation_committed(&features, &eligible_navigation());
    assert!(!tracker.classified_checkout_for_testing());
    assert!(!tracker.classified_order_confirmation_for_testing());

    tracker.on_title_updated(
        &TestRegexCompiler,
        &features,
        &gurl("https://store.example/order-confirmation"),
        &utf16("Order Confirmation"),
    );
    assert!(!tracker.classified_checkout_for_testing());
    assert!(tracker.classified_order_confirmation_for_testing());

    tracker.on_navigation_committed(&features, &MerchantNavigationInfo::default());
    assert!(!tracker.classified_checkout_for_testing());
    assert!(!tracker.classified_order_confirmation_for_testing());
}

#[test]
fn classifies_both_stages_on_in_place_title_transition() {
    let user_data = TestUserData::default();
    let features = enabled_features();
    let mut tracker = MerchantPageNavigationTracker::new(&user_data);
    tracker.on_navigation_committed(&features, &eligible_navigation());
    tracker.on_title_updated(
        &TestRegexCompiler,
        &features,
        &gurl("https://store.example/"),
        &utf16("Checkout"),
    );
    assert!(tracker.classified_checkout_for_testing());
    assert!(!tracker.classified_order_confirmation_for_testing());

    tracker.on_title_updated(
        &TestRegexCompiler,
        &features,
        &gurl("https://store.example/"),
        &utf16("Order Confirmation"),
    );
    assert!(tracker.classified_checkout_for_testing());
    assert!(tracker.classified_order_confirmation_for_testing());
}

#[test]
fn keeps_classification_on_repeated_and_non_matching_titles() {
    let user_data = TestUserData::default();
    let features = enabled_features();
    let mut tracker = MerchantPageNavigationTracker::new(&user_data);
    tracker.on_navigation_committed(&features, &eligible_navigation());
    tracker.on_title_updated(
        &TestRegexCompiler,
        &features,
        &gurl("https://store.example/checkout"),
        &utf16("Checkout"),
    );
    tracker.on_title_updated(
        &TestRegexCompiler,
        &features,
        &gurl("https://store.example/checkout"),
        &utf16("Checkout"),
    );
    tracker.on_title_updated(
        &TestRegexCompiler,
        &features,
        &gurl("https://store.example/"),
        &utf16("Store Home"),
    );
    assert!(tracker.classified_checkout_for_testing());
    assert!(!tracker.classified_order_confirmation_for_testing());
}

#[test]
fn ignores_ineligible_navigations() {
    let user_data = TestUserData::default();
    let features = enabled_features();
    let checkout = gurl("https://store.example/checkout");
    let title = utf16("Checkout");

    let expect_ineligible = |info: MerchantNavigationInfo| {
        let mut tracker = MerchantPageNavigationTracker::new(&user_data);
        tracker.on_navigation_committed(&features, &eligible_navigation());
        tracker.on_title_updated(&TestRegexCompiler, &features, &checkout, &title);
        assert!(tracker.classified_checkout_for_testing());
        tracker.on_navigation_committed(&features, &info);
        assert!(!tracker.classified_checkout_for_testing());
        tracker.on_title_updated(&TestRegexCompiler, &features, &checkout, &title);
        assert!(!tracker.classified_checkout_for_testing());
    };
    expect_ineligible(MerchantNavigationInfo::default());
    expect_ineligible(MerchantNavigationInfo {
        is_http_or_https: true,
        is_history: true,
        ..Default::default()
    });
    expect_ineligible(MerchantNavigationInfo {
        is_http_or_https: true,
        is_reload: true,
        ..Default::default()
    });
    expect_ineligible(MerchantNavigationInfo {
        is_http_or_https: true,
        is_error_page: true,
        ..Default::default()
    });
    expect_ineligible(MerchantNavigationInfo {
        is_http_or_https: true,
        is_origin_opaque: true,
        ..Default::default()
    });
    for status in [400, 404, 500, 599] {
        expect_ineligible(MerchantNavigationInfo {
            is_http_or_https: true,
            http_status_code: status,
            ..Default::default()
        });
    }

    for status in [0, 200, 399, 600] {
        let mut tracker = MerchantPageNavigationTracker::new(&user_data);
        tracker.on_navigation_committed(
            &features,
            &MerchantNavigationInfo {
                is_http_or_https: true,
                http_status_code: status,
                ..Default::default()
            },
        );
        tracker.on_title_updated(&TestRegexCompiler, &features, &checkout, &title);
        assert!(tracker.classified_checkout_for_testing(), "status {status}");
    }
}

#[test]
fn does_not_track_when_feature_disabled() {
    let user_data = TestUserData::default();
    let features = FeatureList::default();
    let mut tracker = MerchantPageNavigationTracker::new(&user_data);
    tracker.on_navigation_committed(&features, &eligible_navigation());
    tracker.on_title_updated(
        &TestRegexCompiler,
        &features,
        &gurl("https://store.example/checkout"),
        &utf16("Checkout"),
    );
    assert!(!tracker.classified_checkout_for_testing());
    assert!(!tracker.classified_order_confirmation_for_testing());
}
