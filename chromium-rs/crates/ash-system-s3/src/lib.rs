// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of these C++ files:
//!
//! - `ash/system/bluetooth/hid_preserving_controller/hid_preserving_bluetooth_metrics`
//! - `ash/system/diagnostics/keyboard_input_log`
//! - `ash/system/extended_updates/extended_updates_metrics`
//! - `ash/system/focus_mode/focus_mode_retry_util`
//! - `ash/system/focus_mode/sounds/soundscape/playlist_tracker`
//! - `ash/system/input_device_settings/settings_updated_metrics_info`
//! - `ash/system/power/power_button_menu_metrics_type`
//! - `ash/system/time/local_time_converter`
//! - `ash/system/time/time_of_day`
//! - `ash/system/video_conference/bubble/bubble_view_ids`
//! - `ash/accessibility/switch_access/point_scan_layer_animation_info`
//! - `ash/accessibility/ui/layer_animation_info`
//! - `ash/quick_pair/common/log_buffer`
//! - `ash/quick_pair/fast_pair_handshake/fast_pair_key_pair`
//! - `ash/quick_pair/repository/fast_pair/device_metadata`
//! - `ash/quick_pair/repository/fast_pair/footprints_fetcher`
//! - `ash/wm/desks/desks_constants`
//! - `ash/wm/window_restore/informed_restore_contents_data`
//! - `ash/wm/window_restore/window_restore_metrics`
//! - `ash/wm/window_state_delegate`
//! - `content/common/fetch/fetch_api_request_proto`
//! - `content/common/pseudonymization_salt`
//! - `content/common/service_worker/race_network_request_read_buffer_manager`
//! - `content/browser/xr/metrics/session_timer`
//! - `content/browser/xr/service/xr_permission_results`
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! Nothing in these files is left out, except these parts:
//!
//! - `ash/system/diagnostics/keyboard_input_log.cc` writes `LOG(ERROR)` on
//!   misuse. Logging is left out, as in the other ports, and the call returns
//!   in the same place.
//! - `ash/system/focus_mode/focus_mode_retry_util.h`: `base::OneShotTimer`
//!   fires its callback from the task queue. The port keeps the running state
//!   of the timer in [`focus_mode_retry_util::OneShotTimer`]; the owner
//!   schedules the retry.
//! - The real `base::ReadOnlySharedMemoryRegion` maps memory through the
//!   operating system. [`pseudonymization_salt::ReadOnlySharedMemoryRegion`]
//!   keeps the bytes in a shared `Arc`, and the handle from the command line
//!   is read by a function that the caller supplies.
//! - Mojo data pipes and `mojo::SimpleWatcher` are supplied by the caller
//!   through [`race_network_request_read_buffer_manager::DataPipeConsumerHandle`]
//!   and [`race_network_request_read_buffer_manager::SimpleWatcher`].
//! - The proto messages `ash/quick_pair/proto/fastpair.proto` and the mojom
//!   types `ash/webui/diagnostics_ui/mojom/input_data_provider.mojom`,
//!   `ash/public/mojom/hid_preserving_bluetooth_state_controller.mojom` and
//!   `device/vr/public/mojom/xr_session.mojom` are not in `chromium-proto` or
//!   `chromium-mojom`. The fields that these files use are declared in the
//!   modules that use them, and the fastpair messages are taken as traits.
//!
//! ## Tests not ported
//!
//! None of the unit tests are left out. The race buffer test drives the
//! consumer through the same data and the same expected values, but calls
//! the read directly instead of waiting on a mojo watcher.
//!
//! ## Differences from the C++
//!
//! - `base::Time::Now()` reads the system clock through [`time_now`].
//! - The histograms are recorded in a per-thread [`chromium_base::metrics::Histograms`]
//!   that is returned by [`uma`]. Durations are recorded in milliseconds, as
//!   the `UmaHistogramTimes` family does.
//! - The default local time zone is UTC. Rust's standard library has no time
//!   zone database, so [`local_time_converter::DefaultLocalTimeConverter`]
//!   uses the UTC offset.
//! - `TimeOfDay::ToString` formats the en-US 12-hour pattern. It does not
//!   follow the locale, as `base::TimeFormatTimeOfDay` does.
//! - Log messages and keyboard names are byte strings in the C++. The log
//!   contents are returned as `Vec<u8>`.
//! - `FetchAPIRequest` serialization and deserialization take the URLs in
//!   their canonical `GURL` form. The proto string fields must be UTF-8,
//!   because the generated mojom types hold `String`. A number that the enum
//!   does not list gives the enum's default value, where the C++ keeps the
//!   number.
//! - The histograms with their own bucket layouts (`UmaHistogramCustomTimes`,
//!   `UmaHistogramMediumTimes`) record the same samples in milliseconds. The
//!   bucket layout is not modelled by `chromium_base::metrics`.
//! - `XrPermissionResults::new` asserts that the two lists have the same length,
//!   as its `CHECK_EQ` does.

use chromium_base::metrics::Histograms;
use chromium_base::time::{Time, TimeDelta};

pub mod bubble_view_ids;
pub mod desks_constants;
pub mod device_metadata;
pub mod extended_updates_metrics;
pub mod fast_pair_key_pair;
pub mod fetch_api_request_proto;
pub mod focus_mode_retry_util;
pub mod footprints_fetcher;
pub mod hid_preserving_bluetooth_metrics;
pub mod informed_restore_contents_data;
pub mod keyboard_input_log;
pub mod layer_animation_info;
pub mod local_time_converter;
pub mod log_buffer;
pub mod playlist_tracker;
pub mod point_scan_layer_animation_info;
pub mod power_button_menu_metrics_type;
pub mod pseudonymization_salt;
pub mod race_network_request_read_buffer_manager;
pub mod session_timer;
pub mod settings_updated_metrics_info;
pub mod time_of_day;
pub mod window_restore_metrics;
pub mod window_state_delegate;
pub mod xr_permission_results;

thread_local! {
    static UMA: Histograms = Histograms::default();
}

/// The histograms that the `base::UmaHistogram*` functions record into on this
/// thread. Clones share the same samples.
pub fn uma() -> Histograms {
    UMA.with(Histograms::clone)
}

/// `base::Time::Now()`: the system clock, from the Unix epoch.
pub fn time_now() -> Time {
    let micros = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_micros()).unwrap_or(i64::MAX))
        .unwrap_or(0);
    Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
}

/// Records a duration in milliseconds, as the `UmaHistogramTimes` family does.
pub(crate) fn record_time(name: &str, duration: TimeDelta) {
    uma().record(name, duration.in_millis());
}
