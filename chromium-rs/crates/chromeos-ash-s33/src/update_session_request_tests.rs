// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/session_api/update_session_request_unittest.cc`.
//!
//! The C++ tests send the request to an embedded HTTP server. Here the server
//! is the fake of [`crate::test_support`].

#![allow(clippy::expect_used)]

use std::cell::RefCell;
use std::rc::Rc;

use chromeos_ash_s30::url_template::replace_string_placeholders;
use chromium_base::feature::FeatureList;
use chromium_base::time::TimeDelta;
use chromium_base::value::Value;
use chromium_proto::chromeos::ash::components::boca::proto::bundle::{
    Bundle, ContentConfig, ContentConfig_ContentOneof, LockedNavigationOptions,
    LockedNavigationOptions_NavigationType, UrlType,
};
use chromium_proto::chromeos::ash::components::boca::proto::roster::UserIdentity;
use chromium_proto::chromeos::ash::components::boca::proto::session::{
    CaptionsConfig, GeminiEnablementState, OnTaskConfig, Session, Session_SessionState,
};
use google_apis_common_s1::api_error_codes::ApiErrorCode;
use google_apis_common_s1::base_requests::AuthenticatedRequestInterface;

use crate::test_support::{new_harness, Harness, RecordedRequest, Responder};
use crate::update_session_request::{UpdateSessionCallback, UpdateSessionRequest};

/// The base URL of the test server of the C++ test.
const TEST_SERVER_URL: &str = "http://127.0.0.1/";
const USER_AGENT: &str = "test-user-agent";
/// The access token of `DummyAuthService`.
const ACCESS_TOKEN: &str = "dummy";
const SESSION_ID: &str = "sessionId";

/// `CreateSuccessfulResponse`.
const SUCCESSFUL_BODY: &str = r#"
     {
    "sessionId": "111",
    "duration": {
        "seconds": 120
    },
    "studentStatuses": {
      "2": {
        "state": "ADDED",
        "geminiEnablementState": "GEMINI_ENABLEMENT_STATE_DISABLED"
      },
      "3": {
        "state": "ACTIVE",
        "geminiEnablementState": "GEMINI_ENABLEMENT_STATE_ENABLED"
      }
    },
    "roster": {
        "studentGroups": [
          {
            "students": [
              {"gaiaId": "2"},
              {"gaiaId": "3"}
            ]
          }
        ]
    },
    "sessionState": "ACTIVE",
    "studentGroupConfigs": {
        "main": {
            "captionsConfig": {},
            "onTaskConfig": {
                "activeBundle": {
                    "contentConfigs": []
                }
            }
        }
    },
    "teacher": {
        "gaiaId": "1"
    }
}
       "#;

/// `CreateResponseWithUrlType`.
fn url_type_body(url_type: &str) -> String {
    replace_string_placeholders(
        r#"
          {
            "sessionId": "111",
            "duration": {
              "seconds": 120
            },
            "sessionState": "ACTIVE",
            "studentGroupConfigs": {
              "main": {
                "onTaskConfig": {
                  "activeBundle": {
                    "contentConfigs": [
                      {
                        "title": "gemini",
                        "url": "https://gemini.google.com",
                        "urlType": "$1"
                      }
                    ]
                  }
                }
              }
            },
            "teacher": {
              "gaiaId": "1"
            }
          }
        "#,
        &[url_type],
    )
}

type Sink = Rc<RefCell<Option<Result<Box<Session>, ApiErrorCode>>>>;

fn recording_callback(sink: &Sink) -> UpdateSessionCallback {
    let sink = Rc::clone(sink);
    Box::new(move |result| *sink.borrow_mut() = Some(result))
}

fn teacher() -> UserIdentity {
    UserIdentity {
        gaia_id: "1".to_owned(),
        ..UserIdentity::default()
    }
}

/// `UpdateSessionTest` with the test server, and the session `sessionId`.
fn new_request(harness: &Harness, sink: &Sink) -> UpdateSessionRequest {
    let request = UpdateSessionRequest::new(
        harness.sender.clone(),
        "https://test".to_owned(),
        teacher(),
        SESSION_ID.to_owned(),
        recording_callback(sink),
        FeatureList::default(),
    );
    request.override_url_for_testing(TEST_SERVER_URL.to_owned());
    request
}

/// `StartRequestWithAuthRetry` and the wait for the reply.
fn send(harness: &Harness, request: &UpdateSessionRequest) {
    request.start(
        ACCESS_TOKEN,
        USER_AGENT,
        Rc::new(|_: &dyn AuthenticatedRequestInterface| {}),
    );
    harness.queue.run_until_idle();
}

/// The one request that the server received, checked for its method, its
/// URL and its body.
fn assert_request_received(
    harness: &Harness,
    expected_url: &str,
    expected_body: &str,
) -> RecordedRequest {
    let requests = harness.server.requests();
    assert_eq!(requests.len(), 1, "the server gets one request");
    let request = requests[0].clone();
    assert_eq!("PATCH", request.method);
    assert_eq!(expected_url, request.url);
    assert_eq!(
        Some(b"application/json".to_vec()),
        request.header("Content-Type")
    );
    assert_eq!(Some(expected_body.as_bytes()), request.body.as_deref());
    request
}

fn success_responder() -> Responder {
    Rc::new(|_: &RecordedRequest| (200, SUCCESSFUL_BODY.as_bytes().to_vec()))
}

fn navigation(navigation_type: LockedNavigationOptions_NavigationType) -> LockedNavigationOptions {
    LockedNavigationOptions {
        navigation_type,
        ..LockedNavigationOptions::default()
    }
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
        locked_navigation_options: Some(navigation(navigation_type)),
        ..ContentConfig::default()
    }
}

/// The on-task config of the tests: a locked bundle with the Google page open
/// to navigation and the YouTube page blocked.
fn build_on_task_config() -> OnTaskConfig {
    let bundle = Bundle {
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
    };
    OnTaskConfig {
        active_bundle: Some(bundle),
        ..OnTaskConfig::default()
    }
}

/// `UpdateSessionWithEndSessionInputAndSucceed`.
#[test]
fn update_session_with_end_session_input_and_succeed() {
    let harness = new_harness(success_responder());
    let sink: Sink = Rc::new(RefCell::new(None));
    let request = new_request(&harness, &sink);
    request.set_session_state(Some(Session_SessionState::PAST));

    send(&harness, &request);

    assert_request_received(
        &harness,
        "http://127.0.0.1/v1/teachers/1/sessions/sessionId?updateMask=sessionState",
        r#"{"sessionId":"sessionId","sessionState":3,"teacher":{"gaiaId":"1"}}"#,
    );
    let session = sink
        .borrow_mut()
        .take()
        .expect("the callback ran")
        .expect("the session was updated");
    let statuses = &session.student_statuses;
    let status_2 = statuses.get("2").expect("student 2 has a status");
    assert_eq!(
        GeminiEnablementState::GEMINI_ENABLEMENT_STATE_DISABLED,
        status_2.gemini_enablement_state
    );
    let status_3 = statuses.get("3").expect("student 3 has a status");
    assert_eq!(
        GeminiEnablementState::GEMINI_ENABLEMENT_STATE_ENABLED,
        status_3.gemini_enablement_state
    );
}

/// `UpdateSessionWithExendSessionInputAndSucceed`.
#[test]
fn update_session_with_extend_session_input_and_succeed() {
    let harness = new_harness(success_responder());
    let sink: Sink = Rc::new(RefCell::new(None));
    let request = new_request(&harness, &sink);
    request.set_duration(Some(TimeDelta::from_secs(120)));

    send(&harness, &request);

    assert_request_received(
        &harness,
        "http://127.0.0.1/v1/teachers/1/sessions/sessionId?updateMask=duration",
        r#"{"duration":{"seconds":120},"sessionId":"sessionId","teacher":{"gaiaId":"1"}}"#,
    );
    let result = sink.borrow_mut().take().expect("the callback ran");
    assert!(result.is_ok());
}

/// `UpdateSessionWithUpdateStateAndDurationInputAndSucceed`.
#[test]
fn update_session_with_update_state_and_duration_input_and_succeed() {
    let harness = new_harness(success_responder());
    let sink: Sink = Rc::new(RefCell::new(None));
    let request = new_request(&harness, &sink);
    request.set_session_state(Some(Session_SessionState::PAST));
    request.set_duration(Some(TimeDelta::from_secs(60)));

    send(&harness, &request);

    assert_request_received(
        &harness,
        "http://127.0.0.1/v1/teachers/1/sessions/sessionId?updateMask=sessionState,duration",
        r#"{"duration":{"seconds":60},"sessionId":"sessionId","sessionState":3,"teacher":{"gaiaId":"1"}}"#,
    );
    let result = sink.borrow_mut().take().expect("the callback ran");
    assert!(result.is_ok());
}

/// `UpdateSessionWithUpdateSessionConfigAndSucceed`.
#[test]
fn update_session_with_update_session_config_and_succeed() {
    let harness = new_harness(success_responder());
    let sink: Sink = Rc::new(RefCell::new(None));
    let request = new_request(&harness, &sink);
    request.set_on_task_config(Some(build_on_task_config()));
    request.set_captions_config(Some(CaptionsConfig {
        captions_enabled: true,
        translations_enabled: true,
        ..CaptionsConfig::default()
    }));

    send(&harness, &request);

    let expected_content = r#"{"sessionId":"sessionId","studentGroupConfigs":{"accessCode":{"captionsConfig":{"captionsEnabled":true,"translationsEnabled":true},"onTaskConfig":{"activeBundle":{"contentConfigs":[{"faviconUrl":"data:image/123","lockedNavigationOptions":{"navigationType":1},"title":"google","url":"https://google.com"},{"faviconUrl":"data:image/123","lockedNavigationOptions":{"navigationType":2},"title":"youtube","url":"https://youtube.com"}],"lockToAppHome":false,"locked":true}}},"main":{"captionsConfig":{"captionsEnabled":true,"translationsEnabled":true},"onTaskConfig":{"activeBundle":{"contentConfigs":[{"faviconUrl":"data:image/123","lockedNavigationOptions":{"navigationType":1},"title":"google","url":"https://google.com"},{"faviconUrl":"data:image/123","lockedNavigationOptions":{"navigationType":2},"title":"youtube","url":"https://youtube.com"}],"lockToAppHome":false,"locked":true}}}},"teacher":{"gaiaId":"1"}}"#;
    assert_request_received(
        &harness,
        "http://127.0.0.1/v1/teachers/1/sessions/sessionId?updateMask=studentGroupConfigs",
        expected_content,
    );
    let result = sink.borrow_mut().take().expect("the callback ran");
    assert!(result.is_ok());
}

/// `UpdateSessionWithDurationAndFail`.
#[test]
fn update_session_with_duration_and_fail() {
    let harness = new_harness(Rc::new(|_: &RecordedRequest| (500, Vec::new())));
    let sink: Sink = Rc::new(RefCell::new(None));
    let request = new_request(&harness, &sink);
    request.set_duration(Some(TimeDelta::from_secs(60)));

    send(&harness, &request);

    assert_request_received(
        &harness,
        "http://127.0.0.1/v1/teachers/1/sessions/sessionId?updateMask=duration",
        r#"{"duration":{"seconds":60},"sessionId":"sessionId","teacher":{"gaiaId":"1"}}"#,
    );
    let result = sink.borrow_mut().take().expect("the callback ran");
    assert_eq!(
        Err(ApiErrorCode::HTTP_INTERNAL_SERVER_ERROR),
        result.map(|_| ())
    );
}

/// `UpdateSessionUrlTypeTest`: the URL type of the second content config is
/// sent, and the reply's URL type is read back.
fn check_url_type(url_type: UrlType, url_type_str: &str) {
    let body = url_type_body(url_type_str);
    let harness = new_harness(Rc::new(move |_: &RecordedRequest| {
        (200, body.clone().into_bytes())
    }));
    let sink: Sink = Rc::new(RefCell::new(None));
    let request = new_request(&harness, &sink);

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
    request.set_on_task_config(Some(on_task_config));

    send(&harness, &request);

    let requests = harness.server.requests();
    assert_eq!(requests.len(), 1);
    let sent = Value::from_json(
        std::str::from_utf8(requests[0].body.as_deref().unwrap_or_default())
            .expect("the body is UTF-8"),
    )
    .expect("the body is JSON");
    let content_configs = sent
        .find_path("studentGroupConfigs.main.onTaskConfig.activeBundle.contentConfigs")
        .and_then(Value::as_list)
        .expect("the content configs are sent");
    assert_eq!(content_configs.len(), 2);
    let url_type_val = content_configs[1]
        .as_dict()
        .and_then(|dict| dict.get("urlType"))
        .and_then(Value::as_int);
    assert_eq!(url_type_val, Some(url_type.0));

    let result = sink.borrow_mut().take().expect("the callback ran");
    let session = result.expect("the session was updated");
    let main = session
        .student_group_configs
        .get("main")
        .expect("the main group is in the reply");
    let configs = &main
        .on_task_config
        .as_ref()
        .expect("the reply has an on-task config")
        .active_bundle()
        .content_configs;
    assert_eq!(configs.len(), 1);
    assert_eq!("gemini", configs[0].title);
    assert_eq!("https://gemini.google.com", configs[0].url());
    assert_eq!(url_type, configs[0].url_type);
}

#[test]
fn update_session_with_url_type_gemini_regular_and_succeed() {
    check_url_type(UrlType::URL_TYPE_GEMINI_REGULAR, "URL_TYPE_GEMINI_REGULAR");
}

#[test]
fn update_session_with_url_type_gemini_guided_learning_and_succeed() {
    check_url_type(
        UrlType::URL_TYPE_GEMINI_GUIDED_LEARNING,
        "URL_TYPE_GEMINI_GUIDED_LEARNING",
    );
}
