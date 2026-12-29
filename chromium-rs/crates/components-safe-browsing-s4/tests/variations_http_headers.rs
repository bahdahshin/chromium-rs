// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `variations_http_headers`, from
//! `variations_http_headers_unittest.cc`.
//!
//! This is an integration test, so that it is a process of its own. The URL
//! scheme registry is process-wide and refuses changes once any URL has been
//! parsed, so the internal schemes must be registered before the first parse.
//! Every test calls [`ensure_internal_schemes`] first.

use components_safe_browsing_s4::variations_http_headers::*;

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Once;

use chromium_base::metrics::Histograms;
use url_s2::gurl::GURL;

use chromium_base::command_line::CommandLine;
use chromium_base::feature::FeatureList;
use chromium_base::time::TimeTicks;
use components_regional_capabilities_s1::google_util::GoogleEnv;
use components_regional_capabilities_s1::url_env::UrlEnv;
use components_url_formatter_s1::url_fixer::FixupEnv;
use net_base_s1::registry_controlled_domain::RuleList;
use net_base_s2::network_isolation_partition::NetworkIsolationPartition;
use net_base_s2::request_priority::DEFAULT_PRIORITY;
use net_base_s3::network_handle::INVALID_NETWORK_HANDLE;
use net_base_s4::isolation_info::{IsolationInfo, RequestType};
use net_cookies_s2::site_for_cookies::SiteForCookies;
use net_log_s1::network_traffic_annotation::{
    define_network_traffic_annotation, StringLiteralToHash,
};
use net_url_request_s1::url_request::{URLRequest, URLRequestParams};
use services_network_s6::resource_request::{ResourceRequest, TrustedParams};
use third_party_api::icu::Idna;
use url_parse_s1::{gurl, Url};
use url_s3::origin::Origin;

/// Registers the internal schemes that the C++ test environment registers, once
/// per process and before any URL is parsed.
fn ensure_internal_schemes() {
    static REGISTER: Once = Once::new();
    REGISTER.call_once(|| {
        for scheme in ["chrome", "chrome-search"] {
            url_s2::url_util::add_standard_scheme(
                scheme,
                url_4::scheme_registry::SchemeType::WithHost,
            )
            .expect("the scheme registry is unchanged before the first URL parse");
        }
    });
}

/// The IDNA support of the tests. Hosts here are ASCII.
struct NoIdna;

impl Idna for NoIdna {
    fn to_ascii(&self, _host: &[u16]) -> Option<Vec<u16>> {
        None
    }
}

/// The platform calls that the URL fixer needs. The tests do not use them.
struct NoFixup;

impl FixupEnv for NoFixup {
    fn home_directory(&self) -> Option<String> {
        None
    }

    fn make_absolute_file_path(&self, _base_dir: Option<&str>, _path: &str) -> Option<String> {
        None
    }

    fn path_exists(&self, _path: &str) -> bool {
        false
    }

    fn file_path_to_url(&self, _path: &str) -> Option<String> {
        None
    }

    fn host_has_registry_controlled_domain(&self, _host: &str) -> bool {
        false
    }
}

/// A VariationsIdsProvider with fixed headers.
struct FixedIds {
    headers: Option<VariationsHeaders>,
}

impl VariationsIdsProvider for FixedIds {
    fn get_client_data_headers(&self, _signed_in: bool) -> Option<VariationsHeaders> {
        self.headers.clone()
    }
}

/// The public suffixes of the tests. The Google rules of the tests need `com`,
/// `net`, `ca`, `uk` and `co.uk`.
fn suffixes() -> RuleList {
    RuleList::new(
        &[
            "com",
            "net",
            "org",
            "edu",
            "io",
            "uk",
            "co.uk",
            "ca",
            "lexico.com",
        ],
        &["appspot.com", "googlezip.net"],
    )
}

/// The test fixture: the rules, flags, histograms and IDs for one test.
struct Fixture {
    suffixes: RuleList,
    features: FeatureList,
    command_line: CommandLine,
    fixup: NoFixup,
    histograms: Histograms,
    ids: FixedIds,
    idna: NoIdna,
}

impl Fixture {
    fn new() -> Self {
        Self {
            suffixes: suffixes(),
            features: FeatureList::default(),
            command_line: CommandLine::from_argv(["chrome"]),
            fixup: NoFixup,
            histograms: Histograms::default(),
            ids: FixedIds {
                headers: Some(VariationsHeaders {
                    headers_map: BTreeMap::from([
                        (GoogleWebVisibility::FirstParty, "abc123".to_string()),
                        (GoogleWebVisibility::Any, "xyz456".to_string()),
                    ]),
                }),
            },
            idna: NoIdna,
        }
    }

    /// The environment of the variations header functions, over this fixture.
    fn env(&self) -> VariationsEnv<'_> {
        VariationsEnv {
            google: GoogleEnv {
                url: UrlEnv::new(&self.idna, &self.suffixes),
                features: &self.features,
                command_line: &self.command_line,
                fixup: &self.fixup,
            },
            histograms: &self.histograms,
            ids_provider: &self.ids,
        }
    }
}

/// `CreateResourceRequest`: a request with the given initiator and trusted
/// parameters. An empty initiator URL gives a request without an initiator.
fn create_resource_request(
    request_initiator_url: &str,
    is_outermost_main_frame: bool,
    has_trusted_params: bool,
    isolation_info_top_frame_origin_url: &str,
    isolation_info_frame_origin_url: &str,
    fixture: &Fixture,
) -> ResourceRequest {
    let mut request = ResourceRequest::default();
    if request_initiator_url.is_empty() {
        return request;
    }
    let deps = Url::default();
    request.request_initiator = Some(Origin::create(&deps, &gurl(request_initiator_url)));
    request.is_outermost_main_frame = is_outermost_main_frame;
    if !has_trusted_params {
        return request;
    }
    request.trusted_params = Some(TrustedParams::default());
    if isolation_info_top_frame_origin_url.is_empty() {
        return request;
    }
    let isolation_info = IsolationInfo::create(
        &deps,
        &fixture.suffixes,
        RequestType::Other,
        Origin::create(&deps, &gurl(isolation_info_top_frame_origin_url)),
        Origin::create(&deps, &gurl(isolation_info_frame_origin_url)),
        SiteForCookies::default(),
        None,
        NetworkIsolationPartition::General,
        None,
    );
    if let Some(params) = request.trusted_params.as_mut() {
        params.isolation_info = isolation_info;
    }
    request
}

/// `AppendVariationsHeader(destination, owner, request)`: the wrapper of the C++
/// test, which appends the custom values.
fn append_variations_header_wrapper(
    env: &VariationsEnv<'_>,
    destination: &GURL,
    owner: Owner,
    request: &mut ResourceRequest,
) {
    let headers = VariationsHeaders {
        headers_map: BTreeMap::from([
            (GoogleWebVisibility::FirstParty, "abc123".to_string()),
            (GoogleWebVisibility::Any, "xyz456".to_string()),
        ]),
    };
    append_variations_header_with_custom_value(
        env,
        destination,
        InIncognito::No,
        Some(&headers),
        owner,
        request,
    );
}

#[test]
fn should_append_variations_header_table() {
    ensure_internal_schemes();
    // (url, whether the header is appended).
    let cases: &[(&str, bool)] = &[
        ("http://google.com", false),
        ("https://google.com", true),
        ("http://www.google.com", false),
        ("https://www.google.com", true),
        ("http://m.google.com", false),
        ("https://m.google.com", true),
        ("http://google.ca", false),
        ("https://google.ca", true),
        ("http://google.co.uk", false),
        ("https://google.co.uk", true),
        ("http://google.co.uk:8080/", false),
        ("https://google.co.uk:8080/", true),
        ("http://www.google.co.uk:8080/", false),
        ("https://www.google.co.uk:8080/", true),
        ("https://google", false),
        ("http://youtube.com", false),
        ("https://youtube.com", true),
        ("http://www.youtube.com", false),
        ("https://www.youtube.com", true),
        ("http://www.youtube.ca", false),
        ("https://www.youtube.ca", true),
        ("http://www.youtube.co.uk:8080/", false),
        ("https://www.youtube.co.uk:8080/", true),
        ("https://youtube", false),
        ("https://www.yahoo.com", false),
        ("http://ad.doubleclick.net", false),
        ("https://ad.doubleclick.net", true),
        ("https://a.b.c.doubleclick.net", true),
        ("https://a.b.c.doubleclick.net:8081", true),
        ("http://www.doubleclick.com", false),
        ("https://www.doubleclick.com", true),
        ("https://www.doubleclick.org", false),
        ("http://www.doubleclick.net.com", false),
        ("https://www.doubleclick.net.com", false),
        ("http://ad.googlesyndication.com", false),
        ("https://ad.googlesyndication.com", true),
        ("https://a.b.c.googlesyndication.com", true),
        ("https://a.b.c.googlesyndication.com:8080", true),
        ("http://www.doubleclick.edu", false),
        ("http://www.googlesyndication.com.edu", false),
        ("https://www.googlesyndication.com.com", false),
        ("http://www.googleadservices.com", false),
        ("https://www.googleadservices.com", true),
        ("http://www.googleadservices.com:8080", false),
        ("https://www.googleadservices.com:8080", true),
        ("https://www.internal.googleadservices.com", true),
        ("https://www2.googleadservices.com", true),
        ("https://www.googleadservices.org", false),
        ("https://www.googleadservices.com.co.uk", false),
        ("http://WWW.ANDROID.COM", false),
        ("https://WWW.ANDROID.COM", true),
        ("http://www.android.com", false),
        ("https://www.android.com", true),
        ("http://www.doubleclick.com", false),
        ("https://www.doubleclick.com", true),
        ("http://www.doubleclick.net", false),
        ("https://www.doubleclick.net", true),
        ("http://www.ggpht.com", false),
        ("https://www.ggpht.com", true),
        ("http://www.googleadservices.com", false),
        ("https://www.googleadservices.com", true),
        ("http://www.googleapis.com", false),
        ("https://www.googleapis.com", true),
        ("http://www.googlesyndication.com", false),
        ("https://www.googlesyndication.com", true),
        ("http://www.googleusercontent.com", false),
        ("https://www.googleusercontent.com", true),
        ("http://www.googlevideo.com", false),
        ("https://www.googlevideo.com", true),
        ("http://ssl.gstatic.com", false),
        ("https://ssl.gstatic.com", true),
        ("http://www.gstatic.com", false),
        ("https://www.gstatic.com", true),
        ("http://www.ytimg.com", false),
        ("https://www.ytimg.com", true),
        ("https://wwwytimg.com", false),
        ("https://ytimg.com", false),
        ("https://www.android.org", false),
        ("https://www.doubleclick.org", false),
        ("http://www.doubleclick.net", false),
        ("https://www.doubleclick.net", true),
        ("https://www.ggpht.org", false),
        ("https://www.googleadservices.org", false),
        ("https://www.googleapis.org", false),
        ("https://www.googlesyndication.org", false),
        ("https://www.googleusercontent.org", false),
        ("https://www.googlevideo.org", false),
        ("https://ssl.gstatic.org", false),
        ("https://www.gstatic.org", false),
        ("https://www.ytimg.org", false),
        ("http://a.b.android.com", false),
        ("https://a.b.android.com", true),
        ("http://a.b.doubleclick.com", false),
        ("https://a.b.doubleclick.com", true),
        ("http://a.b.doubleclick.net", false),
        ("https://a.b.doubleclick.net", true),
        ("http://a.b.ggpht.com", false),
        ("https://a.b.ggpht.com", true),
        ("http://a.b.googleadservices.com", false),
        ("https://a.b.googleadservices.com", true),
        ("http://a.b.googleapis.com", false),
        ("https://a.b.googleapis.com", true),
        ("http://a.b.googlesyndication.com", false),
        ("https://a.b.googlesyndication.com", true),
        ("http://a.b.googleusercontent.com", false),
        ("https://a.b.googleusercontent.com", true),
        ("http://a.b.googlevideo.com", false),
        ("https://a.b.googlevideo.com", true),
        ("http://ssl.gstatic.com", false),
        ("https://ssl.gstatic.com", true),
        ("http://a.b.gstatic.com", false),
        ("https://a.b.gstatic.com", true),
        ("http://a.b.ytimg.com", false),
        ("https://a.b.ytimg.com", true),
        ("http://googleweblight.com", false),
        ("https://googleweblight.com", true),
        ("http://wwwgoogleweblight.com", false),
        ("https://www.googleweblight.com", false),
        ("https://a.b.googleweblight.com", false),
        ("http://a.b.litepages.googlezip.net", false),
        ("https://litepages.googlezip.net", false),
        ("https://a.litepages.googlezip.net", true),
        ("https://a.b.litepages.googlezip.net", true),
        ("https://127.0.0.1", false),
        ("http://127.0.0.1", false),
        ("https://127.0.0.1:12345", false),
        ("http://127.0.0.1:12345", false),
    ];
    let fixture = Fixture::new();
    let env = fixture.env();
    for (url, should_append) in cases {
        let url = gurl(url);
        assert_eq!(
            *should_append,
            should_append_variations_header(&env, &url, InIncognito::No),
            "{url:?}"
        );
    }
}

/// `PopulateRequestContextHistogram` cases: the request, the owner, and the
/// expected bucket of the request context histogram.
struct HistogramCase {
    request_initiator_url: &'static str,
    is_outermost_main_frame: bool,
    has_trusted_params: bool,
    isolation_info_top_frame_origin_url: &'static str,
    isolation_info_frame_origin_url: &'static str,
    is_top_level_google_owned: bool,
    bucket: i64,
}

const HISTOGRAM_CASES: &[HistogramCase] = &[
    HistogramCase {
        request_initiator_url: "",
        is_outermost_main_frame: false,
        has_trusted_params: false,
        isolation_info_top_frame_origin_url: "",
        isolation_info_frame_origin_url: "",
        is_top_level_google_owned: false,
        bucket: 0,
    },
    HistogramCase {
        request_initiator_url: "chrome://newtab/",
        is_outermost_main_frame: false,
        has_trusted_params: false,
        isolation_info_top_frame_origin_url: "",
        isolation_info_frame_origin_url: "",
        is_top_level_google_owned: false,
        bucket: 1,
    },
    HistogramCase {
        request_initiator_url: "chrome-search://most-visited/title.html",
        is_outermost_main_frame: false,
        has_trusted_params: false,
        isolation_info_top_frame_origin_url: "",
        isolation_info_frame_origin_url: "",
        is_top_level_google_owned: false,
        bucket: 1,
    },
    HistogramCase {
        request_initiator_url: "https://www.youtube.com/",
        is_outermost_main_frame: true,
        has_trusted_params: false,
        isolation_info_top_frame_origin_url: "",
        isolation_info_frame_origin_url: "",
        is_top_level_google_owned: false,
        bucket: 2,
    },
    HistogramCase {
        request_initiator_url: "https://docs.google.com/",
        is_outermost_main_frame: false,
        has_trusted_params: true,
        isolation_info_top_frame_origin_url: "https://drive.google.com/",
        isolation_info_frame_origin_url: "https://docs.google.com/",
        is_top_level_google_owned: false,
        bucket: 3,
    },
    HistogramCase {
        request_initiator_url: "https://docs.google.com/",
        is_outermost_main_frame: false,
        has_trusted_params: false,
        isolation_info_top_frame_origin_url: "",
        isolation_info_frame_origin_url: "",
        is_top_level_google_owned: true,
        bucket: 3,
    },
    HistogramCase {
        request_initiator_url: "https://www.un.org/",
        is_outermost_main_frame: false,
        has_trusted_params: false,
        isolation_info_top_frame_origin_url: "",
        isolation_info_frame_origin_url: "",
        is_top_level_google_owned: false,
        bucket: 4,
    },
    HistogramCase {
        request_initiator_url: "https://foo.google.com/",
        is_outermost_main_frame: false,
        has_trusted_params: true,
        isolation_info_top_frame_origin_url: "",
        isolation_info_frame_origin_url: "",
        is_top_level_google_owned: false,
        bucket: 6,
    },
    HistogramCase {
        request_initiator_url: "https://foo.gstatic.com/",
        is_outermost_main_frame: false,
        has_trusted_params: true,
        isolation_info_top_frame_origin_url: "https://www.lexico.com/",
        isolation_info_frame_origin_url: "",
        is_top_level_google_owned: false,
        bucket: 7,
    },
    HistogramCase {
        request_initiator_url: "https://foo.gstatic.com/",
        is_outermost_main_frame: false,
        has_trusted_params: false,
        isolation_info_top_frame_origin_url: "",
        isolation_info_frame_origin_url: "",
        is_top_level_google_owned: false,
        bucket: 7,
    },
];

#[test]
fn populate_domain_owner_histogram() {
    ensure_internal_schemes();
    let fixture = Fixture::new();
    let env = fixture.env();
    let destination = gurl("https://fonts.googleapis.com/foo");
    let mut request =
        create_resource_request("https://docs.google.com/", false, false, "", "", &fixture);
    append_variations_header_wrapper(&env, &destination, Owner::UnknownFromRenderer, &mut request);
    append_variations_header_wrapper(&env, &destination, Owner::Unknown, &mut request);
    append_variations_header_wrapper(&env, &destination, Owner::NotGoogle, &mut request);
    append_variations_header_wrapper(&env, &destination, Owner::Google, &mut request);
    assert_eq!(
        fixture.histograms.samples("Variations.Headers.DomainOwner"),
        vec![0, 1, 2, 3]
    );
}

#[test]
fn populate_request_context_histogram() {
    ensure_internal_schemes();
    for case in HISTOGRAM_CASES {
        let fixture = Fixture::new();
        let env = fixture.env();
        let mut request = create_resource_request(
            case.request_initiator_url,
            case.is_outermost_main_frame,
            case.has_trusted_params,
            case.isolation_info_top_frame_origin_url,
            case.isolation_info_frame_origin_url,
            &fixture,
        );
        let owner = if case.is_top_level_google_owned {
            Owner::Google
        } else {
            Owner::NotGoogle
        };
        append_variations_header_wrapper(
            &env,
            &gurl("https://foo.google.com"),
            owner,
            &mut request,
        );
        // The histogram has one sample, for the request context category.
        assert_eq!(
            fixture
                .histograms
                .samples("Variations.Headers.RequestContextCategory"),
            vec![case.bucket],
            "{}",
            case.request_initiator_url
        );
    }
}

#[test]
fn is_first_party_context_isolated_world_origin_is_not_first_party() {
    ensure_internal_schemes();
    let fixture = Fixture::new();
    let env = fixture.env();
    let mut request =
        create_resource_request("https://www.google.com/", true, false, "", "", &fixture);
    assert!(is_first_party_context(&env, Owner::Google, &request));

    let deps = Url::default();
    request.isolated_world_origin = Some(Origin::create(
        &deps,
        &gurl("chrome-extension://abcdefghijklmnop/"),
    ));
    // The C++ test starts its histogram tester here, after the first call.
    let before = fixture
        .histograms
        .samples("Variations.Headers.RequestContextCategory")
        .len();
    assert!(!is_first_party_context(&env, Owner::Google, &request));
    // Bucket 4 is NonGooglePageInitiated, and it is the only new sample.
    assert_eq!(
        fixture
            .histograms
            .samples("Variations.Headers.RequestContextCategory")[before..],
        [4]
    );
}

/// The headers of the custom-value tests: the first-party value and the value
/// for any context.
fn custom_headers() -> VariationsHeaders {
    VariationsHeaders {
        headers_map: BTreeMap::from([
            (GoogleWebVisibility::FirstParty, "abc123".to_string()),
            (GoogleWebVisibility::Any, "xyz456".to_string()),
        ]),
    }
}

/// `CreateURLRequest`: a request to `https://foo.google.com` with the given
/// initiator. An empty initiator leaves the request without one. The isolation
/// info is left empty, which is what the C++ test has when it gives no top frame
/// origin. `URLRequest::set_isolation_info` is not ported, so the C++ cases that
/// set it are not built here.
fn create_url_request(request_initiator_url: &str) -> Rc<RefCell<URLRequest>> {
    let request = URLRequest::new(URLRequestParams {
        url: gurl("https://foo.google.com"),
        priority: DEFAULT_PRIORITY,
        delegate: None,
        traffic_annotation: define_network_traffic_annotation(
            StringLiteralToHash::new("variations_http_headers_test"),
            "Test annotation for the variations header tests.",
        ),
        is_for_websockets: false,
        target_network: INVALID_NETWORK_HANDLE,
        net_log_source: None,
        net_log: None,
        creation_time: TimeTicks::default(),
    });
    if !request_initiator_url.is_empty() {
        request.borrow_mut().set_initiator(Some(Origin::create(
            &Url::default(),
            &gurl(request_initiator_url),
        )));
    }
    request
}

/// The cases of `PopulateRequestContextHistogramURLRequestTest` that do not set
/// the isolation info: the initiator and the expected bucket. The C++ cases with
/// a top frame origin (buckets 3 and 7 with isolation info) need
/// `URLRequest::set_isolation_info`, so they are not here.
const URL_REQUEST_HISTOGRAM_CASES: &[(&str, i64)] = &[
    ("", 0),
    ("chrome://newtab/", 1),
    ("https://www.un.org/", 4),
    ("https://foo.google.com/", 6),
];

#[test]
fn populate_request_context_histogram_url_request() {
    ensure_internal_schemes();
    for (initiator, bucket) in URL_REQUEST_HISTOGRAM_CASES {
        let fixture = Fixture::new();
        let env = fixture.env();
        let request = create_url_request(initiator);
        let headers = custom_headers();
        append_variations_header_with_custom_value_for_url_request(
            &env,
            &gurl("https://foo.google.com"),
            InIncognito::No,
            Some(&headers),
            &mut request.borrow_mut(),
        );
        // The histogram has one sample, for the request context category.
        assert_eq!(
            fixture
                .histograms
                .samples("Variations.Headers.RequestContextCategory"),
            vec![*bucket],
            "{initiator}"
        );
    }
}

#[test]
fn is_first_party_context_for_url_request_cases() {
    ensure_internal_schemes();
    let fixture = Fixture::new();
    let env = fixture.env();
    // Without an initiator the browser made the request, which is first party.
    let browser = create_url_request("");
    assert!(is_first_party_context_for_url_request(
        &env,
        &browser.borrow()
    ));
    // A page that is not Google-associated is not a first-party context.
    let non_google = create_url_request("https://www.un.org/");
    assert!(!is_first_party_context_for_url_request(
        &env,
        &non_google.borrow()
    ));
    assert_eq!(
        fixture
            .histograms
            .samples("Variations.Headers.RequestContextCategory"),
        vec![0, 4]
    );
}

#[test]
fn append_variations_header_for_url_request_sets_the_header() {
    ensure_internal_schemes();
    let fixture = Fixture::new();
    let env = fixture.env();
    let url = gurl("https://foo.google.com/");
    // No initiator, so the request is first party and gets the first-party value.
    let request = create_url_request("");
    let appended = append_variations_header_for_url_request(
        &env,
        &url,
        InIncognito::No,
        SignedIn::No,
        &mut request.borrow_mut(),
    );
    assert!(appended);
    assert_eq!(
        request
            .borrow()
            .extra_request_headers()
            .get_header(CLIENT_DATA_HEADER.as_bytes()),
        Some(b"abc123".to_vec())
    );
}

#[test]
fn append_variations_header_for_url_request_keeps_an_existing_header() {
    ensure_internal_schemes();
    let fixture = Fixture::new();
    let env = fixture.env();
    let url = gurl("https://foo.google.com/");
    let request = create_url_request("");
    request.borrow_mut().set_extra_request_header_by_name(
        CLIENT_DATA_HEADER.as_bytes(),
        b"preset",
        true,
    );
    // The header is already there, so it is not replaced. The call still reports
    // that the header is appended, as the C++ function does.
    let appended = append_variations_header_for_url_request(
        &env,
        &url,
        InIncognito::No,
        SignedIn::No,
        &mut request.borrow_mut(),
    );
    assert!(appended);
    assert_eq!(
        request
            .borrow()
            .extra_request_headers()
            .get_header(CLIENT_DATA_HEADER.as_bytes()),
        Some(b"preset".to_vec())
    );
}

#[test]
fn append_variations_header_for_url_request_skips_incognito() {
    ensure_internal_schemes();
    let fixture = Fixture::new();
    let env = fixture.env();
    let url = gurl("https://foo.google.com/");
    let request = create_url_request("");
    let appended = append_variations_header_for_url_request(
        &env,
        &url,
        InIncognito::Yes,
        SignedIn::No,
        &mut request.borrow_mut(),
    );
    assert!(!appended);
    assert_eq!(
        request
            .borrow()
            .extra_request_headers()
            .get_header(CLIENT_DATA_HEADER.as_bytes()),
        None
    );
}
