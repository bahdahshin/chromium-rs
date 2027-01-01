// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/download/internal/background_service/proto_conversions.h`
//! and `proto_conversions.cc`.
//!
//! The C++ class has static methods only, and its tests derive from it. Here
//! they are associated functions of [`ProtoConversions`].

use std::ffi::OsString;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::PathBuf;
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::time::{Time, TimeDelta};
use chromium_mojom::services::network::public::mojom::fetch_api::{CredentialsMode, RequestMode};
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use net_http_s1::http_request_headers::Iterator as HeadersIterator;
use net_http_s1::http_response_headers::{HttpResponseHeaders, ResponseHeadersDeps};
use net_http_s1::http_status_code::HttpStatusCode;
use url_parse_s1::gurl as parse_gurl;

use crate::clients::DownloadClient;
use crate::download_params::{
    BatteryRequirements, NetworkRequirements, Priority, RequestParams, SchedulingParams,
};
use crate::entry::{Entry, State};
use crate::features::BACKGROUND_FETCH_CORS_ENFORCEMENT;
use crate::proto as protodb;

/// `base::Time::FromInternalValue()`: microseconds since 1601 in UTC.
fn time_from_internal_value(value: i64) -> Time {
    Time::from_origin(TimeDelta::from_micros(value))
}

/// `base::Time::ToInternalValue()`.
fn time_to_internal_value(time: Time) -> i64 {
    time.since_origin().in_micros()
}

/// The parts of the response headers that are not read here: the dates and
/// the content type. The raw headers are the only part that is kept, as C++
/// keeps them in a proto.
struct RawHeaderDeps;

impl ResponseHeadersDeps for RawHeaderDeps {
    fn time_from_utc_string(&self, _text: &[u8]) -> Option<Time> {
        None
    }

    fn time_from_string(&self, _text: &[u8]) -> Option<Time> {
        None
    }

    fn parse_content_type(
        &self,
        _value: &[u8],
        _mime_type: &mut Vec<u8>,
        _charset: &mut Vec<u8>,
        _had_charset: &mut bool,
    ) {
    }

    fn cache_control_immutable_enabled(&self) -> bool {
        false
    }

    fn record_enumeration(
        &self,
        _histogram: &str,
        _sample: HttpStatusCode,
        _boundary: HttpStatusCode,
    ) {
    }
}

/// `ProtoConversions`: converts entries and their parts to and from the proto
/// messages of `protodb`.
pub struct ProtoConversions;

impl ProtoConversions {
    /// `RequestStateToProto()`.
    pub fn request_state_to_proto(state: State) -> protodb::EntryState {
        match state {
            State::New => protodb::EntryState::New,
            State::Available => protodb::EntryState::Available,
            State::Active => protodb::EntryState::Active,
            State::Paused => protodb::EntryState::Paused,
            State::Complete => protodb::EntryState::Complete,
        }
    }

    /// `RequestStateFromProto()`.
    pub fn request_state_from_proto(state: protodb::EntryState) -> State {
        match state {
            protodb::EntryState::New => State::New,
            protodb::EntryState::Available => State::Available,
            protodb::EntryState::Active => State::Active,
            protodb::EntryState::Paused => State::Paused,
            protodb::EntryState::Complete => State::Complete,
        }
    }

    /// `DownloadClientToProto()`.
    pub fn download_client_to_proto(client: DownloadClient) -> protodb::DownloadClient {
        match client {
            DownloadClient::Invalid => protodb::DownloadClient::Invalid,
            DownloadClient::Test => protodb::DownloadClient::Test,
            DownloadClient::Test2 => protodb::DownloadClient::Test2,
            DownloadClient::Test3 => protodb::DownloadClient::Test3,
            DownloadClient::OfflinePagePrefetch => protodb::DownloadClient::OfflinePagePrefetch,
            DownloadClient::BackgroundFetch => protodb::DownloadClient::BackgroundFetch,
            DownloadClient::Debugging => protodb::DownloadClient::Debugging,
            DownloadClient::MountainInternal => protodb::DownloadClient::MountainInternal,
            DownloadClient::PluginVmImage => protodb::DownloadClient::PluginVmImage,
            DownloadClient::OptimizationGuidePredictionModels => {
                protodb::DownloadClient::OptimizationGuidePredictionModels
            }
            DownloadClient::Bruschetta => protodb::DownloadClient::Bruschetta,
            DownloadClient::Boundary => protodb::DownloadClient::Boundary,
        }
    }

    /// `DownloadClientFromProto()`.
    pub fn download_client_from_proto(client: protodb::DownloadClient) -> DownloadClient {
        match client {
            protodb::DownloadClient::Invalid => DownloadClient::Invalid,
            protodb::DownloadClient::Test => DownloadClient::Test,
            protodb::DownloadClient::Test2 => DownloadClient::Test2,
            protodb::DownloadClient::Test3 => DownloadClient::Test3,
            protodb::DownloadClient::OfflinePagePrefetch => DownloadClient::OfflinePagePrefetch,
            protodb::DownloadClient::BackgroundFetch => DownloadClient::BackgroundFetch,
            protodb::DownloadClient::Debugging => DownloadClient::Debugging,
            protodb::DownloadClient::MountainInternal => DownloadClient::MountainInternal,
            protodb::DownloadClient::PluginVmImage => DownloadClient::PluginVmImage,
            protodb::DownloadClient::OptimizationGuidePredictionModels => {
                DownloadClient::OptimizationGuidePredictionModels
            }
            protodb::DownloadClient::Bruschetta => DownloadClient::Bruschetta,
            protodb::DownloadClient::Boundary => DownloadClient::Boundary,
        }
    }

    /// `NetworkRequirementsFromProto()`.
    pub fn network_requirements_from_proto(
        network_requirements: protodb::SchedulingNetworkRequirements,
    ) -> NetworkRequirements {
        match network_requirements {
            protodb::SchedulingNetworkRequirements::None => NetworkRequirements::None,
            protodb::SchedulingNetworkRequirements::Optimistic => NetworkRequirements::Optimistic,
            protodb::SchedulingNetworkRequirements::Unmetered => NetworkRequirements::Unmetered,
        }
    }

    /// `NetworkRequirementsToProto()`.
    pub fn network_requirements_to_proto(
        network_requirements: NetworkRequirements,
    ) -> protodb::SchedulingNetworkRequirements {
        match network_requirements {
            NetworkRequirements::None => protodb::SchedulingNetworkRequirements::None,
            NetworkRequirements::Optimistic => protodb::SchedulingNetworkRequirements::Optimistic,
            NetworkRequirements::Unmetered => protodb::SchedulingNetworkRequirements::Unmetered,
        }
    }

    /// `BatteryRequirementsFromProto()`.
    pub fn battery_requirements_from_proto(
        battery_requirements: protodb::SchedulingBatteryRequirements,
    ) -> BatteryRequirements {
        match battery_requirements {
            protodb::SchedulingBatteryRequirements::BatteryInsensitive => {
                BatteryRequirements::BatteryInsensitive
            }
            protodb::SchedulingBatteryRequirements::BatterySensitive => {
                BatteryRequirements::BatterySensitive
            }
            protodb::SchedulingBatteryRequirements::BatteryCharging => {
                BatteryRequirements::BatteryCharging
            }
        }
    }

    /// `BatteryRequirementsToProto()`.
    pub fn battery_requirements_to_proto(
        battery_requirements: BatteryRequirements,
    ) -> protodb::SchedulingBatteryRequirements {
        match battery_requirements {
            BatteryRequirements::BatteryInsensitive => {
                protodb::SchedulingBatteryRequirements::BatteryInsensitive
            }
            BatteryRequirements::BatterySensitive => {
                protodb::SchedulingBatteryRequirements::BatterySensitive
            }
            BatteryRequirements::BatteryCharging => {
                protodb::SchedulingBatteryRequirements::BatteryCharging
            }
        }
    }

    /// `SchedulingPriorityFromProto()`.
    pub fn scheduling_priority_from_proto(priority: protodb::SchedulingPriority) -> Priority {
        match priority {
            protodb::SchedulingPriority::Low => Priority::Low,
            protodb::SchedulingPriority::Normal => Priority::Normal,
            protodb::SchedulingPriority::High => Priority::High,
            protodb::SchedulingPriority::Ui => Priority::Ui,
        }
    }

    /// `SchedulingPriorityToProto()`.
    pub fn scheduling_priority_to_proto(priority: Priority) -> protodb::SchedulingPriority {
        match priority {
            Priority::Low => protodb::SchedulingPriority::Low,
            Priority::Normal => protodb::SchedulingPriority::Normal,
            Priority::High => protodb::SchedulingPriority::High,
            Priority::Ui => protodb::SchedulingPriority::Ui,
        }
    }

    /// `SchedulingParamsFromProto()`.
    pub fn scheduling_params_from_proto(proto: &protodb::SchedulingParams) -> SchedulingParams {
        SchedulingParams {
            cancel_time: time_from_internal_value(proto.cancel_time),
            priority: Self::scheduling_priority_from_proto(proto.priority),
            network_requirements: Self::network_requirements_from_proto(proto.network_requirements),
            battery_requirements: Self::battery_requirements_from_proto(proto.battery_requirements),
            pause_on_navigation: proto.pause_on_navigation,
        }
    }

    /// `SchedulingParamsToProto()`.
    pub fn scheduling_params_to_proto(
        scheduling_params: &SchedulingParams,
        proto: &mut protodb::SchedulingParams,
    ) {
        proto.cancel_time = time_to_internal_value(scheduling_params.cancel_time);
        proto.priority = Self::scheduling_priority_to_proto(scheduling_params.priority);
        proto.network_requirements =
            Self::network_requirements_to_proto(scheduling_params.network_requirements);
        proto.battery_requirements =
            Self::battery_requirements_to_proto(scheduling_params.battery_requirements);
        proto.pause_on_navigation = scheduling_params.pause_on_navigation;
    }

    /// `RequestParamsFromProto()`. The isolation info is not stored in the
    /// proto, so it is left unset.
    pub fn request_params_from_proto(proto: &protodb::RequestParams) -> RequestParams {
        let mut request_params = RequestParams::new();
        request_params.url = parse_gurl(&proto.url);
        request_params.method = proto.method.clone();
        request_params.fetch_error_body = proto.fetch_error_body;
        request_params.require_safety_checks = proto.require_safety_checks;
        request_params.credentials_mode = match proto.credentials_mode {
            Some(mode) => CredentialsMode::from_i32(mode).unwrap_or(CredentialsMode::kInclude),
            None => CredentialsMode::kInclude,
        };
        if let Some(mode) = proto.fetch_request_mode {
            if mode >= 0 && mode <= RequestMode::kMaxValue as i32 {
                if let Some(mode) = RequestMode::from_i32(mode) {
                    request_params.fetch_request_mode = mode;
                }
            }
        }
        for header in &proto.headers {
            request_params
                .request_headers
                .set_header(&header.key, &header.value);
        }
        request_params
    }

    /// `RequestParamsToProto()`.
    pub fn request_params_to_proto(
        request_params: &RequestParams,
        proto: &mut protodb::RequestParams,
    ) {
        proto.url = String::from_utf8_lossy(request_params.url.spec()).into_owned();
        proto.method = request_params.method.clone();
        proto.fetch_error_body = request_params.fetch_error_body;
        proto.require_safety_checks = request_params.require_safety_checks;
        proto.credentials_mode = Some(request_params.credentials_mode as i32);
        proto.fetch_request_mode = Some(request_params.fetch_request_mode as i32);
        // C++: `protodb::RequestHeader* header = proto->add_headers();`, which
        // appends to the headers already in `proto`.
        let mut iter = HeadersIterator::new(&request_params.request_headers);
        while iter.get_next() {
            proto.headers.push(protodb::RequestHeader {
                key: iter.name().to_vec(),
                value: iter.value().to_vec(),
            });
        }
    }

    /// `EntryFromProto()`. The feature state in `features` decides the
    /// background fetch upgrade, as `FeatureList::IsEnabled` does in C++.
    pub fn entry_from_proto(proto: &protodb::Entry, features: &FeatureList) -> Entry {
        let mut entry = Entry {
            guid: proto.guid.clone(),
            client: Self::download_client_from_proto(proto.name_space),
            scheduling_params: Self::scheduling_params_from_proto(&proto.scheduling_params),
            request_params: Self::request_params_from_proto(&proto.request_params),
            ..Entry::default()
        };

        // Upgrade legacy Background Fetch entries to use kCors instead of the
        // default kNavigate mode to enforce proper CORS restrictions upon
        // resumption. This intentionally breaks backwards compatibility for
        // legacy `no-cors` fetches by unconditionally upgrading them to `kCors`,
        // prioritizing security over resumption of existing insecure suspended
        // downloads.
        if features.is_enabled(&BACKGROUND_FETCH_CORS_ENFORCEMENT)
            && entry.client == DownloadClient::BackgroundFetch
            && proto.request_params.fetch_request_mode.is_none()
        {
            entry.request_params.fetch_request_mode = RequestMode::kCors;
        }

        entry.state = Self::request_state_from_proto(proto.state);
        entry.target_file_path = PathBuf::from(OsString::from_vec(proto.target_file_path.clone()));
        entry.create_time = time_from_internal_value(proto.create_time);
        entry.completion_time = time_from_internal_value(proto.completion_time);
        entry.last_cleanup_check_time = time_from_internal_value(proto.last_cleanup_check_time);
        entry.attempt_count = proto.attempt_count;
        entry.resumption_count = proto.resumption_count;
        entry.has_upload_data = proto.has_upload_data;
        // The int32 hash is kept bit for bit in the unsigned field.
        entry.traffic_annotation = MutableNetworkTrafficAnnotationTag {
            unique_id_hash_code: proto.traffic_annotation as u32,
        };
        entry.bytes_downloaded = proto.bytes_downloaded;
        for url in &proto.url_chain {
            entry.url_chain.push(parse_gurl(url));
        }
        if !proto.response_headers.is_empty() {
            entry.response_headers = Some(Rc::new(HttpResponseHeaders::new(
                &RawHeaderDeps,
                &proto.response_headers,
            )));
        }
        entry.did_received_response = proto.did_received_response;
        entry.require_response_headers = proto.require_response_headers;
        for kv in &proto.custom_data {
            entry.custom_data.insert(kv.key.clone(), kv.value.clone());
        }
        entry
    }

    /// `EntryToProto()`.
    pub fn entry_to_proto(entry: &Entry) -> protodb::Entry {
        let mut proto = protodb::Entry {
            guid: entry.guid.clone(),
            name_space: Self::download_client_to_proto(entry.client),
            ..protodb::Entry::default()
        };
        Self::scheduling_params_to_proto(&entry.scheduling_params, &mut proto.scheduling_params);
        Self::request_params_to_proto(&entry.request_params, &mut proto.request_params);
        proto.state = Self::request_state_to_proto(entry.state);
        proto.target_file_path = entry.target_file_path.as_os_str().as_bytes().to_vec();
        proto.create_time = time_to_internal_value(entry.create_time);
        proto.completion_time = time_to_internal_value(entry.completion_time);
        proto.last_cleanup_check_time = time_to_internal_value(entry.last_cleanup_check_time);
        proto.attempt_count = entry.attempt_count;
        proto.resumption_count = entry.resumption_count;
        proto.has_upload_data = entry.has_upload_data;
        proto.traffic_annotation = entry.traffic_annotation.unique_id_hash_code as i32;
        proto.bytes_downloaded = entry.bytes_downloaded;
        for url in &entry.url_chain {
            proto
                .url_chain
                .push(String::from_utf8_lossy(url.spec()).into_owned());
        }
        if let Some(headers) = &entry.response_headers {
            proto.response_headers = headers.raw_headers().to_vec();
        }
        proto.did_received_response = entry.did_received_response;
        proto.require_response_headers = entry.require_response_headers;
        for (key, value) in &entry.custom_data {
            proto.custom_data.push(protodb::CustomData {
                key: key.clone(),
                value: value.clone(),
            });
        }
        proto
    }

    /// `EntryVectorFromProto()`. Takes and returns the vectors by value, where
    /// the C++ passes `unique_ptr`s.
    pub fn entry_vector_from_proto(
        protos: Vec<protodb::Entry>,
        features: &FeatureList,
    ) -> Vec<Entry> {
        protos
            .iter()
            .map(|proto| Self::entry_from_proto(proto, features))
            .collect()
    }

    /// `EntryVectorToProto()`.
    pub fn entry_vector_to_proto(entries: Vec<Entry>) -> Vec<protodb::Entry> {
        entries.iter().map(Self::entry_to_proto).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::download_params::{BatteryRequirements as Battery, NetworkRequirements as Network};
    use crate::entry::State as EntryStateValue;
    use chromium_base::time::Time;
    use chromium_mojom::services::network::public::mojom::fetch_api::CredentialsMode;

    const TEST_URL: &str = "https://www.example.com";

    /// A stand-in for `TRAFFIC_ANNOTATION_FOR_TESTS`: the tests only need a
    /// tag that survives the round trip.
    fn test_annotation() -> MutableNetworkTrafficAnnotationTag {
        MutableNetworkTrafficAnnotationTag {
            unique_id_hash_code: 0x1234_5678,
        }
    }

    /// `test::BuildEntry(client, guid)`.
    fn build_entry(client: DownloadClient, guid: &str) -> Entry {
        Entry {
            client,
            guid: guid.to_owned(),
            request_params: {
                let mut params = RequestParams::new();
                params.url = parse_gurl("https://example.com/download");
                params
            },
            traffic_annotation: test_annotation(),
            ..Entry::default()
        }
    }

    /// `test::BuildEntry` with all of its fields set, as the C++ overload with
    /// its sixteen arguments sets them. `edit` sets the ones that differ.
    fn full_entry(client: DownloadClient, guid: &str, edit: impl FnOnce(&mut Entry)) -> Entry {
        let mut entry = build_entry(client, guid);
        entry.scheduling_params.cancel_time = Time::from_time_t(1_700_000_000);
        entry.scheduling_params.network_requirements = Network::Optimistic;
        entry.scheduling_params.battery_requirements = Battery::BatterySensitive;
        entry.scheduling_params.priority = Priority::High;
        entry.request_params.url = parse_gurl(TEST_URL);
        entry.request_params.method = "GET".to_owned();
        entry.state = EntryStateValue::Active;
        entry.target_file_path = PathBuf::from("/test/xyz");
        entry.create_time = Time::from_time_t(1_700_000_001);
        entry.completion_time = Time::from_time_t(1_700_000_002);
        entry.last_cleanup_check_time = Time::from_time_t(1_700_000_003);
        entry.bytes_downloaded = 1024;
        entry.attempt_count = 3;
        entry.resumption_count = 8;
        entry.url_chain = vec![parse_gurl(TEST_URL), parse_gurl(TEST_URL)];
        entry.response_headers = Some(Rc::new(HttpResponseHeaders::new(
            &RawHeaderDeps,
            b"HTTP/1.1 200 OK\nContent-type: text/html\n\n",
        )));
        entry.did_received_response = true;
        edit(&mut entry);
        entry
    }

    /// `test::CompareEntryList`: the two lists hold the same entries in any
    /// order.
    fn is_permutation(expected: &[Entry], actual: &[Entry]) -> bool {
        if expected.len() != actual.len() {
            return false;
        }
        let mut used = vec![false; actual.len()];
        expected.iter().all(|wanted| {
            let found = actual
                .iter()
                .enumerate()
                .position(|(index, entry)| !used[index] && entry == wanted);
            match found {
                Some(index) => {
                    if let Some(slot) = used.get_mut(index) {
                        *slot = true;
                    }
                    true
                }
                None => false,
            }
        })
    }

    #[test]
    fn state_conversion() {
        let states = [
            EntryStateValue::New,
            EntryStateValue::Available,
            EntryStateValue::Active,
            EntryStateValue::Paused,
            EntryStateValue::Complete,
        ];
        for state in states {
            assert_eq!(
                state,
                ProtoConversions::request_state_from_proto(
                    ProtoConversions::request_state_to_proto(state)
                )
            );
        }
    }

    #[test]
    fn download_client_conversion() {
        let clients = [
            DownloadClient::Invalid,
            DownloadClient::Test,
            DownloadClient::Test2,
            DownloadClient::Boundary,
        ];
        for client in clients {
            assert_eq!(
                client,
                ProtoConversions::download_client_from_proto(
                    ProtoConversions::download_client_to_proto(client)
                )
            );
        }
    }

    #[test]
    fn network_requirements_conversion() {
        let values = [Network::None, Network::Optimistic, Network::Unmetered];
        for value in values {
            assert_eq!(
                value,
                ProtoConversions::network_requirements_from_proto(
                    ProtoConversions::network_requirements_to_proto(value)
                )
            );
        }
    }

    #[test]
    fn battery_requirements_conversion() {
        let values = [
            Battery::BatteryInsensitive,
            Battery::BatterySensitive,
            Battery::BatteryCharging,
        ];
        for value in values {
            assert_eq!(
                value,
                ProtoConversions::battery_requirements_from_proto(
                    ProtoConversions::battery_requirements_to_proto(value)
                )
            );
        }
    }

    #[test]
    fn scheduling_priority_conversion() {
        let values = [
            Priority::Low,
            Priority::Normal,
            Priority::High,
            Priority::Ui,
            Priority::DEFAULT,
        ];
        for value in values {
            assert_eq!(
                value,
                ProtoConversions::scheduling_priority_from_proto(
                    ProtoConversions::scheduling_priority_to_proto(value)
                )
            );
        }
    }

    #[test]
    fn scheduling_params_conversion() {
        let expected = SchedulingParams {
            cancel_time: Time::from_time_t(1_700_000_000),
            priority: Priority::DEFAULT,
            network_requirements: Network::Optimistic,
            battery_requirements: Battery::BatterySensitive,
            pause_on_navigation: true,
        };
        let mut proto = protodb::SchedulingParams::default();
        ProtoConversions::scheduling_params_to_proto(&expected, &mut proto);
        let actual = ProtoConversions::scheduling_params_from_proto(&proto);
        assert_eq!(expected.cancel_time, actual.cancel_time);
        assert_eq!(Priority::DEFAULT, actual.priority);
        assert_eq!(Network::Optimistic, actual.network_requirements);
        assert_eq!(Battery::BatterySensitive, actual.battery_requirements);
        assert!(actual.pause_on_navigation);
    }

    #[test]
    fn request_params_with_headers_conversion() {
        let mut expected = RequestParams::new();
        expected.url = parse_gurl(TEST_URL);
        expected.method = "GET".to_owned();
        expected.fetch_error_body = true;
        expected.require_safety_checks = false;
        expected.credentials_mode = CredentialsMode::kInclude;
        expected.request_headers.set_header(b"key1", b"value1");
        expected.request_headers.set_header(b"key2", b"value2");

        let mut proto = protodb::RequestParams::default();
        ProtoConversions::request_params_to_proto(&expected, &mut proto);
        let actual = ProtoConversions::request_params_from_proto(&proto);

        assert_eq!(expected.url.spec(), actual.url.spec());
        assert_eq!(expected.method, actual.method);
        assert_eq!(expected.fetch_error_body, actual.fetch_error_body);
        assert_eq!(expected.require_safety_checks, actual.require_safety_checks);
        assert_eq!(expected.credentials_mode, actual.credentials_mode);
        assert_eq!(
            actual.request_headers.get_header(b"key1"),
            Some(b"value1".to_vec())
        );
        assert_eq!(
            actual.request_headers.get_header(b"key2"),
            Some(b"value2".to_vec())
        );
        assert_eq!(
            expected.request_headers.to_bytes(),
            actual.request_headers.to_bytes()
        );
    }

    #[test]
    fn request_params_with_missing_credentials_mode() {
        let mut expected = RequestParams::new();
        expected.url = parse_gurl(TEST_URL);
        expected.method = "GET".to_owned();
        let mut proto = protodb::RequestParams::default();
        ProtoConversions::request_params_to_proto(&expected, &mut proto);
        let actual = ProtoConversions::request_params_from_proto(&proto);
        assert_eq!(expected.credentials_mode, CredentialsMode::kInclude);
        assert_eq!(actual.credentials_mode, CredentialsMode::kInclude);
    }

    #[test]
    fn entry_conversion() {
        let features = FeatureList::default();
        let expected = build_entry(DownloadClient::Test, "4b8c3b2e-0000-4000-8000-000000000001");
        let actual = ProtoConversions::entry_from_proto(
            &ProtoConversions::entry_to_proto(&expected),
            &features,
        );
        assert!(expected == actual);

        let expected = full_entry(
            DownloadClient::Test,
            "4b8c3b2e-0000-4000-8000-000000000002",
            |entry| {
                entry.custom_data.insert(b"k".to_vec(), b"v".to_vec());
            },
        );
        let actual = ProtoConversions::entry_from_proto(
            &ProtoConversions::entry_to_proto(&expected),
            &features,
        );
        assert!(expected == actual);
    }

    #[test]
    fn entry_vector_conversion() {
        let features = FeatureList::default();
        let expected = vec![
            build_entry(DownloadClient::Test, "guid-1"),
            build_entry(DownloadClient::Test2, "guid-2"),
            full_entry(DownloadClient::Test, "guid-3", |entry| {
                entry.attempt_count = 2;
            }),
        ];
        let protos = ProtoConversions::entry_vector_to_proto(expected.clone());
        let actual = ProtoConversions::entry_vector_from_proto(protos, &features);
        assert!(is_permutation(&expected, &actual));
    }

    #[test]
    fn background_fetch_without_mode_is_upgraded_to_cors() {
        let mut entry = build_entry(DownloadClient::BackgroundFetch, "bf");
        entry.request_params.fetch_request_mode = RequestMode::kNavigate;
        let mut proto = ProtoConversions::entry_to_proto(&entry);
        proto.request_params.fetch_request_mode = None;
        let upgraded = ProtoConversions::entry_from_proto(&proto, &FeatureList::default());
        assert_eq!(
            upgraded.request_params.fetch_request_mode,
            RequestMode::kCors
        );
    }

    #[test]
    fn request_params_to_proto_appends_headers() {
        let mut params = RequestParams::new();
        params.url = parse_gurl(TEST_URL);
        params.request_headers.set_header(b"key1", b"value1");
        let mut proto = protodb::RequestParams {
            headers: vec![protodb::RequestHeader {
                key: b"existing".to_vec(),
                value: b"kept".to_vec(),
            }],
            ..protodb::RequestParams::default()
        };
        ProtoConversions::request_params_to_proto(&params, &mut proto);
        assert_eq!(proto.headers.len(), 2);
        assert_eq!(proto.headers[0].key, b"existing".to_vec());
        assert_eq!(proto.headers[1].key, b"key1".to_vec());
        assert_eq!(proto.headers[1].value, b"value1".to_vec());
    }
}
