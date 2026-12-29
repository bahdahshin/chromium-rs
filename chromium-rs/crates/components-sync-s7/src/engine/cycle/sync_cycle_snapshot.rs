// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/cycle/sync_cycle_snapshot.h` and `.cc`.

use chromium_base::strings::base64_encode;
use chromium_base::time::{Time, TimeDelta};
use chromium_base::value::{Dict, Value};
use chromium_proto::components::sync::protocol::sync_enums::SyncEnums_GetUpdatesOrigin;
use components_sync_s4::engine::cycle::model_neutral_state::ModelNeutralState;
use components_sync_s8::proto_enum_conversions::ProtoEnumToString;

use crate::base::progress_marker_map::{progress_marker_map_to_value_dict, ProgressMarkerMap};
use crate::pretty_json::write_pretty_json;

/// The text that the C++ takes from ICU: a narrow duration and a short date and
/// time with the time zone. The caller supplies it, since this crate has no
/// ICU.
pub trait SnapshotTextFormatter {
    /// `base::TimeDurationFormat` with `DURATION_WIDTH_NARROW`.
    fn format_time_delta(&self, delta: TimeDelta) -> String;
    /// `base::TimeFormatShortDateAndTimeWithTimeZone`.
    fn format_short_date_and_time_with_time_zone(&self, time: Time) -> String;
}

/// `SyncCycleSnapshot`: what the sync cycle did, for the debug views.
#[derive(Clone, Debug, Default)]
pub struct SyncCycleSnapshot {
    birthday: String,
    /// The bag of chips is binary, and it is base64-encoded in [`Self::to_value`].
    bag_of_chips: Vec<u8>,
    model_neutral_state: ModelNeutralState,
    download_progress_markers: ProgressMarkerMap,
    is_silenced: bool,
    num_server_conflicts: i32,
    notifications_enabled: bool,
    sync_start_time: Time,
    poll_finish_time: Time,
    get_updates_origin: SyncEnums_GetUpdatesOrigin,
    poll_interval: TimeDelta,
    has_remaining_local_changes: bool,
    is_initialized: bool,
}

impl SyncCycleSnapshot {
    /// `SyncCycleSnapshot::SyncCycleSnapshot()` with no values: the snapshot is
    /// not initialized.
    pub fn new() -> Self {
        Self::default()
    }

    /// `SyncCycleSnapshot(...)`: a snapshot that is initialized.
    #[allow(clippy::too_many_arguments)]
    pub fn with_values(
        birthday: String,
        bag_of_chips: Vec<u8>,
        model_neutral_state: ModelNeutralState,
        download_progress_markers: ProgressMarkerMap,
        is_silenced: bool,
        num_server_conflicts: i32,
        notifications_enabled: bool,
        sync_start_time: Time,
        poll_finish_time: Time,
        get_updates_origin: SyncEnums_GetUpdatesOrigin,
        poll_interval: TimeDelta,
        has_remaining_local_changes: bool,
    ) -> Self {
        SyncCycleSnapshot {
            birthday,
            bag_of_chips,
            model_neutral_state,
            download_progress_markers,
            is_silenced,
            num_server_conflicts,
            notifications_enabled,
            sync_start_time,
            poll_finish_time,
            get_updates_origin,
            poll_interval,
            has_remaining_local_changes,
            is_initialized: true,
        }
    }

    /// `SyncCycleSnapshot::ToValue`.
    pub fn to_value(&self, formatter: &dyn SnapshotTextFormatter) -> Dict {
        let state = &self.model_neutral_state;
        let mut dict = Dict::new();
        let mut set = |key: &str, value: Value| {
            dict.insert(key.to_string(), value);
        };
        set("birthday", Value::String(self.birthday.clone()));
        set(
            "bagOfChips",
            Value::String(base64_encode(&self.bag_of_chips)),
        );
        set(
            "numSuccessfulCommits",
            Value::Int(state.num_successful_commits),
        );
        set(
            "numSuccessfulBookmarkCommits",
            Value::Int(state.num_successful_bookmark_commits),
        );
        set(
            "numUpdatesDownloadedTotal",
            Value::Int(state.num_updates_downloaded_total),
        );
        set(
            "numTombstoneUpdatesDownloadedTotal",
            Value::Int(state.num_tombstone_updates_downloaded_total),
        );
        set(
            "downloadProgressMarkers",
            Value::Dict(progress_marker_map_to_value_dict(
                &self.download_progress_markers,
            )),
        );
        set("isSilenced", Value::Bool(self.is_silenced));
        set("numServerConflicts", Value::Int(self.num_server_conflicts));
        set(
            "getUpdatesOrigin",
            Value::String(self.get_updates_origin.proto_enum_to_string().to_string()),
        );
        set(
            "notificationsEnabled",
            Value::Bool(self.notifications_enabled),
        );
        set(
            "hasRemainingLocalChanges",
            Value::Bool(self.has_remaining_local_changes),
        );
        set(
            "poll_interval",
            Value::String(formatter.format_time_delta(self.poll_interval)),
        );
        set(
            "poll_finish_time",
            Value::String(
                formatter.format_short_date_and_time_with_time_zone(self.poll_finish_time),
            ),
        );
        dict
    }

    /// `SyncCycleSnapshot::ToString`: the value, pretty-printed. As in the C++,
    /// the text ends with a line break.
    pub fn to_string_pretty(&self, formatter: &dyn SnapshotTextFormatter) -> String {
        let mut json = String::new();
        write_pretty_json(&Value::Dict(self.to_value(formatter)), 0, &mut json);
        json.push('\n');
        json
    }

    /// `SyncCycleSnapshot::birthday`.
    pub fn birthday(&self) -> &str {
        &self.birthday
    }

    /// `SyncCycleSnapshot::bag_of_chips`.
    pub fn bag_of_chips(&self) -> &[u8] {
        &self.bag_of_chips
    }

    /// `SyncCycleSnapshot::model_neutral_state`.
    pub fn model_neutral_state(&self) -> &ModelNeutralState {
        &self.model_neutral_state
    }

    /// `SyncCycleSnapshot::download_progress_markers`.
    pub fn download_progress_markers(&self) -> &ProgressMarkerMap {
        &self.download_progress_markers
    }

    /// `SyncCycleSnapshot::is_silenced`.
    pub fn is_silenced(&self) -> bool {
        self.is_silenced
    }

    /// `SyncCycleSnapshot::num_server_conflicts`.
    pub fn num_server_conflicts(&self) -> i32 {
        self.num_server_conflicts
    }

    /// `SyncCycleSnapshot::notifications_enabled`.
    pub fn notifications_enabled(&self) -> bool {
        self.notifications_enabled
    }

    /// `SyncCycleSnapshot::sync_start_time`.
    pub fn sync_start_time(&self) -> Time {
        self.sync_start_time
    }

    /// `SyncCycleSnapshot::poll_finish_time`.
    pub fn poll_finish_time(&self) -> Time {
        self.poll_finish_time
    }

    /// `SyncCycleSnapshot::get_updates_origin`.
    pub fn get_updates_origin(&self) -> SyncEnums_GetUpdatesOrigin {
        self.get_updates_origin
    }

    /// `SyncCycleSnapshot::poll_interval`.
    pub fn poll_interval(&self) -> TimeDelta {
        self.poll_interval
    }

    /// `SyncCycleSnapshot::has_remaining_local_changes`.
    pub fn has_remaining_local_changes(&self) -> bool {
        self.has_remaining_local_changes
    }

    /// `SyncCycleSnapshot::is_initialized`.
    pub fn is_initialized(&self) -> bool {
        self.is_initialized
    }
}

#[cfg(test)]
mod tests {
    use chromium_base::time::Time;
    use components_sync_base_2::DataType;

    use super::*;

    /// The formatter of the tests. It writes the English (US) narrow form of
    /// the durations that the test uses, as ICU does for `en_US`.
    struct EnglishFormatter;

    impl SnapshotTextFormatter for EnglishFormatter {
        fn format_time_delta(&self, delta: TimeDelta) -> String {
            let minutes = (delta.in_secs_f64() / 60.0).round() as i64;
            format!("{}h {}m", minutes / 60, minutes % 60)
        }
        fn format_short_date_and_time_with_time_zone(&self, _time: Time) -> String {
            String::from("1/1/70, 12:00 AM UTC")
        }
    }

    #[test]
    fn sync_cycle_snapshot_to_value() {
        let model_neutral = ModelNeutralState {
            num_successful_commits: 5,
            num_successful_bookmark_commits: 10,
            num_updates_downloaded_total: 100,
            num_tombstone_updates_downloaded_total: 200,
            ..Default::default()
        };
        let mut download_progress_markers = ProgressMarkerMap::new();
        download_progress_markers.insert(DataType::Bookmarks, b"\xef\xb7\xa4".to_vec());
        download_progress_markers.insert(DataType::Apps, b"apps".to_vec());
        let expected_markers = progress_marker_map_to_value_dict(&download_progress_markers);

        let snapshot = SyncCycleSnapshot::with_values(
            String::from("test_birthday"),
            b"bagofchips\x01".to_vec(),
            model_neutral.clone(),
            download_progress_markers,
            true,
            1057,
            false,
            Time::from_origin(TimeDelta::from_secs(1_000_000)),
            Time::from_origin(TimeDelta::from_secs(1_000_000)),
            SyncEnums_GetUpdatesOrigin::UNKNOWN_ORIGIN,
            TimeDelta::from_secs_f64(30.0 * 60.0),
            false,
        );
        let dict = snapshot.to_value(&EnglishFormatter);

        assert_eq!(dict.len(), 14);
        let expected: [(&str, Value); 13] = [
            ("birthday", Value::String(String::from("test_birthday"))),
            (
                "bagOfChips",
                Value::String(String::from("YmFnb2ZjaGlwcwE=")),
            ),
            ("numSuccessfulCommits", Value::Int(5)),
            ("numSuccessfulBookmarkCommits", Value::Int(10)),
            ("numUpdatesDownloadedTotal", Value::Int(100)),
            ("numTombstoneUpdatesDownloadedTotal", Value::Int(200)),
            ("downloadProgressMarkers", Value::Dict(expected_markers)),
            ("isSilenced", Value::Bool(true)),
            ("numServerConflicts", Value::Int(1057)),
            ("notificationsEnabled", Value::Bool(false)),
            ("hasRemainingLocalChanges", Value::Bool(false)),
            ("poll_interval", Value::String(String::from("0h 30m"))),
            (
                "getUpdatesOrigin",
                Value::String(String::from("UNKNOWN_ORIGIN")),
            ),
        ];
        for (key, value) in expected {
            assert_eq!(dict.get(key), Some(&value), "key {key}");
        }
        // The time zone depends on the machine, so only its existence is checked.
        assert!(dict.contains_key("poll_finish_time"));
    }

    #[test]
    fn to_string_pretty_has_the_json_writer_layout() {
        let snapshot = SyncCycleSnapshot::with_values(
            String::new(),
            Vec::new(),
            ModelNeutralState::default(),
            ProgressMarkerMap::new(),
            false,
            0,
            false,
            Time::from_origin(TimeDelta::from_secs(0)),
            Time::from_origin(TimeDelta::from_secs(0)),
            SyncEnums_GetUpdatesOrigin::UNKNOWN_ORIGIN,
            TimeDelta::from_secs(0),
            false,
        );
        let text = snapshot.to_string_pretty(&EnglishFormatter);
        // An empty dictionary is a line break and the indent of its level before
        // the closing brace. The text ends with a line break.
        assert!(text.starts_with("{\n   \"bagOfChips\": \"\",\n   \"birthday\": \"\",\n"));
        assert!(text.contains("   \"downloadProgressMarkers\": {\n   },\n"));
        assert!(text.ends_with("\n   \"poll_interval\": \"0h 0m\"\n}\n"));
    }

    #[test]
    fn new_snapshot_is_not_initialized() {
        let snapshot = SyncCycleSnapshot::new();
        assert!(!snapshot.is_initialized());
        assert!(!snapshot.is_silenced());
        assert_eq!(snapshot.num_server_conflicts(), 0);
    }
}
