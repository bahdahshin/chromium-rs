// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/url_request/url_request_netlog_params.h` and
//! `net/url_request/url_request_netlog_params.cc`.
//!
//! The parameters of the `URL_REQUEST_CONSTRUCTOR` and `URL_REQUEST_START_JOB`
//! net log events.
//!
//! A `base::Value` string is UTF-8 in Chromium. A URL spec is ASCII or UTF-8.
//! The bytes of a spec that is not UTF-8 are replaced with U+FFFD here, since a
//! [`Value`] holds text.

use chromium_base::value::{Dict, Value};
use net_base_s2::request_priority::{request_priority_to_string, RequestPriority};
use net_base_s4::isolation_info::{IsolationInfo, RequestType};
use net_cookies_s2::site_for_cookies::SiteForCookies;
use net_log_s1::net_log_capture_mode::{sanitize_url_for_net_log, NetLogCaptureMode};
use net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag;
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;
use url_s3::origin::Origin;

/// The text of `bytes`, with bytes that are not UTF-8 replaced.
fn lossy_text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// `NetLogURLRequestConstructorParams`: the URL, priority and traffic
/// annotation of a request.
pub fn net_log_url_request_constructor_params<D: UrlFunctions>(
    deps: &D,
    url: &GURL,
    priority: RequestPriority,
    traffic_annotation: NetworkTrafficAnnotationTag,
    capture_mode: NetLogCaptureMode,
) -> Dict {
    let mut dict = Dict::new();
    dict.insert(
        "url".to_string(),
        Value::String(lossy_text(&sanitize_url_for_net_log(
            deps,
            url,
            capture_mode,
        ))),
    );
    dict.insert(
        "priority".to_string(),
        Value::String(request_priority_to_string(priority).to_string()),
    );
    dict.insert(
        "traffic_annotation".to_string(),
        Value::Int(traffic_annotation.unique_id_hash_code),
    );
    dict
}

/// `NetLogURLRequestStartParams`: the URL, method, flags, isolation and
/// initiator of a request that starts. `upload_id` is written only when it is
/// not negative.
#[allow(clippy::too_many_arguments)]
pub fn net_log_url_request_start_params<D: UrlFunctions>(
    deps: &D,
    url: &GURL,
    method: &str,
    load_flags: i32,
    isolation_info: &IsolationInfo,
    site_for_cookies: &SiteForCookies,
    initiator: Option<&Origin>,
    upload_id: i64,
    capture_mode: NetLogCaptureMode,
) -> Dict {
    let mut dict = Dict::new();
    dict.insert(
        "url".to_string(),
        Value::String(lossy_text(&sanitize_url_for_net_log(
            deps,
            url,
            capture_mode,
        ))),
    );
    dict.insert("method".to_string(), Value::String(method.to_string()));
    dict.insert("load_flags".to_string(), Value::Int(load_flags));
    dict.insert(
        "network_isolation_key".to_string(),
        Value::String(isolation_info.network_isolation_key().to_debug_string()),
    );
    let request_type = match isolation_info.request_type() {
        RequestType::MainFrame => "main frame",
        RequestType::SubFrame => "subframe",
        RequestType::Other => "other",
    };
    dict.insert(
        "request_type".to_string(),
        Value::String(request_type.to_string()),
    );
    dict.insert(
        "site_for_cookies".to_string(),
        Value::String(site_for_cookies.to_debug_string()),
    );
    let initiator = match initiator {
        Some(origin) => lossy_text(&origin.serialize()),
        None => "not an origin".to_string(),
    };
    dict.insert("initiator".to_string(), Value::String(initiator));
    if upload_id > -1 {
        dict.insert(
            "upload_id".to_string(),
            Value::String(upload_id.to_string()),
        );
    }
    dict
}
