// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `enterprise_search_aggregator_suggestions_service_unittest.cc`: all
//! three `TEST_F`.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_base::time::TestClock;
use chromium_base::value::{Dict, Value};
use chromium_mojom::services::network::public::mojom::fetch_api::RedirectMode;
use components_omnibox_s2::omnibox_feature_configs::{
    ScopedConfigForTesting, SearchAggregatorProvider,
};
use components_safe_browsing_s4::variations_http_headers::CLIENT_DATA_HEADER;
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use net_cookies_s2::site_for_cookies::SiteForCookies;
use services_network_s6::resource_request::ResourceRequest;
use services_network_s7::simple_url_loader::SimpleURLLoader;
use url_parse_s1::Url;
use url_s2::gurl::GURL;

use super::test_fakes::{install_environment, FakeIdentity, FakeNetwork, FakeVariations};
use super::{
    CompletionCallback, CreationCallback, EnterpriseSearchAggregatorSuggestionsService,
    StartCallback,
};

/// The response of the fake endpoint. It is the `mock_response` of the C++ test.
const MOCK_RESPONSE: &str = r#"{"querySuggestions" : [ {
   "suggestion" : "sundar pichai",
   "dataStore" : [ "projects1", "dataStore1", "project2", "dataStore2" ]
   } ],
   "peopleSuggestions" : [ {
       "document" : {
       "name" : "",
       "derivedStructData" : {
           "displayPhoto" : {
           "url" : "example.com"
           },
           "name" : {
           "family_name_lower" : "doe",
           "familyName" : "Doe",
           "userName" : "janedoe@example.com",
           "givenName" : "Doe",
           "display_name_lower" : "jane doe",
           "displayName" : "Jane Doe",
           "given_name_lower" : "jane"
           },
           "emails" : [ {"type" : "primary", "value" : "janedoe@example.com"} ]
       }
       },
       "dataStore" : ""
   } ] }"#;

/// The fixture of the C++ `EnterpriseSearchAggregatorSuggestionsServiceTest`.
type StartRecords = Vec<(i32, String, SimpleURLLoader)>;
/// The request index and the response body of each completion.
type CompletionRecords = Vec<(i32, Option<Vec<u8>>)>;

/// The fixture of the C++ `EnterpriseSearchAggregatorSuggestionsServiceTest`.
struct Fixture {
    queue: TaskQueue,
    network: FakeNetwork,
    service: EnterpriseSearchAggregatorSuggestionsService<FakeIdentity>,
    /// The loaders that the start callback received. They stop when dropped.
    starts: Rc<RefCell<StartRecords>>,
    completions: Rc<RefCell<CompletionRecords>>,
    _config: ScopedConfigForTesting<SearchAggregatorProvider>,
}

impl Fixture {
    /// `SetUpPrimaryAccount` and the constructor of the fixture. The primary
    /// account is `foo@gmail.com`, and it issues an access token on each
    /// request.
    fn new() -> Self {
        let queue = TaskQueue::default();
        let network = FakeNetwork::default();
        install_environment(&queue, &network);

        let identity = Rc::new(FakeIdentity {
            queue: queue.clone(),
            primary_account: CoreAccountId::from_email("foo@gmail.com"),
        });
        let factory: Rc<dyn chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory> =
            Rc::new(Clone::clone(&network));
        let variations: Rc<dyn super::VariationsHeaderEnv> = Rc::new(FakeVariations);
        let clock: Rc<dyn chromium_base::time::Clock> = Rc::new(TestClock::default());
        let service = EnterpriseSearchAggregatorSuggestionsService::new(
            identity,
            Some(factory),
            queue.clone(),
            clock,
            variations,
        );

        let mut config = ScopedConfigForTesting::<SearchAggregatorProvider>::new();
        config.update(|config| config.multiple_requests = false);

        Self {
            queue,
            network,
            service,
            starts: Rc::new(RefCell::new(Vec::new())),
            completions: Rc::new(RefCell::new(Vec::new())),
            _config: config,
        }
    }

    /// `CreateEnterpriseSearchAggregatorSuggestionsRequest` with the callbacks
    /// of the test, which record what they get.
    fn create_request(
        &self,
        query: &str,
        suggest_url: &GURL,
        callback_indexes: Vec<i32>,
        suggestion_types: Vec<Vec<i32>>,
    ) {
        let creation: CreationCallback = Rc::new(|_request: &mut ResourceRequest| {});
        let starts = Rc::clone(&self.starts);
        let start: StartCallback =
            Rc::new(move |index: i32, loader: SimpleURLLoader, body: &str| {
                starts.borrow_mut().push((index, body.to_string(), loader));
            });
        let completions = Rc::clone(&self.completions);
        let complete: CompletionCallback = Rc::new(
            move |_source: &services_network_s7::simple_url_loader::SimpleURLLoaderWeakPtr,
                  index: i32,
                  body: Option<Vec<u8>>| {
                completions.borrow_mut().push((index, body));
            },
        );
        let query: Vec<u16> = query.encode_utf16().collect();
        self.service
            .create_enterprise_search_aggregator_suggestions_request(
                &query,
                suggest_url,
                callback_indexes,
                suggestion_types,
                creation,
                start,
                complete,
            );
    }
}

/// The expected body of a request: the JSON object of the C++ test, built
/// from the same values.
fn expected_body(types: &[i32]) -> Value {
    let mut dict = Dict::new();
    dict.insert("query".to_string(), Value::String("test".to_string()));
    dict.insert(
        "suggestionTypes".to_string(),
        Value::List(types.iter().map(|item| Value::Int(*item)).collect()),
    );
    dict.insert(
        "experimentIds".to_string(),
        Value::List(vec![Value::String("103277467".to_string())]),
    );
    Value::Dict(dict)
}

/// The URL of the request as the fake factory stores it.
fn spec(url: &GURL) -> String {
    String::from_utf8(url.spec().to_vec()).expect("the spec is UTF-8")
}

#[test]
fn validate_keyword_mode_request() {
    let fx = Fixture::new();
    let endpoint = url_parse_s1::gurl("https://fake_url.com");

    fx.create_request("test", &endpoint, vec![0], vec![vec![1, 2, 3, 5]]);
    fx.queue.run_until_idle();
    assert_eq!(fx.starts.borrow().len(), 1);

    // The request is read before the answer, which removes it from the fake.
    let record = fx.network.pending_record(0).expect("one pending request");
    let body = fx.network.pending_body(0).expect("an upload body");
    assert!(fx
        .network
        .simulate_response(&spec(&endpoint), 200, MOCK_RESPONSE.as_bytes()));
    fx.queue.run_until_idle();
    assert_eq!(fx.completions.borrow().len(), 1);
    assert_eq!(fx.completions.borrow()[0].0, 0);

    assert_eq!(record.redirect_mode, RedirectMode::kError);
    assert!(record
        .site_for_cookies
        .is_equivalent(&SiteForCookies::from_url(
            &Url::default(),
            &net_base_s1::registry_controlled_domain::RuleList::new(&[], &[]),
            &endpoint,
        )));

    assert_eq!(record.body_elements, 1);
    let body = String::from_utf8(body).expect("the body is UTF-8");
    assert_eq!(Value::from_json(&body), Some(expected_body(&[1, 2, 3, 5])));
}

#[test]
fn validate_non_keyword_mode_request() {
    let fx = Fixture::new();
    let endpoint = url_parse_s1::gurl("https://fake_url.com");

    fx.create_request("test", &endpoint, vec![0], vec![vec![2, 3, 5]]);
    fx.queue.run_until_idle();
    assert_eq!(fx.starts.borrow().len(), 1);

    let record = fx.network.pending_record(0).expect("one pending request");
    let body = fx.network.pending_body(0).expect("an upload body");
    assert!(fx
        .network
        .simulate_response(&spec(&endpoint), 200, MOCK_RESPONSE.as_bytes()));
    fx.queue.run_until_idle();
    assert_eq!(fx.completions.borrow().len(), 1);

    assert!(record
        .site_for_cookies
        .is_equivalent(&SiteForCookies::from_url(
            &Url::default(),
            &net_base_s1::registry_controlled_domain::RuleList::new(&[], &[]),
            &endpoint,
        )));

    assert_eq!(record.body_elements, 1);
    let body = String::from_utf8(body).expect("the body is UTF-8");
    assert_eq!(Value::from_json(&body), Some(expected_body(&[2, 3, 5])));
}

#[test]
fn strip_client_data_header_on_non_google_redirect() {
    let fx = Fixture::new();
    let endpoint = url_parse_s1::gurl("https://discoveryengine.googleapis.com/v1/suggest");

    fx.create_request("test", &endpoint, vec![0], vec![vec![1, 2, 3, 5]]);
    fx.queue.run_until_idle();
    assert_eq!(fx.starts.borrow().len(), 1);
    assert_eq!(fx.network.num_pending(), 1);

    let record = fx.network.pending_record(0).expect("one pending request");
    assert!(record.has_variations_header);

    let redirect_target = url_parse_s1::gurl("https://example.com/");
    assert!(fx
        .network
        .simulate_redirect(&spec(&endpoint), &redirect_target));
    fx.queue.run_until_idle();

    let follows = fx.network.pending_follows(0).expect("one pending request");
    assert_eq!(follows.len(), 1);
    assert!(follows[0].contains(&CLIENT_DATA_HEADER.to_string()));
}
