// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Types of the bulk pinning manager: its stages, its progress, the stable
//! item ID, and the text forms that the C++ prints in logs.

use chromium_base::metrics::Histograms;
use chromium_base::time::TimeDelta;

use crate::mojom::DocsOfflineEnableStatus;

/// The UMA histogram that records the source that enabled bulk pinning.
pub const ENABLED_SOURCE_HISTOGRAM: &str = "FileBrowser.GoogleDrive.BulkPinning.Enabled.Source";

/// Where the request to enable bulk pinning came from. The values are logged to
/// UMA, so they must not be renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum BulkPinningEnabledSource {
    Banner = 0,
    SystemSettings = 1,
    DriveInternal = 2,
    Choobe = 3,
}

/// `RecordBulkPinningEnabledSource`.
pub fn record_bulk_pinning_enabled_source(
    histograms: &Histograms,
    source: BulkPinningEnabledSource,
) {
    histograms.record(ENABLED_SOURCE_HISTOGRAM, source as i64);
}

/// The stage of the bulk pinning process. The values are the mojom ordinals.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(i32)]
pub enum Stage {
    /// Initial stage.
    #[default]
    Stopped = 0,
    /// Paused because of unfavorable network conditions.
    PausedOffline = 1,
    /// Paused because of battery saving mode.
    PausedBatterySaver = 2,
    /// In-progress stages.
    GettingFreeSpace = 3,
    ListingFiles = 4,
    Syncing = 5,
    /// Final success stage.
    Success = 6,
    /// Final error stages.
    NotEnoughSpace = 7,
    CannotGetFreeSpace = 8,
    CannotListFiles = 9,
    CannotEnableDocsOffline = 10,
}

/// `ToString(Stage)`: the name of the stage, without its `k` prefix.
pub fn stage_to_string(stage: Stage) -> &'static str {
    match stage {
        Stage::Stopped => "Stopped",
        Stage::PausedOffline => "PausedOffline",
        Stage::PausedBatterySaver => "PausedBatterySaver",
        Stage::GettingFreeSpace => "GettingFreeSpace",
        Stage::ListingFiles => "ListingFiles",
        Stage::Syncing => "Syncing",
        Stage::Success => "Success",
        Stage::NotEnoughSpace => "NotEnoughSpace",
        Stage::CannotGetFreeSpace => "CannotGetFreeSpace",
        Stage::CannotListFiles => "CannotListFiles",
        Stage::CannotEnableDocsOffline => "CannotEnableDocsOffline",
    }
}

/// `IsError`: whether the stage is a final error stage.
pub fn is_error(stage: Stage) -> bool {
    matches!(
        stage,
        Stage::NotEnoughSpace
            | Stage::CannotGetFreeSpace
            | Stage::CannotListFiles
            | Stage::CannotEnableDocsOffline
    )
}

/// `InProgress`: whether the stage is one that is running.
pub fn in_progress(stage: Stage) -> bool {
    matches!(
        stage,
        Stage::GettingFreeSpace | Stage::ListingFiles | Stage::Syncing
    )
}

/// `IsPaused`: whether the stage is a pause.
pub fn is_paused(stage: Stage) -> bool {
    matches!(stage, Stage::PausedOffline | Stage::PausedBatterySaver)
}

/// `IsPausedOrInProgress`.
pub fn is_paused_or_in_progress(stage: Stage) -> bool {
    in_progress(stage) || is_paused(stage)
}

/// `IsSuccessfulDocsOfflineEnablement`.
pub fn is_successful_docs_offline_enablement(status: DocsOfflineEnableStatus) -> bool {
    matches!(
        status,
        DocsOfflineEnableStatus::Success
            | DocsOfflineEnableStatus::AlreadyEnabled
            | DocsOfflineEnableStatus::OfflineEligible
    )
}

/// The stable ID that DriveFS gives an item. `Id::NONE` is the ID of nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Id(pub i64);

impl Id {
    pub const NONE: Id = Id(0);
}

/// The speed tracker of `file_manager::Speedometer`.
/// That class is not in this slice, so the caller supplies it.
pub trait Speedometer {
    /// Sets the number of bytes expected in total.
    fn set_total_bytes(&mut self, total_bytes: i64);
    /// Adds a sample of the bytes done so far. Returns true if it was used.
    fn update(&mut self, bytes: i64) -> bool;
    /// The projected time left. `TimeDelta::MAX` when there are not enough samples.
    fn remaining_time(&self) -> TimeDelta;
}

/// The state of the setup, reported to observers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Progress {
    /// Free bytes on the stateful partition.
    pub free_space: i64,
    /// Estimated extra bytes needed to store the files to pin. Pessimistic, as
    /// each file takes whole fixed-size blocks.
    pub required_space: i64,
    /// Bytes that must be downloaded to pin the files.
    pub bytes_to_pin: i64,
    /// Bytes downloaded so far.
    pub pinned_bytes: i64,
    /// Total number of files to pin.
    pub files_to_pin: i32,
    /// Number of pinned and downloaded files so far.
    pub pinned_files: i32,
    /// Number of errors so far.
    pub failed_files: i32,
    /// Number of files being synced right now.
    pub syncing_files: i32,
    /// Number of skipped items (files, directories and shortcuts).
    pub skipped_items: i32,
    /// Number of broken shortcuts found while listing.
    pub broken_shortcuts: i32,
    /// Numbers of items, directories, files, hosted documents and shortcuts
    /// found while listing.
    pub listed_items: i32,
    pub listed_dirs: i32,
    pub listed_files: i32,
    pub listed_docs: i32,
    pub listed_shortcuts: i32,
    /// Events from DriveFS that were new, and that were duplicates.
    pub useful_events: i32,
    pub duplicated_events: i32,
    /// Search queries started, and currently active, and the most active at once.
    pub total_queries: i32,
    pub active_queries: i32,
    pub max_active_queries: i32,
    /// Stage of the setup process.
    pub stage: Stage,
    /// Time spent listing items, and pinning files.
    pub time_spent_listing_items: TimeDelta,
    pub time_spent_pinning_files: TimeDelta,
    /// Estimated time left to pin and cache all the files.
    pub remaining_time: TimeDelta,
    /// Whether to pin files, or only to check the space needed.
    pub should_pin: bool,
    /// Whether the queue of items to track has ever been emptied.
    pub emptied_queue: bool,
}

impl Default for Progress {
    fn default() -> Self {
        Self {
            free_space: 0,
            required_space: 0,
            bytes_to_pin: 0,
            pinned_bytes: 0,
            files_to_pin: 0,
            pinned_files: 0,
            failed_files: 0,
            syncing_files: 0,
            skipped_items: 0,
            broken_shortcuts: 0,
            listed_items: 0,
            listed_dirs: 0,
            listed_files: 0,
            listed_docs: 0,
            listed_shortcuts: 0,
            useful_events: 0,
            duplicated_events: 0,
            total_queries: 0,
            active_queries: 0,
            max_active_queries: 0,
            stage: Stage::Stopped,
            time_spent_listing_items: TimeDelta::ZERO,
            time_spent_pinning_files: TimeDelta::ZERO,
            remaining_time: TimeDelta::MAX,
            should_pin: true,
            emptied_queue: false,
        }
    }
}

impl Progress {
    /// `HasEnoughFreeSpace`: whether the required space, with a 2 GiB margin,
    /// fits in the free space.
    pub fn has_enough_free_space(&self) -> bool {
        // The free space should not go below this limit.
        let margin: i64 = 2 << 30;
        self.required_space.wrapping_add(margin) <= self.free_space
    }

    /// `IsError` of the current stage.
    pub fn is_error(&self) -> bool {
        is_error(self.stage)
    }
}

/// Formats a number with a comma every three digits, as `NiceNum` does.
pub fn nice_num(value: i64) -> String {
    let digits = value.unsigned_abs().to_string();
    let mut grouped = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    if value < 0 {
        format!("-{grouped}")
    } else {
        grouped
    }
}

/// `operator<<(HumanReadableSize)`: a size in bytes, for people to read.
pub fn human_readable_size(size: i64) -> String {
    if size == 0 {
        return "zilch".to_owned();
    }
    let mut out = String::new();
    let mut i = size;
    if i < 0 {
        out.push('-');
        i = i.wrapping_neg();
    }
    out.push_str(&format!("{} bytes", nice_num(i)));
    if i < 1024 {
        return out;
    }

    let mut d = i as f64 / 1024.0;
    let units = ['K', 'M', 'G', 'T'];
    let mut index = 0;
    while d >= 1024.0 && index < units.len() {
        d /= 1024.0;
        index += 1;
    }
    // Past the last unit, C++ prints the terminating NUL. Print nothing instead.
    let unit = units.get(index).copied();
    out.push_str(&format!(" ({} ", format_significant(d, 4)));
    if let Some(unit) = unit {
        out.push(unit);
    }
    out.push(')');
    out
}

/// Formats like `%.4g` with the default C++ stream: `digits` significant
/// digits, with trailing zeros removed.
fn format_significant(value: f64, digits: i32) -> String {
    if value == 0.0 {
        return "0".to_owned();
    }
    let exponent = value.abs().log10().floor() as i32;
    let decimals = (digits - 1 - exponent).max(0) as usize;
    let text = format!("{value:.decimals$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

/// `ToString(TimeDelta)`: a duration for people to read.
pub fn time_delta_to_string(delta: TimeDelta) -> String {
    if delta.is_infinite() {
        return "🤔".to_owned();
    }
    let ms = delta.in_micros() as f64 / 1000.0;
    if ms < 1000.0 {
        return format!("{ms:.0} ms");
    }
    let seconds = ms / 1000.0;
    if seconds < 60.0 {
        return format!("{seconds:.1} seconds");
    }
    let minutes = seconds / 60.0;
    if minutes < 60.0 {
        return format!("{minutes:.1} minutes");
    }
    let hours = minutes / 60.0;
    format!("{hours:.1} hours")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nice_num_groups_digits() {
        assert_eq!(nice_num(0), "0");
        assert_eq!(nice_num(999), "999");
        assert_eq!(nice_num(1000), "1,000");
        assert_eq!(nice_num(1234567), "1,234,567");
        assert_eq!(nice_num(-1234), "-1,234");
    }

    #[test]
    fn human_readable_size_units() {
        assert_eq!(human_readable_size(0), "zilch");
        assert_eq!(human_readable_size(1023), "1,023 bytes");
        assert_eq!(human_readable_size(1024), "1,024 bytes (1 K)");
        assert_eq!(human_readable_size(-1024), "-1,024 bytes (1 K)");
        assert_eq!(human_readable_size(3 << 30), "3,221,225,472 bytes (3 G)");
        assert_eq!(human_readable_size(1536), "1,536 bytes (1.5 K)");
    }

    #[test]
    fn enough_free_space_keeps_a_2_gib_margin() {
        let margin = 2_i64 << 30;
        let mut progress = Progress {
            required_space: 1000,
            free_space: 1000 + margin,
            ..Progress::default()
        };
        assert!(progress.has_enough_free_space());
        progress.free_space -= 1;
        assert!(!progress.has_enough_free_space());
    }

    #[test]
    fn stage_classes() {
        assert!(in_progress(Stage::Syncing));
        assert!(!in_progress(Stage::Success));
        assert!(is_paused(Stage::PausedBatterySaver));
        assert!(is_error(Stage::NotEnoughSpace));
        assert!(!is_error(Stage::Stopped));
        assert_eq!(stage_to_string(Stage::NotEnoughSpace), "NotEnoughSpace");
    }

    #[test]
    fn time_delta_units() {
        assert_eq!(time_delta_to_string(TimeDelta::from_millis(250)), "250 ms");
        assert_eq!(
            time_delta_to_string(TimeDelta::from_secs(90)),
            "1.5 minutes"
        );
        assert_eq!(
            time_delta_to_string(TimeDelta::from_secs(30)),
            "30.0 seconds"
        );
        assert_eq!(
            time_delta_to_string(TimeDelta::from_minutes(90)),
            "1.5 hours"
        );
        assert_eq!(time_delta_to_string(TimeDelta::MAX), "🤔");
    }
}
