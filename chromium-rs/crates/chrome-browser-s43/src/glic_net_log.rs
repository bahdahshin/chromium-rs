// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/glic/glic_net_log.{h,cc}`.
//!
//! Logs a fake network request to the net log with a Glic traffic annotation,
//! so that chrome://net-export shows the annotation. No request is sent.
//!
//! Differences from the C++:
//! - The net log is the global one (`NetLogWithSource::make_for_global`), as
//!   in the C++ `NetLogWithSource::Make(URL_REQUEST)`.
//! - The URL spec is read as UTF-8 with lossy conversion. The spec is ASCII in
//!   practice.

use chromium_base::value::{Dict, Value};
use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_log_s1::net_log_event_type::NetLogEventType;
use net_log_s1::net_log_source_type::NetLogSourceType;
use net_log_s1::network_traffic_annotation::{
    define_network_traffic_annotation, NetworkTrafficAnnotationTag, StringLiteralToHash,
};
use url_s2::gurl::GURL;

/// The `proto` text of the annotation. It is the text of the C++ annotation,
/// kept for review, and the tag only uses its unique id.
const GLIC_WEB_UI_ANNOTATION_PROTO: &str = r#"

    semantics {
      sender: "Gemini in Chrome"
      description:
        "This request is issued when signed-in user tries to access Gemini in "
        "Chrome after a consent was given before hand to use this feature "
        "(i.e. share page content)."
      trigger:
        "Clicking Gemini button or navigating to chrome://glic. Also, "
        "pre-warming chrome://glic, so it loads faster, would be considered as "
        "a trigger."
      data:
        "As the user interacts with the feature, the user can choose to share "
        "a significant amount of data about a browser tab including its URL, "
        "title, text, a screenshot of the currently visible portion of the web "
        "page, and even the raw data of an embedded PDF. All that data is "
        "going to be used as context to provide better answers to the user's "
        "prompts."
      destination: GOOGLE_OWNED_SERVICE
      legacy_api_url: "https://gemini.google.com/glic"
      internal {
        contacts {
          owners: "//chrome/browser/glic/OWNERS"
        }
      }
      user_data {
        type: ACCESS_TOKEN
        type: SENSITIVE_URL
        type: WEB_CONTENT
        type: IMAGE
        type: FILE_DATA
      }
      last_reviewed: "2025-07-22"
    }
    policy {
      cookies_allowed: YES
      cookies_store: "uses a separate cookie store"
      setting: "This feature cannot be disabled by settings."
      chrome_policy {
        GeminiSettings {
            GeminiSettings: 1
        }
        GenAiDefaultSettings {
          GenAiDefaultSettings: 2
        }
      }
    }"#;

/// `kGlicWebUITrafficAnnotation`.
const GLIC_WEB_UI_TRAFFIC_ANNOTATION: NetworkTrafficAnnotationTag =
    define_network_traffic_annotation(
        StringLiteralToHash::new("glic_web_ui"),
        GLIC_WEB_UI_ANNOTATION_PROTO,
    );

/// `glic::net_log::LogDummyNetworkRequestForTrafficAnnotation`: logs a
/// `REQUEST_ALIVE` event that carries the annotation hash and the URL.
pub fn log_dummy_network_request_for_traffic_annotation(url: &GURL) {
    let net_log = NetLogWithSource::make_for_global(NetLogSourceType::UrlRequest);
    net_log.add_event_with_params(NetLogEventType::RequestAlive, || {
        let mut dict = Dict::new();
        dict.insert("priority".to_string(), Value::String("IDLE".to_string()));
        dict.insert(
            "url".to_string(),
            Value::String(String::from_utf8_lossy(url.spec()).into_owned()),
        );
        dict.insert(
            "traffic_annotation".to_string(),
            Value::Int(GLIC_WEB_UI_TRAFFIC_ANNOTATION.unique_id_hash_code),
        );
        dict.insert("dummy_request".to_string(), Value::Bool(true));
        dict
    });
}
