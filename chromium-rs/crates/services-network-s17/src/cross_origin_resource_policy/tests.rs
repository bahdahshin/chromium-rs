// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/cross_origin_resource_policy_unittest.cc`.
//!
//! The C++ tests use the built-in public suffix list. The list is not in any
//! slice, so [`test_suffixes`] gives the rules that the tests use: the public
//! suffixes `com`, `org`, `uk`, `co.uk` and `io`, and the private ones
//! `github.io` and `appspot.com`.

use std::cell::RefCell;
use std::sync::OnceLock;

use chromium_mojom::bindings::PendingReceiver;
use chromium_mojom::services::network::public::mojom::blocked_by_response_reason::BlockedByResponseReason;
use chromium_mojom::services::network::public::mojom::cross_origin_embedder_policy::{
    CrossOriginEmbedderPolicyReporter, CrossOriginEmbedderPolicyValue,
};
use chromium_mojom::services::network::public::mojom::document_isolation_policy::{
    DocumentIsolationPolicyReporter, DocumentIsolationPolicyValue,
};
use chromium_mojom::services::network::public::mojom::fetch_api::{
    RequestDestination, RequestMode,
};
use chromium_mojom::services::network::public::mojom::http_response_headers::HttpResponseHeaders as WireHeaders;
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use chromium_mojom::url::mojom::url::Url as MojomUrl;
use http_util::assemble_raw_headers;
use net_base_s1::registry_controlled_domain::{RuleList, SuffixSet};
use services_network_s3::cross_origin_embedder_policy::CrossOriginEmbedderPolicy;
use services_network_s6::document_isolation_policy::DocumentIsolationPolicy;
use url_parse_s1::Url;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

use super::{CorpDeps, CrossOriginResourcePolicy, ParsedHeader};

/// The public suffix rules of the tests. See the module comment.
fn test_suffixes() -> &'static RuleList {
    static RULES: OnceLock<RuleList> = OnceLock::new();
    RULES.get_or_init(|| {
        RuleList::new(
            &["com", "org", "uk", "co.uk", "io"],
            &["github.io", "appspot.com"],
        )
    })
}

impl CorpDeps for Url<'_> {
    fn suffix_set(&self) -> &dyn SuffixSet {
        test_suffixes()
    }
}

fn deps() -> Url<'static> {
    Url::default()
}

fn gurl(spec: &str) -> GURL {
    url_parse_s1::gurl(spec)
}

fn origin(spec: &str) -> Origin {
    Origin::create(&deps(), &gurl(spec))
}

/// `ParseHeader` of the C++ test: the header block of a 200 response.
fn parse_header_of(test_headers: &str) -> ParsedHeader {
    let all_headers = format!("HTTP/1.1 200 OK\n{test_headers}\n");
    let raw = assemble_raw_headers(all_headers.as_bytes());
    CrossOriginResourcePolicy::parse_header_for_testing(Some(&raw))
}

/// `ShouldAllowSameSite` of the C++ test.
fn should_allow_same_site(initiator: &str, target: &str) -> bool {
    CrossOriginResourcePolicy::should_allow_same_site_for_testing(
        &deps(),
        &origin(initiator),
        &origin(target),
    )
}

/// A response with an optional raw header block, as `AssembleRawHeaders` gives.
fn response(raw_headers: Option<&str>, include_credentials: bool) -> URLResponseHead {
    URLResponseHead {
        headers: raw_headers.map(|text| WireHeaders {
            headers: assemble_raw_headers(text.as_bytes()),
        }),
        request_include_credentials: include_credentials,
        ..URLResponseHead::default()
    }
}

/// `corp_none`, `corp_same_origin` and `corp_cross_origin` of the C++ tests.
const CORP_SAME_ORIGIN: &str = "HTTP/1.1 200 OK\ncross-origin-resource-policy: same-origin\n";
const CORP_CROSS_ORIGIN: &str = "HTTP/1.1 200 OK\ncross-origin-resource-policy: cross-origin\n";

/// `TestCoepReporter`: records the reports.
#[derive(Default)]
struct TestCoepReporter {
    reports: RefCell<Vec<(String, RequestDestination, bool)>>,
}

impl CrossOriginEmbedderPolicyReporter for TestCoepReporter {
    fn queue_corp_violation_report(
        &self,
        blocked_url: MojomUrl,
        destination: RequestDestination,
        report_only: bool,
    ) {
        self.reports
            .borrow_mut()
            .push((blocked_url.url, destination, report_only));
    }

    fn clone(&self, _receiver: PendingReceiver<dyn CrossOriginEmbedderPolicyReporter>) {
        panic!("the tests do not clone the reporter");
    }
}

/// `TestDipReporter`: records the reports.
#[derive(Default)]
struct TestDipReporter {
    reports: RefCell<Vec<(String, RequestDestination, bool)>>,
}

impl DocumentIsolationPolicyReporter for TestDipReporter {
    fn queue_corp_violation_report(
        &self,
        blocked_url: MojomUrl,
        destination: RequestDestination,
        report_only: bool,
    ) {
        self.reports
            .borrow_mut()
            .push((blocked_url.url, destination, report_only));
    }

    fn clone(&self, _receiver: PendingReceiver<dyn DocumentIsolationPolicyReporter>) {
        panic!("the tests do not clone the reporter");
    }
}

/// `ReportingExpectations`: which reports are expected. By default none.
#[derive(Default)]
struct ReportingExpectations {
    expect_coep_report: bool,
    expect_coep_report_only: bool,
    expect_dip_report: bool,
    expect_dip_report_only: bool,
}

const ORIGINAL_URL: &str = "https://original.example.com/x/y";
const FINAL_URL: &str = "https://www.example.com/z/u";

/// The reports of one reporter, as `(original_url, destination, report_only)`
/// triples. The C++ test checks each of them. This checks the same list.
fn expected_reports(coep: bool, coep_report_only: bool) -> Vec<(String, RequestDestination, bool)> {
    let mut expected = Vec::new();
    if coep && coep_report_only {
        expected.push((ORIGINAL_URL.to_string(), RequestDestination::kImage, true));
        expected.push((ORIGINAL_URL.to_string(), RequestDestination::kImage, false));
    } else if coep {
        expected.push((ORIGINAL_URL.to_string(), RequestDestination::kImage, false));
    } else if coep_report_only {
        expected.push((ORIGINAL_URL.to_string(), RequestDestination::kImage, true));
    }
    expected
}

fn check_corp(
    request_mode: RequestMode,
    initiator: &Origin,
    response_info: &URLResponseHead,
    coep: &CrossOriginEmbedderPolicy,
    dip: &DocumentIsolationPolicy,
    expected_result: Option<BlockedByResponseReason>,
    reporting: &ReportingExpectations,
) {
    let original_url = gurl(ORIGINAL_URL);
    let final_url = gurl(FINAL_URL);
    let coep_reporter = TestCoepReporter::default();
    let dip_reporter = TestDipReporter::default();

    assert_eq!(
        expected_result,
        CrossOriginResourcePolicy::is_blocked(
            &deps(),
            &final_url,
            &original_url,
            Some(initiator),
            response_info,
            request_mode,
            RequestDestination::kImage,
            coep,
            Some(&coep_reporter),
            dip,
            Some(&dip_reporter),
        )
    );

    let coep_expected = expected_reports(
        reporting.expect_coep_report,
        reporting.expect_coep_report_only,
    );
    assert_eq!(
        coep_expected,
        *coep_reporter.reports.borrow(),
        "the COEP reports"
    );
    let dip_expected = expected_reports(
        reporting.expect_dip_report,
        reporting.expect_dip_report_only,
    );
    assert_eq!(
        dip_expected,
        *dip_reporter.reports.borrow(),
        "the DIP reports"
    );
}

fn run_corp_test_with_coep_and_dip(
    coep: &CrossOriginEmbedderPolicy,
    dip: &DocumentIsolationPolicy,
    expected_result: Option<BlockedByResponseReason>,
    include_credentials: bool,
    reporting: &ReportingExpectations,
) {
    let corp_none = response(None, include_credentials);
    let corp_same_origin = response(Some(CORP_SAME_ORIGIN), include_credentials);
    let corp_cross_origin = response(Some(CORP_CROSS_ORIGIN), include_credentials);

    let destination_origin = origin("https://www.example.com");
    let another_origin = origin("https://www2.example.com");

    // First check that COEP and DIP do not affect the following test cases.
    // 1. Responses with "same-origin" are blocked when requested cross-origin.
    //    No report is sent.
    check_corp(
        RequestMode::kNoCors,
        &another_origin,
        &corp_same_origin,
        coep,
        dip,
        Some(BlockedByResponseReason::kCorpNotSameOrigin),
        &ReportingExpectations::default(),
    );
    // 2. Responses with "cross-origin" are always allowed.
    check_corp(
        RequestMode::kNoCors,
        &another_origin,
        &corp_cross_origin,
        coep,
        dip,
        None,
        &ReportingExpectations::default(),
    );
    // 3. Same-origin responses are always allowed.
    check_corp(
        RequestMode::kNoCors,
        &destination_origin,
        &corp_same_origin,
        coep,
        dip,
        None,
        &ReportingExpectations::default(),
    );
    // 4. Requests whose mode is "cors" are always allowed.
    check_corp(
        RequestMode::kCors,
        &another_origin,
        &corp_same_origin,
        coep,
        dip,
        None,
        &ReportingExpectations::default(),
    );
    // A cross-origin request without a CORP header gives the expected result
    // and reports.
    check_corp(
        RequestMode::kNoCors,
        &another_origin,
        &corp_none,
        coep,
        dip,
        expected_result,
        reporting,
    );
}

const COEP_VALUES: [CrossOriginEmbedderPolicyValue; 3] = [
    CrossOriginEmbedderPolicyValue::kNone,
    CrossOriginEmbedderPolicyValue::kRequireCorp,
    CrossOriginEmbedderPolicyValue::kCredentialless,
];

const DIP_VALUES: [DocumentIsolationPolicyValue; 3] = [
    DocumentIsolationPolicyValue::kNone,
    DocumentIsolationPolicyValue::kIsolateAndRequireCorp,
    DocumentIsolationPolicyValue::kIsolateAndCredentialless,
];

fn coep_with(
    value: CrossOriginEmbedderPolicyValue,
    report_only: CrossOriginEmbedderPolicyValue,
) -> CrossOriginEmbedderPolicy {
    CrossOriginEmbedderPolicy {
        value,
        reporting_endpoint: None,
        report_only_value: report_only,
        report_only_reporting_endpoint: None,
    }
}

fn dip_with(
    value: DocumentIsolationPolicyValue,
    report_only: DocumentIsolationPolicyValue,
) -> DocumentIsolationPolicy {
    DocumentIsolationPolicy {
        value,
        reporting_endpoint: None,
        report_only_value: report_only,
        report_only_reporting_endpoint: None,
    }
}

#[test]
fn parse_header() {
    // Basic tests.
    assert_eq!(ParsedHeader::NoHeader, parse_header_of(""));
    assert_eq!(
        ParsedHeader::SameOrigin,
        parse_header_of("Cross-Origin-Resource-Policy: same-origin")
    );
    assert_eq!(
        ParsedHeader::SameSite,
        parse_header_of("Cross-Origin-Resource-Policy: same-site")
    );
    // Header names are case-insensitive.
    assert_eq!(
        ParsedHeader::SameOrigin,
        parse_header_of("Cross-Origin-RESOURCE-Policy: same-origin")
    );
    assert_eq!(
        ParsedHeader::SameSite,
        parse_header_of("Cross-ORIGIN-Resource-Policy: same-site")
    );
    // Header values are case-sensitive.
    assert_eq!(
        ParsedHeader::ParsingError,
        parse_header_of("Cross-Origin-Resource-Policy: sAme-origin")
    );
    assert_eq!(
        ParsedHeader::ParsingError,
        parse_header_of("Cross-Origin-Resource-Policy: saMe-site")
    );
    // Specific origins are not yet part of the spec.
    assert_eq!(
        ParsedHeader::ParsingError,
        parse_header_of("Cross-Origin-Resource-Policy: https://www.example.com")
    );
    // Parsing failures named in the note for step 3 of the fetch spec.
    assert_eq!(
        ParsedHeader::ParsingError,
        parse_header_of("Cross-Origin-Resource-Policy: same-site, same-origin")
    );
    assert_eq!(
        ParsedHeader::ParsingError,
        parse_header_of(
            "Cross-Origin-Resource-Policy: same-site\n\
             Cross-Origin-Resource-Policy: same-origin"
        )
    );
}

#[test]
fn cross_site_header_with_coep() {
    assert_eq!(
        ParsedHeader::CrossOrigin,
        parse_header_of("Cross-Origin-Resource-Policy: cross-origin")
    );
}

#[test]
fn should_allow_same_site_cases() {
    // Basic tests.
    assert!(should_allow_same_site("https://foo.com", "https://foo.com"));
    assert!(!should_allow_same_site(
        "https://foo.com",
        "https://bar.com"
    ));
    // Subdomains.
    assert!(should_allow_same_site("https://foo.a.com", "https://a.com"));
    assert!(should_allow_same_site("https://a.com", "https://bar.a.com"));
    assert!(should_allow_same_site(
        "https://foo.a.com",
        "https://bar.a.com"
    ));
    assert!(!should_allow_same_site(
        "https://foo.a.com",
        "https://b.com"
    ));
    assert!(!should_allow_same_site(
        "https://a.com",
        "https://bar.b.com"
    ));
    assert!(!should_allow_same_site(
        "https://foo.a.com",
        "https://bar.b.com"
    ));
    // Same host, different HTTPS vs HTTP scheme.
    assert!(should_allow_same_site("https://foo.com", "http://foo.com"));
    assert!(!should_allow_same_site("http://foo.com", "https://foo.com"));
    // IP addresses.
    assert!(!should_allow_same_site(
        "http://127.0.0.1",
        "http://127.0.0.1"
    ));
    // Single-label hosts have a null registrable domain: they are same-site
    // only with themselves.
    assert!(should_allow_same_site(
        "https://localhost",
        "https://localhost"
    ));
    assert!(should_allow_same_site(
        "http://localhost",
        "http://localhost"
    ));
    assert!(should_allow_same_site(
        "http://localhost:1234",
        "http://localhost:5678"
    ));
    assert!(should_allow_same_site(
        "https://localhost",
        "http://localhost"
    ));
    assert!(!should_allow_same_site(
        "http://localhost",
        "https://localhost"
    ));
    assert!(should_allow_same_site("http://intranet", "http://intranet"));
    assert!(should_allow_same_site(
        "https://intranet",
        "http://intranet"
    ));
    assert!(!should_allow_same_site(
        "http://localhost",
        "http://intranet"
    ));
    assert!(!should_allow_same_site(
        "http://intranet1",
        "http://intranet2"
    ));
    assert!(!should_allow_same_site(
        "https://intranet1",
        "https://intranet2"
    ));
    // Public suffixes have a null registrable domain.
    assert!(should_allow_same_site(
        "https://github.io",
        "http://github.io"
    ));
    assert!(!should_allow_same_site(
        "https://github.io",
        "https://appspot.com"
    ));
    assert!(!should_allow_same_site("https://co.uk", "https://org.uk"));
    assert!(!should_allow_same_site(
        "https://foo.co.uk",
        "https://co.uk"
    ));
    assert!(!should_allow_same_site("https://com", "https://org"));
    // Opaque origins are never same-site with anything else.
    assert!(!should_allow_same_site(
        "data:text/html,test",
        "http://localhost"
    ));
    assert!(!should_allow_same_site(
        "data:text/html,test",
        "http://github.io"
    ));
    assert!(!should_allow_same_site(
        "data:text/html,test",
        "https://github.io"
    ));
    assert!(!should_allow_same_site(
        "data:text/html,foo",
        "data:text/html,bar"
    ));
    // Origins with an empty host are never same-site.
    assert!(!should_allow_same_site("file:///path", "http://localhost"));
    assert!(!should_allow_same_site("file:///path1", "file:///path2"));
}

#[test]
fn with_coep_and_dip() {
    for coep_value in COEP_VALUES {
        for coep_report_only_value in COEP_VALUES {
            for dip_value in DIP_VALUES {
                for dip_report_only_value in DIP_VALUES {
                    let coep = coep_with(coep_value, coep_report_only_value);
                    let dip = dip_with(dip_value, dip_report_only_value);

                    // Non kNone values of COEP and DIP block cross-origin requests
                    // without CORP headers.
                    let expected_result = if coep_value != CrossOriginEmbedderPolicyValue::kNone
                        && dip_value != DocumentIsolationPolicyValue::kNone
                    {
                        Some(BlockedByResponseReason::kCorpNotSameOriginAfterDefaultedToSameOriginByCoepAndDip)
                    } else if coep_value != CrossOriginEmbedderPolicyValue::kNone {
                        Some(BlockedByResponseReason::kCorpNotSameOriginAfterDefaultedToSameOriginByCoep)
                    } else if dip_value != DocumentIsolationPolicyValue::kNone {
                        Some(BlockedByResponseReason::kCorpNotSameOriginAfterDefaultedToSameOriginByDip)
                    } else {
                        None
                    };

                    let reporting = ReportingExpectations {
                        expect_coep_report: coep_value != CrossOriginEmbedderPolicyValue::kNone,
                        expect_coep_report_only: coep_report_only_value
                            != CrossOriginEmbedderPolicyValue::kNone,
                        expect_dip_report: dip_value != DocumentIsolationPolicyValue::kNone,
                        expect_dip_report_only: dip_report_only_value
                            != DocumentIsolationPolicyValue::kNone,
                    };
                    run_corp_test_with_coep_and_dip(&coep, &dip, expected_result, true, &reporting);
                }
            }
        }
    }
}

#[test]
fn with_coep_and_dip_no_credentials() {
    for coep_value in COEP_VALUES {
        for coep_report_only_value in COEP_VALUES {
            for dip_value in DIP_VALUES {
                for dip_report_only_value in DIP_VALUES {
                    let coep = coep_with(coep_value, coep_report_only_value);
                    let dip = dip_with(dip_value, dip_report_only_value);

                    // COEP require-corp and DIP isolate-and-require-corp block
                    // cross-origin requests without CORP headers.
                    let require_coep = CrossOriginEmbedderPolicyValue::kRequireCorp;
                    let require_dip = DocumentIsolationPolicyValue::kIsolateAndRequireCorp;
                    let expected_result = if coep_value == require_coep && dip_value == require_dip
                    {
                        Some(BlockedByResponseReason::kCorpNotSameOriginAfterDefaultedToSameOriginByCoepAndDip)
                    } else if coep_value == require_coep {
                        Some(BlockedByResponseReason::kCorpNotSameOriginAfterDefaultedToSameOriginByCoep)
                    } else if dip_value == require_dip {
                        Some(BlockedByResponseReason::kCorpNotSameOriginAfterDefaultedToSameOriginByDip)
                    } else {
                        None
                    };

                    let reporting = ReportingExpectations {
                        expect_coep_report: coep_value == require_coep,
                        expect_coep_report_only: coep_report_only_value == require_coep,
                        expect_dip_report: dip_value == require_dip,
                        expect_dip_report_only: dip_report_only_value == require_dip,
                    };
                    run_corp_test_with_coep_and_dip(
                        &coep,
                        &dip,
                        expected_result,
                        false,
                        &reporting,
                    );
                }
            }
        }
    }
}

/// One row of the navigation table: the origin, the response, and the expected
/// results for COEP none, require-corp and credentialless.
struct NavigationCase {
    origin: Origin,
    response: URLResponseHead,
    with_coep_none: Option<BlockedByResponseReason>,
    with_coep_require_corp: Option<BlockedByResponseReason>,
    with_coep_credentialless: Option<BlockedByResponseReason>,
}

fn navigation_blocked(
    final_url: &GURL,
    original_url: &GURL,
    case: &NavigationCase,
    destination: RequestDestination,
    embedder_policy: &CrossOriginEmbedderPolicy,
    reporter: &TestCoepReporter,
) -> Option<BlockedByResponseReason> {
    CrossOriginResourcePolicy::is_navigation_blocked(
        &deps(),
        final_url,
        original_url,
        Some(&case.origin),
        &case.response,
        destination,
        embedder_policy,
        Some(reporter),
    )
}

#[test]
fn navigation_with_coep() {
    let original_url = gurl(ORIGINAL_URL);
    let final_url = gurl(FINAL_URL);
    let another_origin = origin("https://www2.example.com");
    let destination_origin = origin("https://www.example.com");
    let corp_none = response(None, false);
    let corp_same_origin = response(Some(CORP_SAME_ORIGIN), false);
    let corp_cross_origin = response(Some(CORP_CROSS_ORIGIN), false);

    let require_corp = BlockedByResponseReason::kCorpNotSameOriginAfterDefaultedToSameOriginByCoep;
    let same_origin_blocked = BlockedByResponseReason::kCorpNotSameOrigin;
    let test_cases = vec![
        // No CORP header, so COEP require-corp blocks.
        NavigationCase {
            origin: another_origin.clone(),
            response: corp_none,
            with_coep_none: None,
            with_coep_require_corp: Some(require_corp),
            with_coep_credentialless: Some(require_corp),
        },
        // `same-origin` is blocked under COEP require-corp and credentialless.
        NavigationCase {
            origin: another_origin.clone(),
            response: corp_same_origin,
            with_coep_none: None,
            with_coep_require_corp: Some(same_origin_blocked),
            with_coep_credentialless: Some(same_origin_blocked),
        },
        // `cross-origin` is always allowed.
        NavigationCase {
            origin: another_origin,
            response: corp_cross_origin,
            with_coep_none: None,
            with_coep_require_corp: None,
            with_coep_credentialless: None,
        },
        // The origins match, so the response is always allowed.
        NavigationCase {
            origin: destination_origin,
            response: response(Some(CORP_SAME_ORIGIN), false),
            with_coep_none: None,
            with_coep_require_corp: None,
            with_coep_credentialless: None,
        },
    ];

    for case in &test_cases {
        let should_be_blocked_due_to_coep = case.with_coep_none != case.with_coep_require_corp;
        let should_be_blocked_due_to_credentialless =
            case.with_coep_none != case.with_coep_credentialless;
        let reporter = TestCoepReporter::default();
        // The policy is changed step by step, as in the C++ test: a step changes
        // only the fields it names, so the report-only value of one step carries
        // into the next.
        let mut embedder_policy = CrossOriginEmbedderPolicy::default();
        let ref_url = ORIGINAL_URL.to_string();

        // COEP: none, COEP-report-only: none.
        assert_eq!(
            case.with_coep_none,
            navigation_blocked(
                &final_url,
                &original_url,
                case,
                RequestDestination::kImage,
                &embedder_policy,
                &reporter
            )
        );
        assert!(reporter.reports.borrow().is_empty());
        reporter.reports.borrow_mut().clear();

        // COEP: require-corp, COEP-report-only: none.
        embedder_policy.value = CrossOriginEmbedderPolicyValue::kRequireCorp;
        assert_eq!(
            case.with_coep_require_corp,
            navigation_blocked(
                &final_url,
                &original_url,
                case,
                RequestDestination::kImage,
                &embedder_policy,
                &reporter
            )
        );
        if should_be_blocked_due_to_coep {
            assert_eq!(
                vec![(ref_url.clone(), RequestDestination::kImage, false)],
                *reporter.reports.borrow()
            );
        } else {
            assert!(reporter.reports.borrow().is_empty());
        }
        reporter.reports.borrow_mut().clear();

        // COEP: none, COEP-report-only: require-corp.
        embedder_policy.value = CrossOriginEmbedderPolicyValue::kNone;
        embedder_policy.report_only_value = CrossOriginEmbedderPolicyValue::kRequireCorp;
        assert_eq!(
            case.with_coep_none,
            navigation_blocked(
                &final_url,
                &original_url,
                case,
                RequestDestination::kScript,
                &embedder_policy,
                &reporter
            )
        );
        if should_be_blocked_due_to_coep {
            assert_eq!(
                vec![(ref_url.clone(), RequestDestination::kScript, true)],
                *reporter.reports.borrow()
            );
        } else {
            assert!(reporter.reports.borrow().is_empty());
        }
        reporter.reports.borrow_mut().clear();

        // COEP: require-corp, COEP-report-only: require-corp.
        embedder_policy.value = CrossOriginEmbedderPolicyValue::kRequireCorp;
        embedder_policy.report_only_value = CrossOriginEmbedderPolicyValue::kRequireCorp;
        assert_eq!(
            case.with_coep_require_corp,
            navigation_blocked(
                &final_url,
                &original_url,
                case,
                RequestDestination::kEmpty,
                &embedder_policy,
                &reporter
            )
        );
        if should_be_blocked_due_to_coep {
            assert_eq!(
                vec![
                    (ref_url.clone(), RequestDestination::kEmpty, true),
                    (ref_url.clone(), RequestDestination::kEmpty, false)
                ],
                *reporter.reports.borrow()
            );
        } else {
            assert!(reporter.reports.borrow().is_empty());
        }
        reporter.reports.borrow_mut().clear();

        // COEP: credentialless, COEP-report-only: require-corp (carried over).
        embedder_policy.value = CrossOriginEmbedderPolicyValue::kCredentialless;
        assert_eq!(
            case.with_coep_credentialless,
            navigation_blocked(
                &final_url,
                &original_url,
                case,
                RequestDestination::kImage,
                &embedder_policy,
                &reporter
            )
        );
        if should_be_blocked_due_to_credentialless {
            assert_eq!(
                vec![
                    (ref_url.clone(), RequestDestination::kImage, true),
                    (ref_url.clone(), RequestDestination::kImage, false)
                ],
                *reporter.reports.borrow()
            );
        } else {
            assert!(reporter.reports.borrow().is_empty());
        }
        reporter.reports.borrow_mut().clear();

        // COEP: none, COEP-report-only: credentialless.
        embedder_policy.value = CrossOriginEmbedderPolicyValue::kNone;
        embedder_policy.report_only_value = CrossOriginEmbedderPolicyValue::kCredentialless;
        assert_eq!(
            case.with_coep_none,
            navigation_blocked(
                &final_url,
                &original_url,
                case,
                RequestDestination::kScript,
                &embedder_policy,
                &reporter
            )
        );
        if should_be_blocked_due_to_credentialless {
            assert_eq!(
                vec![(ref_url.clone(), RequestDestination::kScript, true)],
                *reporter.reports.borrow()
            );
        } else {
            assert!(reporter.reports.borrow().is_empty());
        }
        reporter.reports.borrow_mut().clear();

        // COEP: credentialless, COEP-report-only: credentialless.
        embedder_policy.value = CrossOriginEmbedderPolicyValue::kCredentialless;
        embedder_policy.report_only_value = CrossOriginEmbedderPolicyValue::kCredentialless;
        assert_eq!(
            case.with_coep_credentialless,
            navigation_blocked(
                &final_url,
                &original_url,
                case,
                RequestDestination::kEmpty,
                &embedder_policy,
                &reporter
            )
        );
        if should_be_blocked_due_to_credentialless {
            assert_eq!(
                vec![
                    (ref_url.clone(), RequestDestination::kEmpty, true),
                    (ref_url.clone(), RequestDestination::kEmpty, false)
                ],
                *reporter.reports.borrow()
            );
        } else {
            assert!(reporter.reports.borrow().is_empty());
        }
    }
}
