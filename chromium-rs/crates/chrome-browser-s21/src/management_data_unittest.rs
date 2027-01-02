// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/web_applications/model/management_data_unittest.cc`.

use std::collections::BTreeSet;

use chrome_browser_s10::web_app_management_type::{
    all_web_app_management_types, sources_with_additional_policy_ids, sources_with_install_urls,
    sources_with_placeholder, WebAppManagementType as T, WebAppManagementTypes,
};
use chromium_base::value::Value;
use url_s2::gurl::GURL;

use crate::management_data::{debug_string, ManagementData, ParseError};
use crate::web_app_management_data_proto as proto;

fn gurl(spec: &str) -> GURL {
    url_parse_s1::gurl(spec)
}

fn set_of(urls: &[GURL]) -> BTreeSet<GURL> {
    urls.iter().cloned().collect()
}

fn strings_of(values: &[&str]) -> BTreeSet<String> {
    values.iter().map(|s| s.to_string()).collect()
}

fn types_of(types: &[T]) -> WebAppManagementTypes {
    types.iter().copied().collect()
}

#[test]
fn empty_by_default() {
    let data = ManagementData::default();
    assert!(!data.has_any_sources());
    assert!(data.get_sources().is_empty());
    assert!(data.as_debug_value().is_empty());
    assert!(data.get_additional_policy_ids().is_empty());

    for type_ in all_web_app_management_types() {
        assert!(!data.has_source(type_));
        assert!(!data.is_placeholder(type_));
        assert!(data.get_install_urls(type_).is_empty());
        let mut data = data.clone();
        assert!(!data.remove_install_url(type_, &gurl("https://example.com/")));
    }
    assert!(!data.has_install_url(&gurl("https://example.com/")));
}

#[test]
fn all_sources_add_query_remove_and_parity() {
    let mut data = ManagementData::default();
    let mut expected = WebAppManagementTypes::new();

    for type_ in all_web_app_management_types() {
        data.add_source(type_);
        expected.insert(type_);
        assert!(data.has_source(type_));
        assert!(data.has_any_sources());
        assert_eq!(data.get_sources(), expected);
        assert_eq!(data.as_debug_value().len(), expected.len());
        let round_tripped = ManagementData::parse(&data.to_proto());
        let round_tripped = round_tripped.expect("round trip parses");
        assert_eq!(round_tripped.get_sources(), expected);
    }

    for type_ in all_web_app_management_types() {
        data.remove_source(type_);
        expected.remove(&type_);
        assert!(!data.has_source(type_));
        assert_eq!(data.get_sources(), expected);
        assert_eq!(data.as_debug_value().len(), expected.len());
        let round_tripped = ManagementData::parse(&data.to_proto());
        let round_tripped = round_tripped.expect("round trip parses");
        assert_eq!(round_tripped.get_sources(), expected);
    }

    assert!(!data.has_any_sources());
}

#[test]
fn add_source_is_idempotent_and_preserves_data() {
    let mut data = ManagementData::default();
    let policy_url = gurl("https://policy.example/install");
    let store_url = gurl("https://store.example/install");

    data.add_source(T::Policy);
    data.add_install_url(T::Policy, policy_url.clone());
    data.set_is_placeholder(T::Policy, true);
    data.add_source(T::Policy);

    assert!(data.is_placeholder(T::Policy));
    assert_eq!(data.get_install_urls(T::Policy), &set_of(&[policy_url]));

    data.add_source(T::WebAppStore);
    data.add_install_url(T::WebAppStore, store_url.clone());
    data.add_additional_policy_id("policy-id-1".to_string());
    data.add_source(T::WebAppStore);

    assert_eq!(data.get_install_urls(T::WebAppStore), &set_of(&[store_url]));
    assert_eq!(
        data.get_additional_policy_ids(),
        &strings_of(&["policy-id-1"])
    );
}

#[test]
fn install_url_mutators_and_empty_struct_accessors() {
    let mut data = ManagementData::default();
    let default_url1 = gurl("https://default1.example/");
    let default_url2 = gurl("https://default2.example/");
    let policy_url = gurl("https://policy.example/");

    data.add_source(T::Sync);
    data.add_source(T::UserInstalled);
    data.add_source(T::IwaUserInstalled);
    assert!(data.get_install_urls(T::Sync).is_empty());
    assert!(data.get_install_urls(T::UserInstalled).is_empty());
    assert!(data.get_install_urls(T::IwaUserInstalled).is_empty());
    assert!(!data.remove_install_url(T::Sync, &default_url1));

    // The empty-set reference stays valid across calls.
    let empty_sync = data.get_install_urls(T::Sync);
    let empty_absent = data.get_install_urls(T::Oem);
    assert!(std::ptr::eq(empty_sync, empty_absent));

    data.add_source(T::Default);
    data.add_source(T::Policy);
    data.add_install_url(T::Default, default_url1.clone());
    data.add_install_url(T::Default, default_url2.clone());
    data.add_install_url(T::Policy, policy_url.clone());
    assert!(data.has_source(T::Default));
    assert!(data.has_source(T::Policy));
    assert_eq!(
        data.get_install_urls(T::Default),
        &set_of(&[default_url1.clone(), default_url2.clone()])
    );
    assert!(data.has_install_url(&default_url1));
    assert!(data.has_install_url(&policy_url));
    assert!(!data.has_install_url(&gurl("https://missing.example/")));

    // Removing every install URL keeps the source entry.
    assert!(data.remove_install_url(T::Default, &default_url1));
    assert!(!data.remove_install_url(T::Default, &default_url1));
    assert!(data.has_source(T::Default));
    assert!(data.remove_install_url(T::Default, &default_url2));
    assert!(data.has_source(T::Default));
    assert!(data.get_install_urls(T::Default).is_empty());
    assert!(!data.has_install_url(&default_url2));
}

#[test]
fn placeholder_and_policy_id_accessors() {
    let mut data = ManagementData::default();
    assert!(!data.is_placeholder(T::Policy));
    assert!(!data.is_placeholder(T::Kiosk));

    let empty_absent: *const BTreeSet<String> = data.get_additional_policy_ids();
    assert!(data.get_additional_policy_ids().is_empty());

    data.add_source(T::Policy);
    data.add_source(T::Kiosk);
    data.set_is_placeholder(T::Policy, true);
    data.set_is_placeholder(T::Kiosk, true);
    assert!(data.has_source(T::Policy));
    assert!(data.has_source(T::Kiosk));
    assert!(data.is_placeholder(T::Policy));
    assert!(data.is_placeholder(T::Kiosk));
    assert!(std::ptr::eq(data.get_additional_policy_ids(), empty_absent));
    assert!(data.get_additional_policy_ids().is_empty());

    data.set_is_placeholder(T::Policy, false);
    assert!(!data.is_placeholder(T::Policy));
    assert!(data.has_source(T::Policy));

    data.add_source(T::WebAppStore);
    data.add_additional_policy_id("id-a".to_string());
    data.add_additional_policy_id("id-b".to_string());
    data.add_additional_policy_id("id-a".to_string());
    assert!(data.has_source(T::WebAppStore));
    assert_eq!(
        data.get_additional_policy_ids(),
        &strings_of(&["id-a", "id-b"])
    );
}

#[test]
#[should_panic]
fn set_is_placeholder_unsupported_source() {
    let mut data = ManagementData::default();
    data.set_is_placeholder(T::Default, true);
}

#[test]
#[should_panic]
fn add_install_url_invalid_url() {
    let mut data = ManagementData::default();
    data.add_install_url(T::Default, GURL::default());
}

#[test]
#[should_panic]
fn add_install_url_non_external_sync_source() {
    let mut data = ManagementData::default();
    data.add_install_url(T::Sync, gurl("https://example.com/"));
}

#[test]
#[should_panic]
fn add_install_url_non_external_user_installed_source() {
    let mut data = ManagementData::default();
    data.add_install_url(T::UserInstalled, gurl("https://example.com/"));
}

#[test]
#[should_panic]
fn add_install_url_iwa_source() {
    let mut data = ManagementData::default();
    data.add_install_url(T::IwaPolicy, gurl("https://example.com/"));
}

#[test]
#[should_panic]
fn add_additional_policy_id_without_source() {
    let mut data = ManagementData::default();
    data.add_additional_policy_id("policy-id".to_string());
}

#[test]
#[should_panic]
fn add_additional_policy_id_empty() {
    let mut data = ManagementData::default();
    data.add_source(T::WebAppStore);
    data.add_additional_policy_id(String::new());
}

#[test]
#[should_panic]
fn set_is_placeholder_requires_active_source() {
    let mut data = ManagementData::default();
    data.set_is_placeholder(T::Policy, true);
}

#[test]
#[should_panic]
fn add_install_url_requires_active_source() {
    let mut data = ManagementData::default();
    data.add_install_url(T::Default, gurl("https://example.com/"));
}

#[test]
fn source_capability_sets_match_behavior() {
    let url = gurl("https://example.com/install");
    let install_url_types = sources_with_install_urls();
    let placeholder_types = sources_with_placeholder();
    let policy_id_types = sources_with_additional_policy_ids();
    for type_ in all_web_app_management_types() {
        let mut data = ManagementData::default();
        data.add_source(type_);
        if install_url_types.contains(&type_) {
            data.add_install_url(type_, url.clone());
            assert_eq!(
                data.get_install_urls(type_),
                &set_of(std::slice::from_ref(&url))
            );
        } else {
            assert!(data.get_install_urls(type_).is_empty());
        }

        if placeholder_types.contains(&type_) {
            let mut placeholder_data = ManagementData::default();
            placeholder_data.add_source(type_);
            placeholder_data.set_is_placeholder(type_, true);
            assert!(placeholder_data.is_placeholder(type_));
        }

        if policy_id_types.contains(&type_) {
            assert_eq!(type_, T::WebAppStore);
            let mut store_data = ManagementData::default();
            store_data.add_source(type_);
            store_data.add_additional_policy_id("policy-id".to_string());
            assert!(store_data.has_source(type_));
        }
    }
}

#[test]
fn parse_and_to_proto_all_14_sources_round_trip() {
    let mut original = ManagementData::default();
    for type_ in all_web_app_management_types() {
        original.add_source(type_);
    }
    original.add_install_url(T::System, gurl("https://system.example/"));
    original.add_install_url(T::Policy, gurl("https://policy.example/"));
    original.set_is_placeholder(T::Policy, true);
    original.add_install_url(T::WebAppStore, gurl("https://store.example/"));
    original.add_additional_policy_id("policy-1".to_string());
    original.add_additional_policy_id("policy-2".to_string());
    original.add_install_url(T::Default, gurl("https://default.example/"));
    original.add_install_url(T::SubApp, gurl("https://subapp.example/"));
    original.add_install_url(T::Kiosk, gurl("https://kiosk.example/"));
    original.set_is_placeholder(T::Kiosk, false);
    original.add_install_url(T::Oem, gurl("https://oem.example/"));
    original.add_install_url(T::OneDriveIntegration, gurl("https://onedrive.example/"));
    original.add_install_url(T::ApsDefault, gurl("https://aps.example/"));

    let proto = original.to_proto();
    assert!(proto.system.is_some());
    assert!(proto.policy.is_some());
    assert_eq!(
        proto.policy.as_ref().and_then(|p| p.is_placeholder),
        Some(true)
    );
    assert!(proto.web_app_store.is_some());
    assert!(proto.sync.is_some());
    assert!(proto.default_source.is_some());
    assert!(proto.sub_app.is_some());
    assert!(proto.kiosk.is_some());
    assert_eq!(
        proto.kiosk.as_ref().and_then(|k| k.is_placeholder),
        Some(false)
    );
    assert!(proto.oem.is_some());
    assert!(proto.one_drive_integration.is_some());
    assert!(proto.aps_default.is_some());
    assert!(proto.iwa_shimless_rma.is_some());
    assert!(proto.iwa_policy.is_some());
    assert!(proto.iwa_user_installed.is_some());
    assert!(proto.user_installed.is_some());

    let parsed = ManagementData::parse(&proto).expect("parses");
    assert_eq!(parsed, original);
    assert_eq!(parsed.get_sources(), all_web_app_management_types());
    assert_eq!(parsed.to_proto(), proto);
}

#[test]
fn parse_and_to_proto_preserves_empty_url_bearing_source() {
    let mut original = ManagementData::default();
    original.add_source(T::Default);
    original.add_source(T::Oem);
    original.add_install_url(T::Oem, gurl("https://oem.example/"));
    assert!(original.remove_install_url(T::Oem, &gurl("https://oem.example/")));

    let proto = original.to_proto();
    assert!(proto.default_source.is_some());
    assert!(proto
        .default_source
        .as_ref()
        .is_some_and(|d| d.install_urls.is_empty()));
    assert!(proto.oem.is_some());
    assert!(proto
        .oem
        .as_ref()
        .is_some_and(|o| o.install_urls.is_empty()));

    let parsed = ManagementData::parse(&proto).expect("parses");
    assert_eq!(parsed, original);
    assert!(parsed.has_source(T::Default));
    assert!(parsed.has_source(T::Oem));
    assert!(parsed.get_install_urls(T::Default).is_empty());
    assert!(parsed.get_install_urls(T::Oem).is_empty());
    assert_eq!(parsed.to_proto(), proto);
}

#[test]
fn parse_empty_proto_succeeds_for_uninstalling_apps() {
    let empty_proto = proto::ManagementData::default();
    let parsed = ManagementData::parse(&empty_proto).expect("parses");
    assert!(!parsed.has_any_sources());
    assert_eq!(parsed, ManagementData::default());
}

#[test]
fn parse_errors() {
    {
        let mut p = proto::ManagementData::default();
        p.default_source
            .get_or_insert_default()
            .install_urls
            .push(String::new());
        assert_eq!(
            ManagementData::parse(&p),
            Err(ParseError::InvalidInstallUrl)
        );
    }
    {
        let mut p = proto::ManagementData::default();
        p.policy
            .get_or_insert_default()
            .install_urls
            .push("not-a-valid-url".to_string());
        assert_eq!(
            ManagementData::parse(&p),
            Err(ParseError::InvalidInstallUrl)
        );
    }
    {
        let mut p = proto::ManagementData::default();
        p.web_app_store
            .get_or_insert_default()
            .additional_policy_ids
            .push(String::new());
        assert_eq!(ManagementData::parse(&p), Err(ParseError::EmptyPolicyId));
    }
    {
        let mut p = proto::ManagementData::default();
        let store = p.web_app_store.get_or_insert_default();
        store
            .install_urls
            .push("https://store.example/".to_string());
        store.additional_policy_ids.push("valid-policy".to_string());
        store.additional_policy_ids.push(String::new());
        assert_eq!(ManagementData::parse(&p), Err(ParseError::EmptyPolicyId));
    }
}

#[test]
fn as_debug_value_equality_and_display_output() {
    let mut data = ManagementData::default();
    data.add_source(T::Sync);
    data.add_source(T::Default);
    data.add_install_url(T::Default, gurl("https://default.example/"));
    data.add_source(T::Policy);
    data.add_install_url(T::Policy, gurl("https://policy.example/"));
    data.set_is_placeholder(T::Policy, true);
    data.add_source(T::Kiosk);
    data.add_install_url(T::Kiosk, gurl("https://kiosk.example/"));
    data.set_is_placeholder(T::Kiosk, false);
    data.add_source(T::WebAppStore);
    data.add_install_url(T::WebAppStore, gurl("https://store.example/"));
    data.add_additional_policy_id("store-policy".to_string());

    let debug = data.as_debug_value();
    let dict_of = |name: &str| match debug.get(name) {
        Some(Value::Dict(d)) => d,
        other => panic!("no dict for {name}: {other:?}"),
    };

    assert!(dict_of("Sync").is_empty());

    let default_dict = dict_of("Default");
    assert_eq!(default_dict.len(), 1);
    assert_eq!(
        default_dict.get("install_urls"),
        Some(&Value::List(vec![Value::String(
            "https://default.example/".to_string()
        )]))
    );

    let policy_dict = dict_of("Policy");
    assert_eq!(policy_dict.get("is_placeholder"), Some(&Value::Bool(true)));
    assert!(matches!(
        policy_dict.get("install_urls"),
        Some(Value::List(_))
    ));

    let kiosk_dict = dict_of("Kiosk");
    assert_eq!(kiosk_dict.get("is_placeholder"), Some(&Value::Bool(false)));
    assert!(matches!(
        kiosk_dict.get("install_urls"),
        Some(Value::List(_))
    ));

    let store_dict = dict_of("WebAppStore");
    assert_eq!(
        store_dict.get("additional_policy_ids"),
        Some(&Value::List(vec![Value::String(
            "store-policy".to_string()
        )]))
    );
    assert!(!store_dict.contains_key("is_placeholder"));

    let mut different = data.clone();
    different.remove_source(T::Sync);
    assert_ne!(data, different);

    let mut same_keys_diff_payload = data.clone();
    same_keys_diff_payload.set_is_placeholder(T::Policy, false);
    assert_ne!(data, same_keys_diff_payload);

    // `operator<<` writes the `DebugString()` of the debug value.
    assert_eq!(format!("{data}"), debug_string(&Value::Dict(debug)));
}

#[test]
fn debug_string_is_the_pretty_json_of_base_value() {
    let mut dict = chromium_base::value::Dict::new();
    dict.insert("a".to_string(), Value::Int(1));
    assert_eq!(debug_string(&Value::Dict(dict)), "{\n   \"a\": 1\n}");
    assert_eq!(debug_string(&Value::Dict(Default::default())), "{\n}");
    assert_eq!(debug_string(&Value::List(Vec::new())), "[  ]");
}

#[test]
fn move_resets_moved_from_object() {
    let mut original = ManagementData::default();
    let policy_url = gurl("https://policy.example/app");
    original.add_source(T::Policy);
    original.add_install_url(T::Policy, policy_url.clone());
    original.set_is_placeholder(T::Policy, true);
    original.add_source(T::WebAppStore);
    original.add_additional_policy_id("policy-id-1".to_string());

    // A Rust move cannot be observed afterwards, so the source is taken with
    // `mem::take`, which leaves the default value behind as a moved-from object
    // would be.
    let move_constructed = std::mem::take(&mut original);
    assert!(!original.has_any_sources());
    assert!(original.get_sources().is_empty());
    assert!(original.as_debug_value().is_empty());
    assert!(!original.has_source(T::Policy));
    assert!(!original.has_source(T::WebAppStore));
    assert_eq!(original, ManagementData::default());

    assert_eq!(
        move_constructed.get_sources(),
        types_of(&[T::Policy, T::WebAppStore])
    );
    assert_eq!(move_constructed.as_debug_value().len(), 2);
    assert!(move_constructed.is_placeholder(T::Policy));
    assert_eq!(
        move_constructed.get_install_urls(T::Policy),
        &set_of(std::slice::from_ref(&policy_url))
    );
    assert_eq!(
        move_constructed.get_additional_policy_ids(),
        &strings_of(&["policy-id-1"])
    );

    let mut move_assigned = ManagementData::default();
    move_assigned.add_source(T::Default);
    let mut move_constructed = move_constructed;
    move_assigned = std::mem::take(&mut move_constructed);

    assert!(!move_constructed.has_any_sources());
    assert!(move_constructed.get_sources().is_empty());
    assert!(move_constructed.as_debug_value().is_empty());
    assert!(!move_constructed.has_source(T::Policy));
    assert!(!move_constructed.has_source(T::WebAppStore));
    assert_eq!(move_constructed, ManagementData::default());

    assert_eq!(
        move_assigned.get_sources(),
        types_of(&[T::Policy, T::WebAppStore])
    );
    assert_eq!(move_assigned.as_debug_value().len(), 2);
    assert!(!move_assigned.has_source(T::Default));
    assert!(move_assigned.is_placeholder(T::Policy));
    assert_eq!(
        move_assigned.get_install_urls(T::Policy),
        &set_of(&[policy_url])
    );
    assert_eq!(
        move_assigned.get_additional_policy_ids(),
        &strings_of(&["policy-id-1"])
    );
}
