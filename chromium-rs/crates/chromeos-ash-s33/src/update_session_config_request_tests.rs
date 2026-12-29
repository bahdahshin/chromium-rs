// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/session_api/update_session_config_request_unittest.cc`.
//!
//! The C++ tests send the request to an embedded HTTP server, and compare the
//! parsed JSON of the body. Here the server is the fake of
//! [`crate::test_support`].

#![allow(clippy::expect_used)]

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::value::Value;
use chromium_proto::chromeos::ash::components::boca::proto::bundle::{
    Bundle, ContentConfig, ContentConfig_ContentOneof, LockedNavigationOptions,
    LockedNavigationOptions_NavigationType, UrlType,
};
use chromium_proto::chromeos::ash::components::boca::proto::roster::UserIdentity;
use chromium_proto::chromeos::ash::components::boca::proto::session::{
    CaptionsConfig, OnTaskConfig,
};
use google_apis_common_s1::api_error_codes::ApiErrorCode;
use google_apis_common_s1::base_requests::AuthenticatedRequestInterface;

use crate::test_support::{new_harness, Harness, RecordedRequest, Responder};
use crate::update_session_config_request::{
    UpdateSessionConfigCallback, UpdateSessionConfigRequest,
};

/// The base URL of the test server of the C++ test.
const TEST_SERVER_URL: &str = "http://127.0.0.1/";
const USER_AGENT: &str = "test-user-agent";
/// The access token of `DummyAuthService`.
const ACCESS_TOKEN: &str = "dummy";
const SESSION_ID: &str = "sessionId";

type Sink = Rc<RefCell<Option<Result<bool, ApiErrorCode>>>>;

fn recording_callback(sink: &Sink) -> UpdateSessionConfigCallback {
    let sink = Rc::clone(sink);
    Box::new(move |result| *sink.borrow_mut() = Some(result))
}

/// `UpdateSessionConfigTest::CreateRequest`: the teacher `1`, the session
/// `sessionId`, and the test server.
fn create_request(harness: &Harness, sink: &Sink) -> UpdateSessionConfigRequest {
    let teacher = UserIdentity {
        gaia_id: "1".to_owned(),
        ..UserIdentity::default()
    };
    let request = UpdateSessionConfigRequest::new(
        harness.sender.clone(),
        "https://test".to_owned(),
        teacher,
        SESSION_ID.to_owned(),
        recording_callback(sink),
    );
    request.override_url_for_testing(TEST_SERVER_URL.to_owned());
    request
}

/// `StartRequestWithAuthRetry` and the wait for the reply.
fn send(harness: &Harness, request: &UpdateSessionConfigRequest) {
    request.start(
        ACCESS_TOKEN,
        USER_AGENT,
        Rc::new(|_: &dyn AuthenticatedRequestInterface| {}),
    );
    harness.queue.run_until_idle();
}

/// The one request that the server received. Its method, its URL and its
/// Content-Type are checked, and the body is returned.
fn assert_request_received(harness: &Harness, expected_url: &str) -> RecordedRequest {
    let requests = harness.server.requests();
    assert_eq!(requests.len(), 1, "the server gets one request");
    let request = requests[0].clone();
    assert_eq!("PATCH", request.method);
    assert_eq!(expected_url, request.url);
    assert_eq!(
        Some(b"application/json".to_vec()),
        request.header("Content-Type")
    );
    request
}

/// The body that the server received, as JSON.
fn received_json(request: &RecordedRequest) -> Option<Value> {
    let body = request.body.as_deref()?;
    Value::from_json(std::str::from_utf8(body).ok()?)
}

/// The JSON of an expected body in the C++ test.
fn expected_json(text: &str) -> Option<Value> {
    Value::from_json(text)
}

fn success_responder() -> Responder {
    Rc::new(|_: &RecordedRequest| (200, Vec::new()))
}

fn content_config(
    title: &str,
    url: &str,
    navigation_type: LockedNavigationOptions_NavigationType,
) -> ContentConfig {
    ContentConfig {
        title: title.to_owned(),
        content: Some(ContentConfig_ContentOneof::Url(url.to_owned())),
        favicon_url: "data:image/123".to_owned(),
        locked_navigation_options: Some(LockedNavigationOptions {
            navigation_type,
            ..LockedNavigationOptions::default()
        }),
        ..ContentConfig::default()
    }
}

/// The on-task config of the tests: a locked bundle with the Google page open
/// to navigation and the YouTube page blocked.
fn build_on_task_config() -> OnTaskConfig {
    OnTaskConfig {
        active_bundle: Some(Bundle {
            content_configs: vec![
                content_config(
                    "google",
                    "https://google.com",
                    LockedNavigationOptions_NavigationType::OPEN_NAVIGATION,
                ),
                content_config(
                    "youtube",
                    "https://youtube.com",
                    LockedNavigationOptions_NavigationType::BLOCK_NAVIGATION,
                ),
            ],
            locked: true,
            ..Bundle::default()
        }),
        ..OnTaskConfig::default()
    }
}

fn captions_config() -> CaptionsConfig {
    CaptionsConfig {
        captions_enabled: true,
        translations_enabled: true,
        ..CaptionsConfig::default()
    }
}

/// `UpdateSessionConfigWithBothOnTaskAndCaptionConfigAndSucceed`.
#[test]
fn update_session_config_with_both_on_task_and_caption_config_and_succeed() {
    let harness = new_harness(success_responder());
    let sink: Sink = Rc::new(RefCell::new(None));
    let request = create_request(&harness, &sink);
    request.set_on_task_config(build_on_task_config());
    request.set_captions_config(captions_config());
    request.set_group_ids(vec!["1".to_owned(), "2".to_owned()]);

    send(&harness, &request);

    let received = assert_request_received(
        &harness,
        "http://127.0.0.1/v1/teachers/1/sessions/sessionId:updateConfig",
    );
    let expected = r#"
    {
      "sessionConfig": {
        "captionsConfig": {
          "captionsEnabled": true,
          "translationsEnabled": true
        },
        "onTaskConfig": {
          "activeBundle": {
            "contentConfigs": [
              {
                "faviconUrl": "data:image/123",
                "lockedNavigationOptions": {
                  "navigationType": 1
                },
                "title": "google",
                "url": "https://google.com"
              },
              {
                "faviconUrl": "data:image/123",
                "lockedNavigationOptions": {
                  "navigationType": 2
                },
                "title": "youtube",
                "url": "https://youtube.com"
              }
            ],
            "lockToAppHome": false,
            "locked": true
          }
        }
      },
      "studentGroupIds": [
        "1",
        "2"
      ]
    }
  "#;
    assert_eq!(expected_json(expected), received_json(&received));
    let result = sink.borrow_mut().take().expect("the callback ran");
    assert_eq!(Ok(true), result);
}

/// `UpdateSessionConfigWithOnTaskConfigAndSucceed`.
#[test]
fn update_session_config_with_on_task_config_and_succeed() {
    let harness = new_harness(success_responder());
    let sink: Sink = Rc::new(RefCell::new(None));
    let request = create_request(&harness, &sink);
    request.set_on_task_config(build_on_task_config());
    request.set_group_ids(vec!["1".to_owned(), "2".to_owned()]);

    send(&harness, &request);

    let received = assert_request_received(
        &harness,
        "http://127.0.0.1/v1/teachers/1/sessions/sessionId:updateConfig?updateMask=onTaskConfig",
    );
    let expected = r#"
    {
      "sessionConfig": {
        "onTaskConfig": {
          "activeBundle": {
            "contentConfigs": [
              {
                "faviconUrl": "data:image/123",
                "lockedNavigationOptions": {
                  "navigationType": 1
                },
                "title": "google",
                "url": "https://google.com"
              },
              {
                "faviconUrl": "data:image/123",
                "lockedNavigationOptions": {
                  "navigationType": 2
                },
                "title": "youtube",
                "url": "https://youtube.com"
              }
            ],
            "lockToAppHome": false,
            "locked": true
          }
        }
      },
      "studentGroupIds": [
        "1",
        "2"
      ]
    }
  "#;
    assert_eq!(expected_json(expected), received_json(&received));
    let result = sink.borrow_mut().take().expect("the callback ran");
    assert_eq!(Ok(true), result);
}

/// `UpdateSessionConfigWithCaptionConfigAndSucceed`.
#[test]
fn update_session_config_with_caption_config_and_succeed() {
    let harness = new_harness(success_responder());
    let sink: Sink = Rc::new(RefCell::new(None));
    let request = create_request(&harness, &sink);
    request.set_captions_config(captions_config());
    request.set_group_ids(vec!["1".to_owned(), "2".to_owned()]);

    send(&harness, &request);

    let received = assert_request_received(
        &harness,
        "http://127.0.0.1/v1/teachers/1/sessions/sessionId:updateConfig?updateMask=captionsConfig",
    );
    let expected = r#"
    {
      "sessionConfig": {
        "captionsConfig": {
          "captionsEnabled": true,
          "translationsEnabled": true
        }
      },
      "studentGroupIds": [
        "1",
        "2"
      ]
    }
  "#;
    assert_eq!(expected_json(expected), received_json(&received));
    let result = sink.borrow_mut().take().expect("the callback ran");
    assert_eq!(Ok(true), result);
}

/// `UpdateSessionConfigWithNoConfigFail`. With no config the URL is empty,
/// and the request fails without a reply.
#[test]
fn update_session_config_with_no_config_fail() {
    let harness = new_harness(success_responder());
    let sink: Sink = Rc::new(RefCell::new(None));
    let request = create_request(&harness, &sink);

    send(&harness, &request);

    let result = sink.borrow_mut().take().expect("the callback ran");
    assert!(result.is_err());
}

/// `UpdateSessionConfigUrlTypeTest`: the URL type of the second content
/// config is sent.
fn check_url_type(url_type: UrlType) {
    let harness = new_harness(success_responder());
    let sink: Sink = Rc::new(RefCell::new(None));
    let request = create_request(&harness, &sink);

    let mut on_task_config = build_on_task_config();
    let bundle = on_task_config
        .active_bundle
        .get_or_insert_with(Bundle::default);
    bundle.content_configs[1] = ContentConfig {
        url_type,
        ..content_config(
            "special",
            "https://specialurl.com",
            LockedNavigationOptions_NavigationType::BLOCK_NAVIGATION,
        )
    };
    request.set_on_task_config(on_task_config);
    request.set_group_ids(vec!["1".to_owned(), "2".to_owned()]);

    send(&harness, &request);

    let received = assert_request_received(
        &harness,
        "http://127.0.0.1/v1/teachers/1/sessions/sessionId:updateConfig?updateMask=onTaskConfig",
    );
    let sent = received_json(&received).expect("the body is JSON");
    let content_configs = sent
        .find_path("sessionConfig.onTaskConfig.activeBundle.contentConfigs")
        .and_then(Value::as_list)
        .expect("the content configs are sent");
    assert_eq!(content_configs.len(), 2);
    let url_type_val = content_configs[1]
        .as_dict()
        .and_then(|dict| dict.get("urlType"))
        .and_then(Value::as_int);
    assert_eq!(url_type_val, Some(url_type.0));
    let result = sink.borrow_mut().take().expect("the callback ran");
    assert_eq!(Ok(true), result);
}

#[test]
fn update_session_config_with_url_type_gemini_regular_and_succeed() {
    check_url_type(UrlType::URL_TYPE_GEMINI_REGULAR);
}

#[test]
fn update_session_config_with_url_type_gemini_guided_learning_and_succeed() {
    check_url_type(UrlType::URL_TYPE_GEMINI_GUIDED_LEARNING);
}
