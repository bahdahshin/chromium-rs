// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `help_content_provider.rs`, the port of
//! `help_content_provider_unittest.cc`.

use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_base::value::{JsonOptions, Value};
use chromium_mojom::bindings::{self, Remote};
use net_base_s2::net_error_list::{ERR_FAILED, OK};

use crate::help_content_provider::{
    convert_search_request_to_json, populate_search_response, to_help_content_type, AppLocale,
    GetHelpContentsCallback, HelpContentEnvironment, HelpContentProvider,
    HelpContentProviderInterface, HelpContentType, SearchRequest, SearchResponse,
};
use crate::simple_url_loader::{
    LoadResult, LoaderOptions, ResourceRequest, SimpleUrlLoaderFactory,
};

/// `base::i18n::GetKnownLanguageTag`: the tag and its language subtag.
struct Locale {
    tag: &'static str,
    language: &'static str,
}

impl AppLocale for Locale {
    fn tag_string(&self) -> &str {
        self.tag
    }
    fn language_subtag(&self) -> &str {
        self.language
    }
}

/// `GetKnownLanguageTag("en")`.
fn known_locale(tag: &'static str) -> Locale {
    let language = match tag.find('-') {
        Some(pos) => &tag[..pos],
        None => tag,
    };
    Locale { tag, language }
}

/// The API key of the tests.
struct TestKey;

impl HelpContentEnvironment for TestKey {
    fn api_key(&self) -> String {
        "test-api-key".to_string()
    }
}

/// The canned search responses, as `network::TestURLLoaderFactory` gives them.
/// A request for another URL gets a net error, and the call is recorded so
/// that the test can check the URL.
struct FakeLoaderFactory {
    expected_url: String,
    body: Vec<u8>,
    response_code: i32,
    requests: RefCell<Vec<(ResourceRequest, LoaderOptions)>>,
}

impl SimpleUrlLoaderFactory for FakeLoaderFactory {
    fn download_to_string(
        &self,
        request: ResourceRequest,
        options: LoaderOptions,
        on_complete: Box<dyn FnOnce(LoadResult)>,
    ) -> Box<dyn Any> {
        let matches = request.url.spec() == self.expected_url.as_bytes();
        self.requests.borrow_mut().push((request, options));
        let result = if matches {
            LoadResult {
                response_body: Some(self.body.clone()),
                response_code: Some(self.response_code),
                net_error: OK,
            }
        } else {
            LoadResult {
                response_body: None,
                response_code: None,
                net_error: ERR_FAILED,
            }
        };
        on_complete(result);
        Box::new(())
    }
}

const FAKE_RESPONSE: &str = r#"{"resource": [
    {
      "language": "en-US",
      "url": "/chromebook/fake1?hl=en-gb",
      "title": "fake-title-1",
      "resultType": "CT_ANSWER"
    },
    {
      "language": "zh-Hans",
      "resultType": "CT_ANSWER",
      "title": "将Chromecast 与Chromebook 搭配使用",
      "url": "/chromebook/answer/3289520?hl=zh-Hans"
    },
    {
      "language": "en-gb",
      "url": "https://support.google.com/chromebook/fake2?hl=en-gb",
      "title": "fake-title-2",
      "resultType": "CT_SUPPORT_FORUM_THREAD"
    }
  ],
  "totalResults": "2000000"}"#;

/// `PopulateSearchResponseHelper`: parses the JSON and populates the response
/// when the parse succeeds.
fn populate_search_response_helper(json: &str, search_response: &mut SearchResponse) {
    if let Some(search_result) = Value::from_json_with(json, JsonOptions::CHROMIUM_EXTENSIONS) {
        populate_search_response(
            &known_locale("en-GB"),
            false,
            5,
            &search_result,
            search_response,
        );
    }
}

/// The test URL of the search request.
fn get_api_url() -> String {
    "https://scone-pa.clients6.google.com/v1/search/list?key=test-api-key".to_string()
}

/// The fixture: a provider bound to a pipe, with a fake network.
struct Fixture {
    queue: TaskQueue,
    factory: Rc<FakeLoaderFactory>,
    provider: HelpContentProvider,
    remote: Option<Remote<dyn HelpContentProviderInterface>>,
}

impl Fixture {
    fn new(body: &str, response_code: i32, is_child_account: bool) -> Self {
        let queue = TaskQueue::default();
        let factory = Rc::new(FakeLoaderFactory {
            expected_url: get_api_url(),
            body: body.as_bytes().to_vec(),
            response_code,
            requests: RefCell::new(Vec::new()),
        });
        let provider = HelpContentProvider::new(
            Box::new(known_locale("en")),
            is_child_account,
            factory.clone(),
            Rc::new(TestKey),
        );
        let mut fixture = Self {
            queue,
            factory,
            provider,
            remote: None,
        };
        fixture.initialize_provider();
        fixture
    }

    /// `InitializeProvider`: binds the provider's receiver to a new pipe.
    fn initialize_provider(&mut self) {
        let (pending_remote, pending_receiver) =
            bindings::pipe::<dyn HelpContentProviderInterface>(&self.queue);
        self.provider.bind_interface(pending_receiver);
        self.remote = Some(pending_remote.bind());
    }

    /// `GetHelpContentsAndWait`: calls through the remote, then runs the
    /// queue until the response has arrived.
    fn get_help_contents_and_wait(&self, request: SearchRequest) -> SearchResponse {
        let slot: Rc<RefCell<Option<SearchResponse>>> = Rc::new(RefCell::new(None));
        let slot_for_callback = slot.clone();
        let callback: GetHelpContentsCallback = Box::new(move |response| {
            *slot_for_callback.borrow_mut() = Some(response);
        });
        let remote = self.remote.as_ref().expect("the remote is bound");
        remote.call(move |provider| provider.get_help_contents(request, callback));
        self.queue.run_until_idle();
        let response = slot.borrow_mut().take();
        response.expect("the response arrived")
    }
}

#[test]
fn convert_to_help_content_type() {
    assert_eq!(to_help_content_type("CT_ANSWER"), HelpContentType::Article);

    assert_eq!(
        to_help_content_type("CT_FORUM_CONTENT"),
        HelpContentType::Forum
    );
    assert_eq!(
        to_help_content_type(" CT_SUPPORT_FORUM_NEW_THREAD"),
        HelpContentType::Forum
    );
    assert_eq!(
        to_help_content_type("CT_SUPPORT_FORUM_THREAD"),
        HelpContentType::Forum
    );

    assert_eq!(to_help_content_type(""), HelpContentType::Unknown);
    assert_eq!(to_help_content_type("CT_BLOB"), HelpContentType::Unknown);
}

#[test]
fn convert_search_request_to_json_test() {
    let request = SearchRequest::new("how do", 10);
    assert_eq!(
        convert_search_request_to_json(&known_locale("zh"), false, &request),
        r#"{"helpcenter":"chromeos","language":"zh","max_results":"20","query":"how do"}"#
    );
}

#[test]
fn convert_search_request_to_json_with_child_account() {
    let request = SearchRequest::new("how do", 10);
    assert_eq!(
        convert_search_request_to_json(&known_locale("zh"), true, &request),
        r#"{"helpcenter":"chromeos","language":"zh","max_results":"30","query":"how do"}"#
    );
}

#[test]
fn populate_search_response_empty() {
    let mut response = SearchResponse::default();
    populate_search_response_helper("", &mut response);
    assert_eq!(response.results.len(), 0);
    assert_eq!(response.total_results, 0);
}

#[test]
fn populate_search_response_zero_match() {
    let mut response = SearchResponse::default();
    populate_search_response_helper(r#"{totalResults": "0"}"#, &mut response);
    assert_eq!(response.results.len(), 0);
    assert_eq!(response.total_results, 0);
}

#[test]
fn populate_search_response_two_match() {
    let mut response = SearchResponse::default();
    populate_search_response_helper(FAKE_RESPONSE, &mut response);
    assert_eq!(response.results.len(), 2);
    assert_eq!(response.total_results, 2_000_000);

    let first = &response.results[0];
    assert_eq!(
        first.title,
        "fake-title-1".encode_utf16().collect::<Vec<u16>>()
    );
    assert_eq!(
        first.url.spec(),
        b"https://support.google.com/chromebook/fake1?hl=en-gb"
    );
    assert_eq!(first.content_type, HelpContentType::Article);

    let second = &response.results[1];
    assert_eq!(
        second.title,
        "fake-title-2".encode_utf16().collect::<Vec<u16>>()
    );
    assert_eq!(
        second.url.spec(),
        b"https://support.google.com/chromebook/fake2?hl=en-gb"
    );
    assert_eq!(second.content_type, HelpContentType::Forum);
}

#[test]
fn response_successful() {
    let fixture = Fixture::new(FAKE_RESPONSE, 200, false);
    let response = fixture.get_help_contents_and_wait(SearchRequest::new("how do I login", 2));
    assert_eq!(response.results.len(), 2);
    assert_eq!(response.total_results, 2_000_000);

    // The request went to the API URL, as a POST with the JSON body.
    let requests = fixture.factory.requests.borrow();
    assert_eq!(requests.len(), 1);
    let (request, options) = &requests[0];
    assert_eq!(request.method, "POST");
    assert_eq!(request.url.spec(), get_api_url().as_bytes());
    let upload = options.upload.as_ref().expect("the body is attached");
    assert_eq!(
        upload.data,
        br#"{"helpcenter":"chromeos","language":"en","max_results":"12","query":"how do I login"}"#
    );
}

#[test]
fn response_successful_with_child_account() {
    let fixture = Fixture::new(FAKE_RESPONSE, 200, true);
    let response = fixture.get_help_contents_and_wait(SearchRequest::new("how do I login", 2));
    assert_eq!(response.results.len(), 1);
    let first = &response.results[0];
    assert_eq!(first.content_type, HelpContentType::Article);
    assert_eq!(response.total_results, 2_000_000);
}

#[test]
fn network_error() {
    let fixture = Fixture::new(FAKE_RESPONSE, 500, false);
    let response = fixture.get_help_contents_and_wait(SearchRequest::new("how do I login", 2));
    assert_eq!(response.results.len(), 0);
    assert_eq!(response.total_results, 0);
}

#[test]
fn reset_receiver_on_bind_interface() {
    // A second instance binds again. The receiver must be reset before the new
    // one is bound.
    let mut fixture = Fixture::new(FAKE_RESPONSE, 200, false);
    assert!(fixture.provider.has_receiver());
    fixture.remote = None;
    fixture.initialize_provider();
    fixture.queue.run_until_idle();
    assert!(fixture.provider.has_receiver());
    assert!(fixture
        .remote
        .as_ref()
        .is_some_and(|remote| remote.is_connected()));
}
