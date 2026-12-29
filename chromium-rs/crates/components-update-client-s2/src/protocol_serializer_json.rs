// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/update_client/protocol_serializer_json.{h,cc}`.

use chromium_base::value::{Dict, List, Value};
use components_update_client_s1::activity_data_service::DATE_UNKNOWN;
use components_update_client_s1::protocol_definition::protocol_request;

use crate::protocol_serializer::ProtocolSerializer;

/// `switches::kComponentUpdaterCompatProtocols`.
pub const COMPONENT_UPDATER_COMPAT_PROTOCOLS: &str = "component-updater-compat-protocols";

/// `ProtocolSerializerJSON`.
///
/// C++ reads the `component-updater-compat-protocols` switch from the
/// process command line each time it serializes. This port has no process
/// command line, so the caller passes the switch to `new`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ProtocolSerializerJson {
    compat_protocols: bool,
    google_chrome_branding: bool,
}

impl ProtocolSerializerJson {
    /// `compat_protocols` is `HasSwitch(kComponentUpdaterCompatProtocols)`.
    /// The `updaters` node is off, as in a build without
    /// `GOOGLE_CHROME_BRANDING`. See `with_google_chrome_branding`.
    pub fn new(compat_protocols: bool) -> Self {
        Self {
            compat_protocols,
            google_chrome_branding: false,
        }
    }

    /// Sets whether the `updaters` node is serialized. C++ does this only when
    /// the build has `GOOGLE_CHROME_BRANDING`, so it is off by default.
    pub fn with_google_chrome_branding(mut self, enabled: bool) -> Self {
        self.google_chrome_branding = enabled;
        self
    }
}

/// `DictValue::Set`: a later key replaces an earlier one.
fn set(dict: &mut Dict, key: &str, value: impl Into<Value>) {
    dict.insert(key.to_string(), value.into());
}

impl ProtocolSerializer for ProtocolSerializerJson {
    fn serialize(&self, request: &protocol_request::Request) -> String {
        let mut root_node = Dict::new();
        let mut request_node = Dict::new();
        set(
            &mut request_node,
            "protocol",
            request.protocol_version.as_str(),
        );
        set(&mut request_node, "ismachine", request.is_machine);
        set(&mut request_node, "dedup", "cr");
        if self.compat_protocols {
            // Don't change this string without consulting webview-leads. Add new
            // protocols to the 'else' branch below instead.
            set(&mut request_node, "acceptformat", "crx3,download,puff,run");
        } else {
            set(
                &mut request_node,
                "acceptformat",
                "crx3,download,puff,run,xz,zucc",
            );
        }
        for (name, value) in &request.additional_attributes {
            set(&mut request_node, name, value.as_str());
        }
        set(&mut request_node, "sessionid", request.session_id.as_str());
        set(&mut request_node, "requestid", request.request_id.as_str());
        set(&mut request_node, "@updater", request.updatername.as_str());
        set(
            &mut request_node,
            "prodversion",
            request.prodversion.as_str(),
        );
        set(
            &mut request_node,
            "updaterversion",
            request.updaterversion.as_str(),
        );
        set(&mut request_node, "@os", request.operating_system.as_str());
        set(&mut request_node, "arch", request.arch.as_str());
        if !request.updaterchannel.is_empty() {
            set(
                &mut request_node,
                "updaterchannel",
                request.updaterchannel.as_str(),
            );
        }
        if !request.prodchannel.is_empty() {
            set(
                &mut request_node,
                "prodchannel",
                request.prodchannel.as_str(),
            );
        }
        if !request.dlpref.is_empty() {
            set(&mut request_node, "dlpref", request.dlpref.as_str());
        }
        if let Some(domain_joined) = request.domain_joined {
            set(&mut request_node, "domainjoined", domain_joined);
        }

        // HW platform information.
        let mut hw_node = Dict::new();
        // `static_cast<int>` of the GB count, as C++ does.
        set(&mut hw_node, "physmemory", request.hw.physmemory as i32);
        set(&mut hw_node, "sse", request.hw.sse);
        set(&mut hw_node, "sse2", request.hw.sse2);
        set(&mut hw_node, "sse3", request.hw.sse3);
        set(&mut hw_node, "sse41", request.hw.sse41);
        set(&mut hw_node, "sse42", request.hw.sse42);
        set(&mut hw_node, "ssse3", request.hw.ssse3);
        set(&mut hw_node, "avx", request.hw.avx);
        set(&mut request_node, "hw", hw_node);

        // OS version and platform information.
        let mut os_node = Dict::new();
        set(&mut os_node, "platform", request.os.platform.as_str());
        set(&mut os_node, "arch", request.os.arch.as_str());
        if !request.os.version.is_empty() {
            set(&mut os_node, "version", request.os.version.as_str());
        }
        if !request.os.service_pack.is_empty() {
            set(&mut os_node, "sp", request.os.service_pack.as_str());
        }
        if !request.os.device_form_factor.is_empty() {
            set(
                &mut os_node,
                "deviceformfactor",
                request.os.device_form_factor.as_str(),
            );
        }
        set(&mut request_node, "os", os_node);

        // `GOOGLE_CHROME_BRANDING` builds only.
        if let Some(updater) = request
            .updater
            .as_ref()
            .filter(|_| self.google_chrome_branding)
        {
            let mut updater_node = Dict::new();
            set(&mut updater_node, "name", updater.name.as_str());
            set(&mut updater_node, "ismachine", updater.is_machine);
            set(
                &mut updater_node,
                "autoupdatecheckenabled",
                updater.autoupdate_check_enabled,
            );
            set(&mut updater_node, "updatepolicy", updater.update_policy);
            if !updater.version.is_empty() {
                set(&mut updater_node, "version", updater.version.as_str());
            }
            if let Some(last_checked) = updater.last_checked {
                set(&mut updater_node, "lastchecked", last_checked);
            }
            if let Some(last_started) = updater.last_started {
                set(&mut updater_node, "laststarted", last_started);
            }
            set(&mut request_node, "updaters", updater_node);
        }

        let mut app_nodes: List = Vec::new();
        for app in &request.apps {
            app_nodes.push(Value::Dict(serialize_app(app)));
        }
        if !app_nodes.is_empty() {
            set(&mut request_node, "apps", app_nodes);
        }

        set(&mut root_node, "request", request_node);
        Value::Dict(root_node).to_json()
    }
}

/// The `app_node` of `ProtocolSerializerJSON::Serialize`.
fn serialize_app(app: &protocol_request::App) -> Dict {
    let mut app_node = Dict::new();
    set(&mut app_node, "appid", app.app_id.as_str());
    set(&mut app_node, "version", app.version.as_str());
    if !app.ap.is_empty() {
        set(&mut app_node, "ap", app.ap.as_str());
    }
    if !app.brand_code.is_empty() {
        set(&mut app_node, "brand", app.brand_code.as_str());
    }
    if !app.lang.is_empty() {
        set(&mut app_node, "lang", app.lang.as_str());
    }
    if app.install_date != DATE_UNKNOWN {
        set(&mut app_node, "installdate", app.install_date);
    }
    if !app.install_id.is_empty() {
        set(&mut app_node, "iid", app.install_id.as_str());
    }
    if !app.install_source.is_empty() {
        set(&mut app_node, "installsource", app.install_source.as_str());
    }
    if !app.install_location.is_empty() {
        set(&mut app_node, "installedby", app.install_location.as_str());
    }
    // crbug.com/40145897: test that this is never sent to the server if
    // the machine is not enterprise managed.
    if !app.release_channel.is_empty() {
        set(
            &mut app_node,
            "release_channel",
            app.release_channel.as_str(),
        );
    }
    if !app.cohort.is_empty() {
        set(&mut app_node, "cohort", app.cohort.as_str());
    }
    if !app.cohort_name.is_empty() {
        set(&mut app_node, "cohortname", app.cohort_name.as_str());
    }
    if !app.cohort_hint.is_empty() {
        set(&mut app_node, "cohorthint", app.cohort_hint.as_str());
    }
    if let Some(enabled) = app.enabled {
        set(&mut app_node, "enabled", enabled);
    }
    if !app.cached_hashes.is_empty() {
        let mut hash_list: List = Vec::new();
        for hash in &app.cached_hashes {
            let mut node = Dict::new();
            set(&mut node, "sha256", hash.as_str());
            hash_list.push(Value::Dict(node));
        }
        set(&mut app_node, "cached_items", hash_list);
    }
    if let Some(disabled_reasons) = app.disabled_reasons.as_ref() {
        if !disabled_reasons.is_empty() {
            let mut disabled_nodes: List = Vec::new();
            for disabled_reason in disabled_reasons {
                let mut disabled_node = Dict::new();
                set(&mut disabled_node, "reason", *disabled_reason);
                disabled_nodes.push(Value::Dict(disabled_node));
            }
            set(&mut app_node, "disabled", disabled_nodes);
        }
    }
    for (name, value) in &app.installer_attributes {
        set(&mut app_node, name, value.as_str());
    }
    if let Some(update_check) = &app.update_check {
        let mut update_check_node = Dict::new();
        if update_check.is_update_disabled {
            set(&mut update_check_node, "updatedisabled", true);
        }
        if update_check.rollback_allowed {
            set(&mut update_check_node, "rollback_allowed", true);
        }
        if update_check.same_version_update_allowed {
            set(&mut update_check_node, "sameversionupdate", true);
        }
        if !update_check.target_version_prefix.is_empty() {
            set(
                &mut update_check_node,
                "targetversionprefix",
                update_check.target_version_prefix.as_str(),
            );
        }
        set(&mut app_node, "updatecheck", update_check_node);
    }
    if !app.data.is_empty() {
        let mut data_nodes: List = Vec::new();
        for data in &app.data {
            let mut data_node = Dict::new();
            set(&mut data_node, "name", data.name.as_str());
            if data.name == "install" {
                set(&mut data_node, "index", data.install_data_index.as_str());
            } else if data.name == "untrusted" {
                set(&mut data_node, "#text", data.untrusted_data.as_str());
            }
            data_nodes.push(Value::Dict(data_node));
        }
        if !data_nodes.is_empty() {
            set(&mut app_node, "data", data_nodes);
        }
    }
    if let Some(ping) = &app.ping {
        let mut ping_node = Dict::new();
        if !ping.ping_freshness.is_empty() {
            set(
                &mut ping_node,
                "ping_freshness",
                ping.ping_freshness.as_str(),
            );
        }
        // Output "ad" or "a" only if the this app has been seen 'active'.
        if let Some(date_last_active) = ping.date_last_active {
            set(&mut ping_node, "ad", date_last_active);
        } else if let Some(days) = ping.days_since_last_active_ping {
            set(&mut ping_node, "a", days);
        }
        // Output "rd" if valid or "r" as a last resort roll call metric.
        if let Some(date_last_roll_call) = ping.date_last_roll_call {
            set(&mut ping_node, "rd", date_last_roll_call);
        } else {
            set(&mut ping_node, "r", ping.days_since_last_roll_call);
        }
        set(&mut app_node, "ping", ping_node);
    }
    if let Some(events) = &app.events {
        let mut event_nodes: List = Vec::new();
        for event in events {
            assert!(!event.is_empty());
            event_nodes.push(Value::Dict(event.clone()));
        }
        set(&mut app_node, "events", event_nodes);
    }
    app_node
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use chromium_base::time::Time;
    use chromium_base::value::Value;
    use components_leveldb_proto_s1::persisted_data::PersistedData;
    use components_update_client_s1::activity_data_service::{ActiveIdsCallback, DATE_UNKNOWN};
    use components_update_client_s1::protocol_definition::protocol_request;
    use components_update_client_s1::update_client_errors::CategorizedError;
    use components_update_client_s1::version::Version;

    use super::*;
    use crate::protocol_serializer::{
        make_protocol_app, make_protocol_ping, make_protocol_request, make_protocol_update_check,
        ProtocolSerializer,
    };

    const SESSION_ID: &str = "{15160585-8ADE-4D3C-839B-1281A6035D1F}";
    const PING_FRESHNESS: &str = "{0123abcd-0123-4567-89ab-0123456789ab}";

    /// An in-memory `PersistedData` that holds the values the tests set.
    #[derive(Default)]
    struct FakePersistedData {
        date_last_roll_call: BTreeMap<String, i32>,
        date_last_active: BTreeMap<String, i32>,
    }

    impl PersistedData for FakePersistedData {
        fn set_last_update_check_error(&mut self, _error: &CategorizedError) {}
        fn get_date_last_roll_call(&self, id: &str) -> i32 {
            self.date_last_roll_call
                .get(id)
                .copied()
                .unwrap_or(DATE_UNKNOWN)
        }
        fn get_date_last_active(&self, id: &str) -> i32 {
            self.date_last_active
                .get(id)
                .copied()
                .unwrap_or(DATE_UNKNOWN)
        }
        fn get_ping_freshness(&self, _id: &str) -> String {
            PING_FRESHNESS.to_string()
        }
        fn get_ping_freshness_write_time(&self, _id: &str) -> Time {
            Time::default()
        }
        fn rotate_ping_freshness(&mut self, _id: &str) {}
        fn set_date_last_data(
            &mut self,
            ids: &[String],
            datenum: i32,
            callback: Box<dyn FnOnce()>,
        ) {
            for id in ids {
                self.date_last_roll_call.insert(id.clone(), datenum);
                self.date_last_active.insert(id.clone(), datenum);
            }
            callback();
        }
        fn set_date_last_active(&mut self, id: &str, dla: i32) {
            self.date_last_active.insert(id.to_string(), dla);
        }
        fn set_date_last_roll_call(&mut self, id: &str, dlrc: i32) {
            self.date_last_roll_call.insert(id.to_string(), dlrc);
        }
        fn get_install_date(&self, _id: &str) -> i32 {
            DATE_UNKNOWN
        }
        fn set_install_date(&mut self, _id: &str, _install_date: i32) {}
        fn get_install_id(&self, _app_id: &str) -> String {
            String::new()
        }
        fn set_install_id(&mut self, _app_id: &str, _install_id: &str) {}
        fn get_cohort(&self, _id: &str) -> String {
            String::new()
        }
        fn get_cohort_hint(&self, _id: &str) -> String {
            String::new()
        }
        fn get_cohort_name(&self, _id: &str) -> String {
            String::new()
        }
        fn set_cohort(&mut self, _id: &str, _cohort: &str) {}
        fn set_cohort_hint(&mut self, _id: &str, _cohort_hint: &str) {}
        fn set_cohort_name(&mut self, _id: &str, _cohort_name: &str) {}
        fn get_active_bits(&self, _ids: &[String], callback: ActiveIdsCallback) {
            callback(&BTreeSet::new());
        }
        fn get_days_since_last_roll_call(&self, _id: &str) -> i32 {
            0
        }
        fn get_days_since_last_active(&self, _id: &str) -> i32 {
            0
        }
        fn get_product_version(&self, _id: &str) -> Version {
            Version::parse("")
        }
        fn set_product_version(&mut self, _id: &str, _pv: &Version) {}
        fn get_max_previous_product_version(&self, _id: &str) -> Version {
            Version::parse("")
        }
        fn set_max_previous_product_version(&mut self, _id: &str, _max_version: &Version) {}
        fn get_fingerprint(&self, _id: &str) -> String {
            String::new()
        }
        fn set_fingerprint(&mut self, _id: &str, _fingerprint: &str) {}
        fn get_throttle_updates_until(&self) -> Time {
            Time::default()
        }
        fn set_throttle_updates_until(&mut self, _time: Time) {}
    }

    /// Parses the serialized request and returns its `request` node.
    fn parse_request(text: &str) -> chromium_base::value::Dict {
        let root = Value::from_json(text).expect("valid JSON");
        root.as_dict()
            .and_then(|dict| dict.get("request"))
            .and_then(Value::as_dict)
            .expect("request node")
            .clone()
    }

    /// A dictionary with the given entries.
    fn dict(entries: Vec<(&str, Value)>) -> Dict {
        entries
            .into_iter()
            .map(|(key, value)| (key.to_string(), value))
            .collect()
    }

    /// Takes the `request` node out of the serialized text. The values that depend on
    /// the machine or on the run are checked for their type, as the regular
    /// expressions of the C++ test do, and then removed: the request ID, the OS
    /// name and architecture, the hardware, and the OS architecture and version.
    fn take_request_without_machine_values(text: &str) -> Dict {
        let mut request = parse_request(text);
        for key in ["requestid", "@os", "arch"] {
            let value = request.remove(key);
            assert!(
                value
                    .as_ref()
                    .and_then(Value::as_str)
                    .is_some_and(|s| !s.is_empty()),
                "{key}: {value:?}"
            );
        }
        let Some(Value::Dict(hw)) = request.remove("hw") else {
            panic!("no hw node: {text}");
        };
        assert!(hw.get("physmemory").and_then(Value::as_int).is_some());
        for key in ["avx", "sse", "sse2", "sse3", "sse41", "sse42", "ssse3"] {
            assert!(matches!(hw.get(key), Some(Value::Bool(_))), "{key}");
        }
        let Some(Value::Dict(os)) = request.get_mut("os") else {
            panic!("no os node: {text}");
        };
        for key in ["arch", "version"] {
            let value = os.remove(key);
            assert!(
                value
                    .as_ref()
                    .and_then(Value::as_str)
                    .is_some_and(|s| !s.is_empty()),
                "{key}: {value:?}"
            );
        }
        request
    }

    #[test]
    fn serialize_request_with_app_and_ping() {
        let mut metadata = FakePersistedData::default();
        metadata.set_date_last_data(&["id1".to_string()], 1234, Box::new(|| {}));
        let events = vec![
            [
                ("a".to_string(), Value::Int(1)),
                ("b".to_string(), Value::from("2")),
            ]
            .into_iter()
            .collect::<chromium_base::value::Dict>(),
            [("error".to_string(), Value::Int(0))]
                .into_iter()
                .collect::<chromium_base::value::Dict>(),
        ];
        let installer_attributes = [("attr1", "1"), ("attr2", "2")]
            .into_iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        let app = make_protocol_app(
            "id1",
            &Version::parse("1.0"),
            "ap1",
            "BRND",
            "ins_id",
            "lang",
            -1,
            "source1",
            "location1",
            &installer_attributes,
            "c1",
            "ch1",
            "cn1",
            "test",
            &[0, 1],
            &[],
            Some(make_protocol_update_check(true, "33.12", true, false)),
            &[protocol_request::Data {
                name: "install".to_string(),
                install_data_index: "foobar_install_data_index".to_string(),
                ..Default::default()
            }],
            Some(make_protocol_ping("id1", &metadata, false)),
            Some(events),
        );
        let request = make_protocol_request(
            false,
            SESSION_ID,
            "prod_id",
            "1.0",
            "channel",
            "OS",
            "form_factor",
            "cacheable",
            None,
            &[("extra".to_string(), "params".to_string())]
                .into_iter()
                .collect(),
            &BTreeMap::new(),
            vec![app],
        );
        let text = ProtocolSerializerJson::new(false).serialize(&request);
        let actual = take_request_without_machine_values(&text);

        // The whole request, as the regular expression of the C++ test matches it.
        let app = dict(vec![
            ("ap", Value::from("ap1")),
            ("appid", Value::from("id1")),
            ("attr1", Value::from("1")),
            ("attr2", Value::from("2")),
            ("brand", Value::from("BRND")),
            ("cohort", Value::from("c1")),
            ("cohorthint", Value::from("ch1")),
            ("cohortname", Value::from("cn1")),
            (
                "data",
                Value::List(vec![Value::Dict(dict(vec![
                    ("index", Value::from("foobar_install_data_index")),
                    ("name", Value::from("install")),
                ]))]),
            ),
            (
                "disabled",
                Value::List(vec![
                    Value::Dict(dict(vec![("reason", Value::Int(0))])),
                    Value::Dict(dict(vec![("reason", Value::Int(1))])),
                ]),
            ),
            ("enabled", Value::Bool(false)),
            (
                "events",
                Value::List(vec![
                    Value::Dict(dict(vec![("a", Value::Int(1)), ("b", Value::from("2"))])),
                    Value::Dict(dict(vec![("error", Value::Int(0))])),
                ]),
            ),
            ("iid", Value::from("ins_id")),
            ("installdate", Value::Int(-1)),
            ("installedby", Value::from("location1")),
            ("installsource", Value::from("source1")),
            ("lang", Value::from("lang")),
            // Only the roll call is set, since the app is not active.
            (
                "ping",
                Value::Dict(dict(vec![
                    ("ping_freshness", Value::from(PING_FRESHNESS)),
                    ("rd", Value::Int(1234)),
                ])),
            ),
            ("release_channel", Value::from("test")),
            (
                "updatecheck",
                Value::Dict(dict(vec![
                    ("rollback_allowed", Value::Bool(true)),
                    ("targetversionprefix", Value::from("33.12")),
                    ("updatedisabled", Value::Bool(true)),
                ])),
            ),
            ("version", Value::from("1.0")),
        ]);
        let expected = dict(vec![
            ("protocol", Value::from("4.0")),
            ("ismachine", Value::Bool(false)),
            ("dedup", Value::from("cr")),
            (
                "acceptformat",
                Value::from("crx3,download,puff,run,xz,zucc"),
            ),
            ("extra", Value::from("params")),
            ("sessionid", Value::from(SESSION_ID)),
            ("@updater", Value::from("prod_id")),
            ("prodversion", Value::from("1.0")),
            ("updaterversion", Value::from("1.0")),
            ("dlpref", Value::from("cacheable")),
            ("prodchannel", Value::from("channel")),
            ("updaterchannel", Value::from("channel")),
            (
                "os",
                Value::Dict(dict(vec![
                    ("platform", Value::from("OS")),
                    ("deviceformfactor", Value::from("form_factor")),
                ])),
            ),
            ("apps", Value::List(vec![Value::Dict(app)])),
        ]);
        assert_eq!(actual, expected);
    }

    #[test]
    fn serialize_minimal_app_with_same_version_update() {
        let app = make_protocol_app(
            "id1",
            &Version::parse("1.0"),
            "",
            "",
            "",
            "",
            DATE_UNKNOWN,
            "",
            "",
            &BTreeMap::new(),
            "",
            "",
            "",
            "",
            &[],
            &[],
            Some(make_protocol_update_check(false, "", false, true)),
            &[],
            None,
            None,
        );
        let request = make_protocol_request(
            false,
            SESSION_ID,
            "",
            "",
            "",
            "",
            "",
            "",
            None,
            &BTreeMap::new(),
            &BTreeMap::new(),
            vec![app],
        );
        let text = ProtocolSerializerJson::new(false).serialize(&request);
        let apps = parse_request(&text);
        let list = apps.get("apps").and_then(Value::as_list).expect("apps");
        assert_eq!(
            list,
            &vec![Value::Dict(
                [
                    ("appid".to_string(), Value::from("id1")),
                    ("enabled".to_string(), Value::Bool(true)),
                    (
                        "updatecheck".to_string(),
                        Value::Dict(
                            [("sameversionupdate".to_string(), Value::Bool(true))]
                                .into_iter()
                                .collect()
                        ),
                    ),
                    ("version".to_string(), Value::from("1.0")),
                ]
                .into_iter()
                .collect()
            )]
        );
    }

    #[test]
    fn compat_protocols_switch_changes_accept_format() {
        let request = make_protocol_request(
            false,
            SESSION_ID,
            "",
            "",
            "",
            "",
            "",
            "",
            None,
            &BTreeMap::new(),
            &BTreeMap::new(),
            Vec::new(),
        );
        let text = ProtocolSerializerJson::new(true).serialize(&request);
        assert_eq!(
            parse_request(&text).get("acceptformat"),
            Some(&Value::from("crx3,download,puff,run"))
        );
    }

    #[test]
    fn download_preference_is_serialized_only_when_set() {
        let serializer = ProtocolSerializerJson::default();
        let request = make_protocol_request(
            false,
            SESSION_ID,
            "",
            "",
            "",
            "",
            "",
            "",
            None,
            &BTreeMap::new(),
            &BTreeMap::new(),
            Vec::new(),
        );
        let text = serializer.serialize(&request);
        assert!(!text.contains("\"dlpref\""), "{text}");

        let request = make_protocol_request(
            false,
            SESSION_ID,
            "",
            "",
            "",
            "",
            "",
            "cacheable",
            None,
            &BTreeMap::new(),
            &BTreeMap::new(),
            Vec::new(),
        );
        let text = serializer.serialize(&request);
        assert_eq!(
            parse_request(&text).get("dlpref"),
            Some(&Value::from("cacheable"))
        );
    }

    #[test]
    fn updater_state_attributes_are_serialized() {
        let updater_state: BTreeMap<String, String> = [
            ("ismachine", "1"),
            ("name", "Omaha"),
            ("version", "1.2.3.4"),
            ("laststarted", "1"),
            ("lastchecked", "2"),
            ("autoupdatecheckenabled", "0"),
            ("updatepolicy", "-1"),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
        let request = make_protocol_request(
            true,
            SESSION_ID,
            "prod_id",
            "1.0",
            "channel",
            "OS",
            "form_factor",
            "cacheable",
            Some(true),
            &[("extra".to_string(), "params".to_string())]
                .into_iter()
                .collect(),
            &updater_state,
            Vec::new(),
        );
        // Without `GOOGLE_CHROME_BRANDING`, the `updaters` node is not sent.
        let text = ProtocolSerializerJson::default().serialize(&request);
        let actual = take_request_without_machine_values(&text);
        let expected = dict(vec![
            ("protocol", Value::from("4.0")),
            ("ismachine", Value::Bool(true)),
            ("dedup", Value::from("cr")),
            (
                "acceptformat",
                Value::from("crx3,download,puff,run,xz,zucc"),
            ),
            ("extra", Value::from("params")),
            ("sessionid", Value::from(SESSION_ID)),
            ("@updater", Value::from("prod_id")),
            ("prodversion", Value::from("1.0")),
            ("updaterversion", Value::from("1.0")),
            ("dlpref", Value::from("cacheable")),
            ("domainjoined", Value::Bool(true)),
            ("prodchannel", Value::from("channel")),
            ("updaterchannel", Value::from("channel")),
            (
                "os",
                Value::Dict(dict(vec![
                    ("platform", Value::from("OS")),
                    ("deviceformfactor", Value::from("form_factor")),
                ])),
            ),
        ]);
        assert_eq!(actual, expected);

        // With `GOOGLE_CHROME_BRANDING`, the `updaters` node is sent.
        let text = ProtocolSerializerJson::default()
            .with_google_chrome_branding(true)
            .serialize(&request);
        let mut actual = take_request_without_machine_values(&text);
        let updaters = actual.remove("updaters");
        assert_eq!(
            updaters,
            Some(Value::Dict(dict(vec![
                ("autoupdatecheckenabled", Value::Bool(false)),
                ("ismachine", Value::Bool(true)),
                ("lastchecked", Value::Int(2)),
                ("laststarted", Value::Int(1)),
                ("name", Value::from("Omaha")),
                ("updatepolicy", Value::Int(-1)),
                ("version", Value::from("1.2.3.4")),
            ])))
        );
        assert_eq!(actual, expected);
    }

    #[test]
    fn domain_joined_is_serialized_only_when_known() {
        let serializer = ProtocolSerializerJson::default();
        let make = |domain_joined| {
            make_protocol_request(
                false,
                SESSION_ID,
                "",
                "",
                "",
                "",
                "",
                "",
                domain_joined,
                &BTreeMap::new(),
                &BTreeMap::new(),
                Vec::new(),
            )
        };
        let text = serializer.serialize(&make(None));
        assert!(!text.contains("\"domainjoined\""), "{text}");
        let text = serializer.serialize(&make(Some(true)));
        assert!(text.contains("\"domainjoined\":true"), "{text}");
        let text = serializer.serialize(&make(Some(false)));
        assert!(text.contains("\"domainjoined\":false"), "{text}");
    }
}
