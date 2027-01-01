// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests written from the C++ code of the covered files. Each expected value
//! is read from the C++ function that the test checks.

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::time::TimeDelta;
use chromium_base::value::Value;
use chromium_proto::components::services::app_service::public::protos::app_types::{
    ApplicationLaunchSource, ApplicationType,
};
use ui_gfx_s2::geometry::rect::Rect;

use crate::app_launch_util::{
    convert_launch_source_to_proto_application_launch_source, LaunchSource, WindowInfo,
};
use crate::app_types::{
    convert_app_type_to_package_type, convert_app_type_to_proto_application_type,
    convert_package_type_to_app_type, AppType, InstallReason, PackageType, Readiness,
    UninstallSource, WindowMode,
};
use crate::dom_storage_features::{
    get_sqlite_rollout_stage, should_use_sqlite, should_write_exp_tag,
    DomStorageSqliteRolloutStage, DOM_STORAGE_SQLITE, DOM_STORAGE_SQLITE_IN_MEMORY,
    DOM_STORAGE_SQLITE_MIGRATION_INACTIVITY_TIMEOUT_PARAM, DOM_STORAGE_SQLITE_NEW_DATABASES,
    DOM_STORAGE_SQLITE_NEW_DATABASES_STAGE,
};
use crate::file_handler::{
    get_file_extensions_from_file_handler, get_mime_types_from_file_handler, AcceptEntry,
    FileHandler,
};
use crate::intent_filter::{
    is_equal_optional, ConditionType, ConditionValue, IntentFilter, IntentFilterPtr,
    PatternMatchType,
};
use crate::net_error_info::{
    dns_probe_status_is_finished, dns_probe_status_to_string, record_event, DnsProbeStatus,
    NetworkErrorPageEvent, NET_ERROR_PAGE_COUNTS_HISTOGRAM,
};
use crate::reporting_errors::{DataLossErrorReason, UnavailableErrorReason};
use crate::share_target::{Enctype, Method, ShareTarget};
use crate::types_util::{app_type_uses_web_contents, is_disabled, is_human_launch, is_installed};

#[test]
fn app_type_display_uses_c_names() {
    assert_eq!(AppType::Unknown.to_string(), "AppType::kUnknown");
    assert_eq!(AppType::PluginVm.to_string(), "AppType::kPluginVm");
    assert_eq!(
        Readiness::DisabledByBlocklist.to_string(),
        "Readiness::KDisabledByBlocklist"
    );
    assert_eq!(InstallReason::SubApp.to_string(), "InstallReason::SubApp");
    assert_eq!(
        WindowMode::TabbedWindow.to_string(),
        "WindowMode::kTabbedWindow"
    );
    assert_eq!(PackageType::Website.to_string(), "PackageType::kWebsite");
}

#[test]
fn app_type_maximum_values() {
    assert_eq!(AppType::MAX_VALUE, AppType::Bruschetta);
    assert_eq!(Readiness::MAX_VALUE, Readiness::DisabledByLocalSettings);
    assert_eq!(InstallReason::MAX_VALUE, InstallReason::CommandLine);
    assert_eq!(UninstallSource::MAX_VALUE, UninstallSource::Migration);
    assert_eq!(WindowMode::MAX_VALUE, WindowMode::TabbedWindow);
}

#[test]
fn package_and_app_type_conversions() {
    assert_eq!(
        convert_package_type_to_app_type(PackageType::Web),
        Some(AppType::Web)
    );
    assert_eq!(
        convert_package_type_to_app_type(PackageType::GeForceNow),
        None
    );
    assert_eq!(convert_package_type_to_app_type(PackageType::Website), None);
    assert_eq!(
        convert_app_type_to_package_type(AppType::Borealis),
        Some(PackageType::Borealis)
    );
    assert_eq!(convert_app_type_to_package_type(AppType::PluginVm), None);
    assert_eq!(convert_app_type_to_package_type(AppType::Extension), None);
    assert_eq!(
        convert_app_type_to_proto_application_type(AppType::PluginVm),
        ApplicationType::APPLICATION_TYPE_PLUGIN_VM
    );
}

#[test]
fn launch_source_conversion_keeps_sparky_mapping() {
    assert_eq!(
        convert_launch_source_to_proto_application_launch_source(LaunchSource::FromSparky),
        ApplicationLaunchSource::APPLICATION_LAUNCH_SOURCE_CHROME_INTERNAL
    );
    assert_eq!(
        convert_launch_source_to_proto_application_launch_source(LaunchSource::FromMigration),
        ApplicationLaunchSource::APPLICATION_LAUNCH_SOURCE_MIGRATION
    );
    assert_eq!(LaunchSource::MAX_VALUE, LaunchSource::FromMigration);
}

#[test]
fn window_info_defaults_and_display_id_constructor() {
    let default = WindowInfo::default();
    assert_eq!(default.window_id, -1);
    assert_eq!(default.state, 0);
    assert_eq!(default.display_id, -1);
    assert_eq!(default.bounds, None);
    let with_display = WindowInfo::new(5);
    assert_eq!(with_display.display_id, 5);
    assert_eq!(with_display.window_id, -1);
    let bounded = WindowInfo {
        bounds: Some(Rect::from_xywh(1, 2, 3, 4)),
        ..WindowInfo::new(7)
    };
    assert!(bounded.bounds.is_some());
}

#[test]
fn types_util_readiness_and_launch_rules() {
    assert!(is_installed(Readiness::Ready));
    assert!(is_installed(Readiness::Terminated));
    assert!(!is_installed(Readiness::Removed));
    assert!(is_disabled(Readiness::DisabledByLocalSettings));
    assert!(!is_disabled(Readiness::DisabledByUser));
    assert!(is_human_launch(LaunchSource::FromShelf));
    assert!(!is_human_launch(LaunchSource::FromSparky));
    assert!(!is_human_launch(LaunchSource::FromTest));
    assert!(app_type_uses_web_contents(AppType::Extension));
    assert!(!app_type_uses_web_contents(AppType::Borealis));
}

#[test]
fn file_handler_extensions_and_mime_types() {
    let handler = FileHandler {
        accept: vec![AcceptEntry {
            mime_type: "image/png".to_owned(),
            file_extensions: ["PNG", "tar.GZ"].iter().map(|s| (*s).to_owned()).collect(),
        }],
        ..FileHandler::default()
    };
    let extensions = get_file_extensions_from_file_handler(&handler);
    let expected: std::collections::BTreeSet<String> =
        ["png", "tar.gz"].iter().map(|s| (*s).to_owned()).collect();
    assert_eq!(extensions, expected);
    let mime_types = get_mime_types_from_file_handler(&handler);
    assert_eq!(mime_types.len(), 1);
    assert!(mime_types.contains("image/png"));
}

#[test]
fn file_handler_debug_value_replaces_unpaired_surrogates() {
    let handler = FileHandler {
        display_name: vec![0x0041, 0xD800],
        ..FileHandler::default()
    };
    let Value::Dict(root) = handler.as_debug_value() else {
        panic!("a debug value is a dictionary");
    };
    assert_eq!(
        root.get("name"),
        Some(&Value::String("A\u{FFFD}".to_owned()))
    );
    assert_eq!(
        root.get("launch_type"),
        Some(&Value::String("kSingleClient".to_owned()))
    );
    assert_eq!(root.get("action"), Some(&Value::String(String::new())));
}

#[test]
fn intent_filter_match_level_and_kind() {
    let mut filter = IntentFilter::default();
    filter.add_single_value_condition(ConditionType::Scheme, "https", PatternMatchType::Literal);
    assert_eq!(filter.get_filter_match_level(), 1);
    assert!(filter.is_browser_filter());
    assert!(filter.filter_needs_upgrade());

    filter.add_single_value_condition(ConditionType::Authority, "a.com", PatternMatchType::Literal);
    filter.add_single_value_condition(ConditionType::Path, "/x", PatternMatchType::Prefix);
    filter.add_single_value_condition(ConditionType::Action, "view", PatternMatchType::Literal);
    filter.add_single_value_condition(
        ConditionType::MimeType,
        "text/*",
        PatternMatchType::MimeType,
    );
    assert_eq!(filter.get_filter_match_level(), 1 + 2 + 4 + 8);
    assert!(!filter.is_browser_filter());
    assert!(!filter.filter_needs_upgrade());
}

#[test]
fn intent_filter_browser_scheme_must_be_alone() {
    let mut filter = IntentFilter::default();
    filter.add_single_value_condition(ConditionType::Scheme, "tel", PatternMatchType::Literal);
    assert!(!filter.is_browser_filter());
    let mut http = IntentFilter::default();
    http.add_single_value_condition(ConditionType::Scheme, "http", PatternMatchType::Literal);
    assert!(http.is_browser_filter());
}

#[test]
fn intent_filter_file_extension_only() {
    let mut filter = IntentFilter::default();
    filter.add_single_value_condition(ConditionType::Action, "send", PatternMatchType::Literal);
    filter.add_single_value_condition(ConditionType::File, "png", PatternMatchType::FileExtension);
    assert!(filter.is_file_extensions_filter());
    filter.add_single_value_condition(ConditionType::File, "image/png", PatternMatchType::MimeType);
    assert!(!filter.is_file_extensions_filter());
}

#[test]
fn intent_filter_to_string_uses_wildcards_and_enum_names() {
    let prefix = ConditionValue::new("/users/", PatternMatchType::Prefix);
    assert_eq!(prefix.to_string_debug(), "/users/*");
    let suffix = ConditionValue::new(".google.com", PatternMatchType::Suffix);
    assert_eq!(suffix.to_string_debug(), "*.google.com");
    let mut filter = IntentFilter {
        activity_name: Some("main".to_owned()),
        ..IntentFilter::default()
    };
    filter.add_single_value_condition(ConditionType::File, "png", PatternMatchType::FileExtension);
    assert_eq!(
        filter.to_string_debug(),
        " activity_name: main\n conditions:\n - ConditionType::kFile: png\n"
    );
}

#[test]
fn condition_type_enum_to_string() {
    assert_eq!(
        ConditionType::Scheme.enum_to_string(),
        "ConditionType::kScheme"
    );
    assert_eq!(ConditionType::File.enum_to_string(), "ConditionType::kFile");
}

#[test]
fn intent_filter_clone_and_equality() {
    let mut filter = IntentFilter {
        activity_label: Some("label".to_owned()),
        ..IntentFilter::default()
    };
    filter.add_single_value_condition(ConditionType::Path, "/a", PatternMatchType::Literal);
    let copy: IntentFilterPtr = filter.clone_intent_filter();
    assert!(*copy == filter);
    let mut other = IntentFilter::default();
    other.add_single_value_condition(ConditionType::Path, "/a", PatternMatchType::Literal);
    assert!(*copy != other);
}

#[test]
fn is_equal_optional_rules() {
    let filter: IntentFilterPtr = Box::default();
    let one = vec![filter];
    let empty: &[IntentFilterPtr] = &[];
    assert!(is_equal_optional(None, None));
    assert!(is_equal_optional(None, Some(empty)));
    assert!(is_equal_optional(Some(empty), None));
    assert!(!is_equal_optional(None, Some(one.as_slice())));
    assert!(is_equal_optional(
        Some(one.as_slice()),
        Some(one.as_slice())
    ));
}

#[test]
fn share_target_strings() {
    assert_eq!(ShareTarget::method_to_string(Method::Get), "GET");
    assert_eq!(ShareTarget::method_to_string(Method::Post), "POST");
    assert_eq!(
        ShareTarget::enctype_to_string(Enctype::FormUrlEncoded),
        "application/x-www-form-urlencoded"
    );
    assert_eq!(
        ShareTarget::enctype_to_string(Enctype::MultipartFormData),
        "multipart/form-data"
    );
    let target = ShareTarget::default();
    let Value::Dict(root) = target.as_debug_value() else {
        panic!("a debug value is a dictionary");
    };
    assert_eq!(root.get("method"), Some(&Value::String("GET".to_owned())));
}

#[test]
fn dom_storage_rollout_defaults() {
    let features = FeatureList::default();
    assert_eq!(
        get_sqlite_rollout_stage(&features, false),
        DomStorageSqliteRolloutStage::UseLevelDbForNewDatabases
    );
    assert_eq!(
        get_sqlite_rollout_stage(&features, true),
        DomStorageSqliteRolloutStage::UseSqliteOnly
    );
    assert_eq!(
        DOM_STORAGE_SQLITE_MIGRATION_INACTIVITY_TIMEOUT_PARAM.get(&features),
        TimeDelta::from_secs(45)
    );
}

#[test]
fn dom_storage_rollout_flags() {
    let mut features = FeatureList::default();
    features.set_enabled(&DOM_STORAGE_SQLITE_IN_MEMORY, false);
    assert_eq!(
        get_sqlite_rollout_stage(&features, true),
        DomStorageSqliteRolloutStage::UseLevelDbOnly
    );
    features.set_enabled(&DOM_STORAGE_SQLITE, true);
    assert_eq!(
        get_sqlite_rollout_stage(&features, false),
        DomStorageSqliteRolloutStage::UseSqliteOnly
    );

    let mut staged = FeatureList::default();
    staged.set_enabled(&DOM_STORAGE_SQLITE_NEW_DATABASES, true);
    staged.set_param(
        &DOM_STORAGE_SQLITE_NEW_DATABASES,
        "DomStorageSqliteNewDatabasesStage",
        "UseSqliteForNewDatabases",
    );
    assert_eq!(
        DOM_STORAGE_SQLITE_NEW_DATABASES_STAGE.get(&staged),
        DomStorageSqliteRolloutStage::UseSqliteForNewDatabases
    );
    assert_eq!(
        get_sqlite_rollout_stage(&staged, false),
        DomStorageSqliteRolloutStage::UseSqliteForNewDatabases
    );
}

#[test]
fn dom_storage_should_use_sqlite_and_tag() {
    assert!(should_use_sqlite(
        DomStorageSqliteRolloutStage::UseSqliteOnly,
        true
    ));
    assert!(should_use_sqlite(
        DomStorageSqliteRolloutStage::UseSqliteForNewDatabases,
        false
    ));
    assert!(!should_use_sqlite(
        DomStorageSqliteRolloutStage::UseSqliteForNewDatabases,
        true
    ));
    assert!(!should_use_sqlite(
        DomStorageSqliteRolloutStage::UseLevelDbAsControl,
        false
    ));
    assert!(should_write_exp_tag(
        DomStorageSqliteRolloutStage::UseLevelDbAsControl,
        false
    ));
    assert!(!should_write_exp_tag(
        DomStorageSqliteRolloutStage::UseLevelDbAsControl,
        true
    ));
}

#[test]
fn net_error_info_status_strings_and_finished() {
    assert_eq!(
        dns_probe_status_to_string(3),
        "DNS_PROBE_FINISHED_INCONCLUSIVE"
    );
    assert_eq!(
        dns_probe_status_to_string(7),
        "DNS_PROBE_FINISHED_BAD_SECURE_CONFIG"
    );
    assert_eq!(dns_probe_status_to_string(8), "");
    assert_eq!(dns_probe_status_to_string(-1), "");
    assert!(!dns_probe_status_is_finished(DnsProbeStatus::Started));
    assert!(dns_probe_status_is_finished(
        DnsProbeStatus::FinishedNxdomain
    ));
}

#[test]
fn net_error_info_record_event() {
    let histograms = Histograms::default();
    record_event(&histograms, NetworkErrorPageEvent::MoreButtonClicked);
    record_event(
        &histograms,
        NetworkErrorPageEvent::PortalSigninButtonClicked,
    );
    assert_eq!(
        histograms.samples(NET_ERROR_PAGE_COUNTS_HISTOGRAM),
        vec![7, 30]
    );
}

#[test]
fn reporting_error_values() {
    assert_eq!(UnavailableErrorReason::MAX_VALUE, 15);
    assert_eq!(UnavailableErrorReason::UploadProviderIsNull as i32, 14);
    assert_eq!(DataLossErrorReason::MAX_VALUE, 46);
    assert_eq!(DataLossErrorReason::FailedToOpenUploadFile as i32, 9);
    assert_eq!(DataLossErrorReason::NoGranularittyReturned as i32, 6);
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Fields {
    label: Option<String>,
    mode: i32,
    items: Vec<i32>,
}

fn vectors_equal(a: &Fields, b: &Fields) -> bool {
    is_vector_value_equal!(a, b, items);
    true
}

fn label_or(delta: Option<&Fields>, state: Option<&Fields>) -> String {
    get_value_with_fallback!(delta, state, label, "none".to_owned())
}

#[test]
fn macros_copy_and_compare_fields() {
    let delta = Fields {
        label: Some("new".to_owned()),
        mode: 2,
        items: vec![1, 2],
    };
    let mut state = Fields {
        label: Some("old".to_owned()),
        mode: 0,
        items: vec![1, 2],
    };
    set_optional_value!(delta, state, label);
    set_enum_value!(delta, state, mode, 0);
    assert_eq!(state.label.as_deref(), Some("new"));
    assert_eq!(state.mode, 2);

    let unset = Fields::default();
    let mut kept = state.clone();
    set_optional_value!(unset, kept, label);
    set_enum_value!(unset, kept, mode, 0);
    assert_eq!(kept, state);

    assert!(vectors_equal(&delta, &state));
    let longer = Fields {
        items: vec![1, 2, 3],
        ..Fields::default()
    };
    assert!(!vectors_equal(&delta, &longer));
    let changed = Fields {
        items: vec![1, 3],
        ..Fields::default()
    };
    assert!(!vectors_equal(&delta, &changed));

    assert_eq!(label_or(Some(&delta), Some(&state)), "new");
    assert_eq!(label_or(None, Some(&state)), "new");
    assert_eq!(label_or(None, None), "none");
    assert_eq!(print_optional_bool!(Some(true)), "true");
    assert_eq!(print_optional_bool!(Some(false)), "false");
    assert_eq!(print_optional_bool!(None::<bool>), "null");
}
