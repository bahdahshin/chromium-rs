// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/feed/core/v2/prefs.h` and `prefs.cc`.
//!
//! The C++ functions take a `PrefService&`, which is `&PrefService` here, since
//! the methods of the pref service take `&self`.

use chromium_base::time::Time;
use chromium_base::token::{SystemRandom, UnguessableToken};
use chromium_base::value::{List, Value};
use components_feed_s1::types::{
    persistent_metrics_data_from_dict, persistent_metrics_data_to_dict, PersistentMetricsData,
};
use components_metrics_s2::feed::core::common::pref_names::{
    CLIENT_INSTANCE_ID, DEBUG_STREAM_DATA, METRICS_DATA, REQUEST_SCHEDULE,
    THROTTLER_LAST_REQUEST_TIME, THROTTLER_REQUEST_COUNT_LIST_PREF_NAME,
};
use components_prefs_s2::pref_service::PrefService;
use components_signin_s6::types::{
    deserialize_debug_stream_data, serialize_debug_stream_data, DebugStreamData,
};

use crate::scheduling::{request_schedule_from_dict, request_schedule_to_dict, RequestSchedule};

/// `prefs::GetThrottlerRequestCounts`. A list entry that is not an int reads as 0.
pub fn get_throttler_request_counts(pref_service: &PrefService) -> Vec<i32> {
    let value_list: List = pref_service.get_list(THROTTLER_REQUEST_COUNT_LIST_PREF_NAME);
    value_list
        .iter()
        .map(|value| match value {
            Value::Int(count) => *count,
            _ => 0,
        })
        .collect()
}

/// `prefs::SetThrottlerRequestCounts`.
pub fn set_throttler_request_counts(request_counts: &[i32], pref_service: &PrefService) {
    let value_list: List = request_counts
        .iter()
        .map(|&count| Value::Int(count))
        .collect();
    pref_service.set_list(THROTTLER_REQUEST_COUNT_LIST_PREF_NAME, value_list);
}

/// `prefs::GetLastRequestTime`.
pub fn get_last_request_time(pref_service: &PrefService) -> Time {
    pref_service.get_time(THROTTLER_LAST_REQUEST_TIME)
}

/// `prefs::SetLastRequestTime`.
pub fn set_last_request_time(request_time: Time, pref_service: &PrefService) {
    pref_service.set_time(THROTTLER_LAST_REQUEST_TIME, request_time);
}

/// `prefs::GetDebugStreamData`. Gives the default data when the stored text
/// does not deserialize.
pub fn get_debug_stream_data(pref_service: &PrefService) -> DebugStreamData {
    deserialize_debug_stream_data(&pref_service.get_string(DEBUG_STREAM_DATA)).unwrap_or_default()
}

/// `prefs::SetDebugStreamData`.
pub fn set_debug_stream_data(data: &DebugStreamData, pref_service: &PrefService) {
    pref_service.set_string(DEBUG_STREAM_DATA, &serialize_debug_stream_data(data));
}

/// `prefs::SetRequestSchedule`.
pub fn set_request_schedule(schedule: &RequestSchedule, pref_service: &PrefService) {
    pref_service.set_dict(REQUEST_SCHEDULE, request_schedule_to_dict(schedule));
}

/// `prefs::GetRequestSchedule`.
pub fn get_request_schedule(pref_service: &PrefService) -> RequestSchedule {
    request_schedule_from_dict(&pref_service.get_dict(REQUEST_SCHEDULE))
}

/// `prefs::SetPersistentMetricsData`.
pub fn set_persistent_metrics_data(data: &PersistentMetricsData, pref_service: &PrefService) {
    pref_service.set_dict(METRICS_DATA, persistent_metrics_data_to_dict(data));
}

/// `prefs::GetPersistentMetricsData`.
pub fn get_persistent_metrics_data(pref_service: &PrefService) -> PersistentMetricsData {
    persistent_metrics_data_from_dict(&pref_service.get_dict(METRICS_DATA))
}

/// `prefs::GetClientInstanceId`. Creates a random ID and stores it when none is
/// stored yet.
pub fn get_client_instance_id(pref_service: &PrefService) -> String {
    let id = pref_service.get_string(CLIENT_INSTANCE_ID);
    if !id.is_empty() {
        return id;
    }
    let id = UnguessableToken::create(&SystemRandom).token().to_string();
    pref_service.set_string(CLIENT_INSTANCE_ID, &id);
    id
}

/// `prefs::ClearClientInstanceId`.
pub fn clear_client_instance_id(pref_service: &PrefService) {
    pref_service.clear_pref(CLIENT_INSTANCE_ID);
}
