// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `consent_kit_url_builder_unittest.cc`.

use super::{get_known_language_tag, ConsentKitUrlBuilder};
use chromium_base::value::Value;
use net_base_s1::url_util::get_value_for_key_in_query;
use url_s2::gurl::GURL;

/// The value of a query key, as text.
fn query_value(url: &GURL, key: &str) -> Option<String> {
    get_value_for_key_in_query(url, key).map(|bytes| String::from_utf8(bytes).expect("utf-8 value"))
}

/// `base::Uuid::ParseLowercase(text).is_valid()`: the 8-4-4-4-12 lowercase form.
fn is_lowercase_uuid(text: &str) -> bool {
    let groups = [8, 4, 4, 4, 12];
    let parts: Vec<&str> = text.split('-').collect();
    parts.len() == groups.len()
        && parts.iter().zip(groups).all(|(part, length)| {
            part.len() == length
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        })
}

/// The `ppc` parameter of `url`, parsed as JSON.
fn parsed_ppc(url: &GURL) -> Vec<Value> {
    let value = query_value(url, "ppc").expect("ppc parameter");
    match Value::from_json(&value).expect("valid JSON") {
        Value::List(list) => list,
        other => panic!("ppc is not a list: {other:?}"),
    }
}

/// The list at `index` of a JSON list.
fn list_at(list: &[Value], index: usize) -> &[Value] {
    match &list[index] {
        Value::List(inner) => inner,
        other => panic!("not a list: {other:?}"),
    }
}

fn int_at(list: &[Value], index: usize) -> i32 {
    match list[index] {
        Value::Int(value) => value,
        ref other => panic!("not an int: {other:?}"),
    }
}

fn str_at(list: &[Value], index: usize) -> &str {
    match &list[index] {
        Value::String(value) => value,
        other => panic!("not a string: {other:?}"),
    }
}

/// The `origin=...` pieces of the query, as `url.query().find(...)` would find.
fn query_contains(url: &GURL, needle: &str) -> bool {
    url.query()
        .windows(needle.len())
        .any(|window| window == needle.as_bytes())
}

#[test]
fn build_minimal_url() {
    let mut builder = ConsentKitUrlBuilder::new();
    builder.set_session_index(1);
    builder.set_locale(get_known_language_tag("fr"));

    let url = builder.build();

    assert!(url.is_valid());
    assert_eq!(url.scheme(), b"https");
    assert_eq!(url.host(), b"consent.google.com");
    assert_eq!(url.path(), b"/signedin/landing");

    assert_eq!(query_value(&url, "hl").as_deref(), Some("fr"));
    assert_eq!(query_value(&url, "authuser").as_deref(), Some("1"));
    assert_eq!(
        query_value(&url, "origin").as_deref(),
        Some("chrome-untrusted://drive-picker-host")
    );
    assert!(query_value(&url, "ppc").is_some_and(|value| !value.is_empty()));
    assert_eq!(query_value(&url, "theme").as_deref(), Some("1"));
    assert_eq!(query_value(&url, "color_scheme").as_deref(), Some("light"));

    let ppc_list = parsed_ppc(&url);
    assert_eq!(ppc_list.len(), 5);

    // Field 0: FlowParams [flow_id]
    let flow_params = list_at(&ppc_list, 0);
    assert_eq!(flow_params.len(), 1);
    assert_eq!(int_at(flow_params, 0), 0); // default flow_id

    // Field 1: ProductEntryPoint [product_id, product_surface, entrypoint_id]
    let product_entry_point = list_at(&ppc_list, 1);
    assert_eq!(product_entry_point.len(), 3);
    assert_eq!(int_at(product_entry_point, 0), 0); // default product_id
    assert_eq!(int_at(product_entry_point, 1), 0); // default product_surface
    assert_eq!(str_at(product_entry_point, 2), ""); // default entrypoint_id

    // Field 2: SessionInfo [[null, null, uuid_string]]
    let session_info = list_at(&ppc_list, 2);
    assert_eq!(session_info.len(), 1);
    let shared_consent_session_id = list_at(session_info, 0);
    assert_eq!(shared_consent_session_id.len(), 3);
    assert_eq!(shared_consent_session_id[0], Value::Null);
    assert_eq!(shared_consent_session_id[1], Value::Null);
    assert!(is_lowercase_uuid(str_at(shared_consent_session_id, 2)));

    // Field 3: PresentationParams [locale, color_theme]
    let presentation_params = list_at(&ppc_list, 3);
    assert_eq!(presentation_params.len(), 2);
    assert_eq!(str_at(presentation_params, 0), "fr");
    assert_eq!(int_at(presentation_params, 1), 1); // default is light

    // Field 4: WebPlatformParams [[session_index], integration_type]
    let web_platform_params = list_at(&ppc_list, 4);
    assert_eq!(web_platform_params.len(), 2);
    let user_info = list_at(web_platform_params, 0);
    assert_eq!(user_info.len(), 1);
    assert_eq!(int_at(user_info, 0), 1); // set by set_session_index(1)
    assert_eq!(int_at(web_platform_params, 1), 1); // WEB_SEARCH_EMBEDDED
}

#[test]
fn build_full_url() {
    let mut builder = ConsentKitUrlBuilder::new();
    builder.set_session_index(2);
    builder.set_locale(get_known_language_tag("ja"));
    builder.set_flow_id(987);
    builder.set_product_id(654);
    builder.set_product_surface(123);
    builder.set_entrypoint_id("picker_entrypoint");
    builder.set_host_origins(vec![
        "chrome-untrusted://another-host".to_string(),
        "chrome://yet-another-host".to_string(),
    ]);

    let url = builder.build();

    assert!(url.is_valid());
    assert_eq!(url.scheme(), b"https");
    assert_eq!(url.host(), b"consent.google.com");
    assert_eq!(url.path(), b"/signedin/landing");

    assert_eq!(query_value(&url, "hl").as_deref(), Some("ja"));
    assert_eq!(query_value(&url, "authuser").as_deref(), Some("2"));
    assert!(query_contains(
        &url,
        "origin=chrome-untrusted%3A%2F%2Fanother-host"
    ));
    assert!(query_contains(
        &url,
        "origin=chrome%3A%2F%2Fyet-another-host"
    ));
    assert!(query_value(&url, "ppc").is_some_and(|value| !value.is_empty()));
    assert_eq!(query_value(&url, "theme").as_deref(), Some("1"));
    assert_eq!(query_value(&url, "color_scheme").as_deref(), Some("light"));

    let ppc_list = parsed_ppc(&url);

    // Field 0: FlowParams [flow_id]
    assert_eq!(int_at(list_at(&ppc_list, 0), 0), 987);

    // Field 1: ProductEntryPoint [product_id, product_surface, entrypoint_id]
    let product_entry_point = list_at(&ppc_list, 1);
    assert_eq!(int_at(product_entry_point, 0), 654);
    assert_eq!(int_at(product_entry_point, 1), 123);
    assert_eq!(str_at(product_entry_point, 2), "picker_entrypoint");

    // Field 2: SessionInfo [[null, null, uuid_string]]
    let shared_consent_session_id = list_at(list_at(&ppc_list, 2), 0);
    assert_eq!(shared_consent_session_id[0], Value::Null);
    assert_eq!(shared_consent_session_id[1], Value::Null);
    assert!(is_lowercase_uuid(str_at(shared_consent_session_id, 2)));

    // Field 3: PresentationParams [locale, color_theme]
    let presentation_params = list_at(&ppc_list, 3);
    assert_eq!(str_at(presentation_params, 0), "ja");
    assert_eq!(int_at(presentation_params, 1), 1); // default is light

    // Field 4: WebPlatformParams [[session_index], integration_type]
    let web_platform_params = list_at(&ppc_list, 4);
    let user_info = list_at(web_platform_params, 0);
    assert_eq!(int_at(user_info, 0), 2); // set by set_session_index(2)
    assert_eq!(int_at(web_platform_params, 1), 1); // WEB_SEARCH_EMBEDDED
}

#[test]
fn build_url_with_dark_mode() {
    let mut builder = ConsentKitUrlBuilder::new();
    builder.set_dark_mode(true);

    let url = builder.build();

    assert_eq!(query_value(&url, "theme").as_deref(), Some("2"));
    assert_eq!(query_value(&url, "color_scheme").as_deref(), Some("dark"));

    let ppc_list = parsed_ppc(&url);
    assert_eq!(ppc_list.len(), 5);
    // Field 3: PresentationParams [locale, color_theme]
    let presentation_params = list_at(&ppc_list, 3);
    assert_eq!(presentation_params.len(), 2);
    assert_eq!(int_at(presentation_params, 1), 2); // 2 is dark
}

#[test]
fn build_web_view_url() {
    let mut builder = ConsentKitUrlBuilder::new();
    builder.set_use_web_view_endpoint(true);

    let url = builder.build();

    assert!(url.is_valid());
    assert_eq!(url.path(), b"/signedin/embedded/landing");
    assert_eq!(query_value(&url, "origin"), None);
}
