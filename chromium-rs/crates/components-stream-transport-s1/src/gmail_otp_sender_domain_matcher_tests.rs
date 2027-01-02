// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The tests of `gmail_otp_sender_domain_matcher.rs`, from
//! `gmail_otp_sender_domain_matcher_unittest.cc`.
//!
//! The checker runs on a fake affiliation service, which answers on the task
//! queue as the C++ fake does. The `StripWWW` of the matcher is the ported
//! `url_formatter::strip_www`, with the fakes that the formatter tests use for
//! IDNA and the spoof checker.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use components_affiliations_s1::affiliation_service::{
    AffiliationService, ChangePasswordUrlCallback, ChangePasswordUrlMatch, GroupsCallback,
    ResultCallback,
};
use components_affiliations_s1::affiliation_source::AffiliationSource;
use components_feature_engagement_s1::keyed_service::KeyedService;
use components_regional_capabilities_s1::affiliation_utils::{
    AffiliatedFacets, Facet, FacetBrandingInfo, FacetUri, GroupedFacets,
};
use components_regional_capabilities_s1::url_env::UrlEnv;
use components_skills_s1::domain_relation_checker::DomainRelationChecker;
use components_sync_s3::idn_spoof_checker_types::{
    IdnSpoofCheckerResult, SkeletonType, TopDomainEntry,
};
use components_url_formatter_s2::url_formatter::{
    strip_www, FormatterEnv, IdnSpoofChecker, Skeletons, Uidna,
};
use net_base_s1::registry_controlled_domain::RuleList;
use third_party_api::icu::Idna;
use url_parse_s1::Url;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

use crate::gmail_otp_sender_domain_matcher::{
    GmailOtpSenderDomainMatchType, GmailOtpSenderDomainMatcher, WwwStripper,
};

/// The IDNA for ASCII hosts. Every host in these tests is ASCII, so it only
/// has to accept them.
struct AsciiIdna;

impl Idna for AsciiIdna {
    fn to_ascii(&self, host: &[u16]) -> Option<Vec<u16>> {
        host.iter().all(|&c| c < 0x80).then(|| host.to_vec())
    }
}

/// The public suffixes that the tests need.
fn suffixes() -> RuleList {
    RuleList::new(&["com"], &[])
}

/// The IDN spoof checker, which is not ported. The hosts of these tests have
/// no `xn--` label, so they never reach it.
struct NoIdnSpoofChecker;

impl IdnSpoofChecker for NoIdnSpoofChecker {
    fn safe_to_display_as_unicode(
        &self,
        _label: &[u16],
        _top_level_domain: &[u8],
        _top_level_domain_unicode: &[u16],
    ) -> IdnSpoofCheckerResult {
        IdnSpoofCheckerResult::None
    }

    fn get_similar_top_domain(&self, _host: &[u16]) -> TopDomainEntry {
        TopDomainEntry::default()
    }

    fn get_skeletons(&self, _host: &[u16]) -> Skeletons {
        BTreeSet::new()
    }

    fn is_top_domain(&self, _url: &GURL) -> bool {
        false
    }

    fn is_domain_and_registry_a_top_domain(&self, _domain_and_registry: &str) -> bool {
        false
    }

    fn lookup_skeleton_in_top_domains(
        &self,
        _skeleton: &str,
        _skeleton_type: SkeletonType,
    ) -> TopDomainEntry {
        TopDomainEntry::default()
    }

    fn maybe_remove_diacritics(&self, host: &[u16]) -> Vec<u16> {
        host.to_vec()
    }
}

/// ICU's UIDNA, which is not ported. It never converts a label.
struct NoUidna;

impl Uidna for NoUidna {
    fn label_to_unicode(&self, _label: &[u16]) -> Option<Vec<u16>> {
        None
    }
}

/// `url_formatter::StripWWW`, with the environment of the formatter tests.
struct FormatterWwwStripper;

impl WwwStripper for FormatterWwwStripper {
    fn strip_www(&self, host: &[u8]) -> Vec<u8> {
        let host = std::str::from_utf8(host).expect("hosts of these tests are ASCII");
        let idna = AsciiIdna;
        let rules = suffixes();
        let idn = NoIdnSpoofChecker;
        let uidna = NoUidna;
        let env = FormatterEnv {
            url: UrlEnv::new(&idna, &rules),
            idn: &idn,
            uidna: &uidna,
        };
        strip_www(&env, host).into_bytes()
    }
}

fn gurl(spec: &str) -> GURL {
    url_parse_s1::gurl(spec)
}

/// `Facet{FacetURI::FromCanonicalSpec(spec)}`.
fn facet(spec: &str) -> Facet {
    Facet::new(
        FacetUri::from_canonical_spec(spec.as_bytes()),
        FacetBrandingInfo::default(),
        GURL::default(),
        Vec::new(),
    )
}

/// `FakeAffiliationService` of `fake_affiliation_service.cc`. Its answers
/// are posted to the task queue, as the C++ posts them.
struct FakeAffiliationService {
    queue: TaskQueue,
    affiliation_groups: Vec<AffiliatedFacets>,
    grouped_facets: Vec<GroupedFacets>,
    cache: Vec<FacetUri>,
}

impl FakeAffiliationService {
    fn new(queue: TaskQueue) -> Self {
        Self {
            queue,
            affiliation_groups: Vec::new(),
            grouped_facets: Vec::new(),
            cache: Vec::new(),
        }
    }

    fn answer(&self, answer: impl FnOnce() + 'static) {
        self.queue.post(answer);
    }

    fn add_affiliation_group(&mut self, group: AffiliatedFacets, add_to_cache: bool) {
        if add_to_cache {
            for facet in &group {
                self.cache.push(facet.uri.clone());
            }
        }
        self.affiliation_groups.push(group);
    }

    fn add_grouped_facets(&mut self, group: GroupedFacets, add_to_cache: bool) {
        if add_to_cache {
            for facet in &group.facets {
                self.cache.push(facet.uri.clone());
            }
        }
        self.grouped_facets.push(group);
    }
}

impl KeyedService for FakeAffiliationService {}

impl AffiliationService for FakeAffiliationService {
    fn fetch_change_password_url(&mut self, _url: &GURL, callback: ChangePasswordUrlCallback) {
        self.answer(move || {
            callback(Some(ChangePasswordUrlMatch::new(
                GURL::default(),
                Vec::new(),
                Default::default(),
            )))
        });
    }

    fn get_affiliations_and_branding(
        &mut self,
        facet_uri: &FacetUri,
        result_callback: ResultCallback,
    ) {
        if !self.cache.contains(facet_uri) {
            self.answer(move || result_callback(&AffiliatedFacets::new(), false));
            return;
        }
        for group in &self.affiliation_groups {
            if group.iter().any(|facet| facet.uri == *facet_uri) {
                let group = group.clone();
                self.answer(move || result_callback(&group, true));
                return;
            }
        }
        // No seeded group matches: a single-element group with the queried
        // facet itself, so that the facet always finds itself.
        let self_group = vec![Facet::new(
            facet_uri.clone(),
            FacetBrandingInfo::default(),
            GURL::default(),
            Vec::new(),
        )];
        self.answer(move || result_callback(&self_group, true));
    }

    fn prefetch(&mut self, _facet_uri: &FacetUri, _keep_fresh_until: chromium_base::time::Time) {}

    fn cancel_prefetch(
        &mut self,
        _facet_uri: &FacetUri,
        _keep_fresh_until: chromium_base::time::Time,
    ) {
    }

    fn keep_prefetch_for_facets(&mut self, _facet_uris: Vec<FacetUri>) {}

    fn trim_unused_cache(&mut self, _facet_uris: Vec<FacetUri>) {}

    fn get_grouping_info(&mut self, facet_uris: Vec<FacetUri>, callback: GroupsCallback) {
        let mut result = Vec::with_capacity(facet_uris.len());
        for facet_uri in &facet_uris {
            let mut matched_group = GroupedFacets {
                facets: vec![Facet::new(
                    facet_uri.clone(),
                    FacetBrandingInfo::default(),
                    GURL::default(),
                    Vec::new(),
                )],
                branding_info: FacetBrandingInfo::default(),
            };
            for group in &self.grouped_facets {
                if group.facets.iter().any(|facet| facet.uri == *facet_uri) {
                    matched_group = group.clone();
                    break;
                }
            }
            result.push(matched_group);
        }
        self.answer(move || callback(&result));
    }

    fn get_psl_extensions(&mut self, callback: Box<dyn FnOnce(Vec<String>)>) {
        // The PSL extensions are empty in these tests.
        self.answer(move || callback(Vec::new()));
    }

    fn update_affiliations_and_branding(
        &mut self,
        facets: &[FacetUri],
        callback: Box<dyn FnOnce()>,
    ) {
        for facet in facets {
            self.cache.push(facet.clone());
        }
        self.answer(callback);
    }

    fn register_source(&mut self, _source: Box<dyn AffiliationSource>) {}
}

/// The checker for the tests, and the fake service that it asks.
struct Fixture {
    queue: TaskQueue,
    service: Rc<RefCell<FakeAffiliationService>>,
    checker: Rc<DomainRelationChecker>,
    idna: Rc<dyn Idna>,
    stripper: Rc<dyn WwwStripper>,
}

impl Fixture {
    fn new() -> Self {
        let queue = TaskQueue::default();
        let service = Rc::new(RefCell::new(FakeAffiliationService::new(queue.clone())));
        let shared_service: Rc<RefCell<dyn AffiliationService>> = service.clone();
        let idna: Rc<dyn Idna> = Rc::new(AsciiIdna);
        let checker = Rc::new(DomainRelationChecker::new(
            Rc::clone(&idna),
            Rc::new(suffixes()),
            shared_service,
            queue.clone(),
        ));
        Self {
            queue,
            service,
            checker,
            idna,
            stripper: Rc::new(FormatterWwwStripper),
        }
    }

    /// A matcher for the frame at `frame_url`, which shares the checker.
    fn matcher(&self, frame_url: &str) -> GmailOtpSenderDomainMatcher {
        GmailOtpSenderDomainMatcher::new(
            Rc::clone(&self.checker),
            Origin::create(&Url::default(), &gurl(frame_url)),
            Rc::clone(&self.idna),
            Rc::clone(&self.stripper),
        )
    }

    /// Runs a single check to completion and returns the resolved match type.
    /// This is `TestFuture::Take()`.
    fn check_sender(&self, sender_address: &str, frame_url: &str) -> GmailOtpSenderDomainMatchType {
        let matcher = self.matcher(frame_url);
        let result = Rc::new(Cell::new(None));
        let sink = Rc::clone(&result);
        matcher.check(
            sender_address,
            Box::new(move |match_type| sink.set(Some(match_type))),
        );
        self.queue.run_until_idle();
        result.get().expect("the check completes")
    }
}

#[test]
fn gmail_otp_sender_domain_matcher_test_same_domain_is_exact() {
    let fx = Fixture::new();
    assert_eq!(
        fx.check_sender("no-reply@example.com", "https://example.com"),
        GmailOtpSenderDomainMatchType::Exact
    );
}

#[test]
fn gmail_otp_sender_domain_matcher_test_www_frame_matching_sender_is_frame_is_www_psl() {
    // The frame origin has www., the sender domain does not. This is a PSL match
    // which resolves to the same host once www. is stripped from the frame.
    let fx = Fixture::new();
    assert_eq!(
        fx.check_sender("no-reply@example.com", "https://www.example.com"),
        GmailOtpSenderDomainMatchType::FrameIsWwwPsl
    );
}

#[test]
fn gmail_otp_sender_domain_matcher_test_www_subdomain_frame_matching_subdomain_sender_is_frame_is_www_psl(
) {
    // The frame origin is www.sub.example.com and the sender is sub.example.com:
    // a PSL match which resolves to the same host once www. is stripped.
    let fx = Fixture::new();
    assert_eq!(
        fx.check_sender("no-reply@sub.example.com", "https://www.sub.example.com"),
        GmailOtpSenderDomainMatchType::FrameIsWwwPsl
    );
}

#[test]
fn gmail_otp_sender_domain_matcher_test_www_subdomain_frame_and_root_sender_are_psl() {
    // The frame origin is www.sub.example.com and the sender is example.com:
    // stripping www. yields sub.example.com, which is not the sender, so this
    // stays a plain PSL match.
    let fx = Fixture::new();
    assert_eq!(
        fx.check_sender("no-reply@example.com", "https://www.sub.example.com"),
        GmailOtpSenderDomainMatchType::Psl
    );
}

#[test]
fn gmail_otp_sender_domain_matcher_test_www_sender_is_psl() {
    // The sender domain has www., the frame origin does not, so this is only a
    // PSL match.
    let fx = Fixture::new();
    assert_eq!(
        fx.check_sender("no-reply@www.example.com", "https://example.com"),
        GmailOtpSenderDomainMatchType::Psl
    );
}

#[test]
fn gmail_otp_sender_domain_matcher_test_www_sender_and_www_frame_are_exact() {
    let fx = Fixture::new();
    assert_eq!(
        fx.check_sender("no-reply@www.example.com", "https://www.example.com"),
        GmailOtpSenderDomainMatchType::Exact
    );
}

#[test]
fn gmail_otp_sender_domain_matcher_test_affiliated_sender_is_affiliated() {
    let fx = Fixture::new();
    fx.service.borrow_mut().add_affiliation_group(
        vec![
            facet("https://example.com"),
            facet("https://affiliated.com"),
        ],
        true,
    );
    assert_eq!(
        fx.check_sender("auth@affiliated.com", "https://example.com"),
        GmailOtpSenderDomainMatchType::Affiliated
    );
}

#[test]
fn gmail_otp_sender_domain_matcher_test_subdomain_sender_is_psl() {
    let fx = Fixture::new();
    assert_eq!(
        fx.check_sender("service@sub.example.com", "https://example.com"),
        GmailOtpSenderDomainMatchType::Psl
    );
}

#[test]
fn gmail_otp_sender_domain_matcher_test_grouped_sender_is_grouped() {
    let fx = Fixture::new();
    fx.service.borrow_mut().add_grouped_facets(
        GroupedFacets {
            facets: vec![facet("https://example.com"), facet("https://grouped.com")],
            branding_info: FacetBrandingInfo::default(),
        },
        true,
    );
    assert_eq!(
        fx.check_sender("sender@grouped.com", "https://example.com"),
        GmailOtpSenderDomainMatchType::Grouped
    );
}

#[test]
fn gmail_otp_sender_domain_matcher_test_unrelated_sender_has_no_match() {
    let fx = Fixture::new();
    assert_eq!(
        fx.check_sender("sender@nomatch.com", "https://example.com"),
        GmailOtpSenderDomainMatchType::NoMatch
    );
}

#[test]
fn gmail_otp_sender_domain_matcher_test_sender_without_domain_has_no_match() {
    let fx = Fixture::new();
    assert_eq!(
        fx.check_sender("not-an-email-address", "https://example.com"),
        GmailOtpSenderDomainMatchType::NoMatch
    );
}

#[test]
fn gmail_otp_sender_domain_matcher_test_empty_sender_has_no_match() {
    let fx = Fixture::new();
    assert_eq!(
        fx.check_sender("", "https://example.com"),
        GmailOtpSenderDomainMatchType::NoMatch
    );
}

#[test]
fn gmail_otp_sender_domain_matcher_test_non_https_frame_origins_have_no_match() {
    let fx = Fixture::new();
    assert_eq!(
        fx.check_sender("no-reply@example.com", "http://example.com"),
        GmailOtpSenderDomainMatchType::NoMatch
    );
    assert_eq!(
        fx.check_sender("no-reply@example.com", "http://sub.example.com"),
        GmailOtpSenderDomainMatchType::NoMatch
    );
    assert_eq!(
        fx.check_sender("no-reply@example.com", "http://www.example.com"),
        GmailOtpSenderDomainMatchType::NoMatch
    );
    assert_eq!(
        fx.check_sender("no-reply@localhost", "http://localhost"),
        GmailOtpSenderDomainMatchType::NoMatch
    );
    assert_eq!(
        fx.check_sender("no-reply@example.com", "ftp://example.com"),
        GmailOtpSenderDomainMatchType::NoMatch
    );
}

#[test]
fn gmail_otp_sender_domain_matcher_test_non_https_frame_does_not_match_affiliated_sender() {
    let fx = Fixture::new();
    fx.service.borrow_mut().add_affiliation_group(
        vec![
            facet("https://example.com"),
            facet("https://affiliated.com"),
        ],
        true,
    );
    assert_eq!(
        fx.check_sender("auth@affiliated.com", "http://example.com"),
        GmailOtpSenderDomainMatchType::NoMatch
    );
}

#[test]
fn gmail_otp_sender_domain_matcher_test_one_matcher_answers_concurrent_checks() {
    let fx = Fixture::new();
    let matcher = fx.matcher("https://example.com");
    let exact = Rc::new(Cell::new(None));
    let no_match = Rc::new(Cell::new(None));
    let exact_sink = Rc::clone(&exact);
    let no_match_sink = Rc::clone(&no_match);
    matcher.check(
        "no-reply@example.com",
        Box::new(move |match_type| exact_sink.set(Some(match_type))),
    );
    matcher.check(
        "sender@nomatch.com",
        Box::new(move |match_type| no_match_sink.set(Some(match_type))),
    );
    fx.queue.run_until_idle();
    assert_eq!(exact.get(), Some(GmailOtpSenderDomainMatchType::Exact));
    assert_eq!(no_match.get(), Some(GmailOtpSenderDomainMatchType::NoMatch));
}

#[test]
fn gmail_otp_sender_domain_matcher_test_has_pending_checks() {
    let fx = Fixture::new();
    let matcher = fx.matcher("https://example.com");
    assert!(!matcher.has_pending_checks());
    let result = Rc::new(Cell::new(None));
    let sink = Rc::clone(&result);
    matcher.check(
        "no-reply@example.com",
        Box::new(move |match_type| sink.set(Some(match_type))),
    );
    assert!(matcher.has_pending_checks());
    fx.queue.run_until_idle();
    assert_eq!(result.get(), Some(GmailOtpSenderDomainMatchType::Exact));
    assert!(!matcher.has_pending_checks());
}

#[test]
fn gmail_otp_sender_domain_matcher_test_destruction_cancels_the_check() {
    let fx = Fixture::new();
    let matcher = fx.matcher("https://example.com");
    let callback_ran = Rc::new(Cell::new(false));
    let flag = Rc::clone(&callback_ran);
    matcher.check("no-reply@example.com", Box::new(move |_| flag.set(true)));
    // Destroying the matcher cancels the check that is in flight.
    drop(matcher);
    // Run an identical check to completion. It takes the same path through the
    // affiliation service, so the cancelled check would have delivered its
    // result by the time this one does.
    let sentinel = fx.matcher("https://example.com");
    let result = Rc::new(Cell::new(None));
    let sink = Rc::clone(&result);
    sentinel.check(
        "no-reply@example.com",
        Box::new(move |match_type| sink.set(Some(match_type))),
    );
    fx.queue.run_until_idle();
    assert_eq!(result.get(), Some(GmailOtpSenderDomainMatchType::Exact));
    assert!(!callback_ran.get());
}
