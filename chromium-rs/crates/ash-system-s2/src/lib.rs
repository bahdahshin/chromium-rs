// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of Chromium's ash/system that this crate covers:
//!
//! - `ash/system/brightness_control_delegate.h`
//! - `ash/system/keyboard_brightness_control_delegate.h`
//! - `ash/system/model/update_model.{h,cc}`
//! - `ash/system/palette/palette_ids.{h,cc}`
//! - `ash/system/time/astronomer_util.{h,cc}`
//! - `ash/system/notification_center/message_center_constants.h`
//! - `ash/system/focus_mode/focus_mode_histogram_names.h`
//! - `ash/system/focus_mode/sounds/focus_mode_sounds_delegate.{h,cc}`
//! - `ash/system/focus_mode/sounds/soundscape/soundscape_types.{h,cc}`
//! - `ash/system/diagnostics/async_log.{h,cc}`
//! - `ash/system/diagnostics/networking_log.{h,cc}`
//! - `ash/system/diagnostics/routine_log.{h,cc}`
//! - `ash/system/diagnostics/telemetry_log.{h,cc}`
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `ash/system/diagnostics/log_test_helpers.{h,cc}` is not in the slice. Its
//!   functions are ported as test support in [`diagnostics::log_test_helpers`].
//! - `ash/system/focus_mode/sounds/soundscape/test/test_data.cc` is not in the
//!   slice. The configuration it holds is copied into the soundscape tests.
//! - The `mojom` types that the diagnostics logs read
//!   (`ash/webui/diagnostics_ui/mojom/network_health_provider.mojom`,
//!   `system_data_provider.mojom`) are not in any crate. They are written out
//!   as plain Rust types in [`diagnostics::networking_mojom`] and
//!   [`diagnostics::system_data_mojom`], with the fields of the mojom.
//! - `ash/system/focus_mode/sounds/soundscape/playlist_tracker.{h,cc}` and
//!   `soundscapes_downloader.{h,cc}` are not in the slice.
//! - The `base::TimeFormatShortDateAndTime` and
//!   `base::TimeFormatShortDateAndTimeWithTimeZone` texts are locale-dependent.
//!   They come from a caller-supplied [`diagnostics::time_format::TimeFormatter`].
//! - The `LOG(ERROR)` and `LOG(WARNING)` messages are not ported.
//! - `ASH_EXPORT` and the `FRIEND_TEST_ALL_PREFIXES` declarations are not
//!   ported. The test-only method of `NetworkingLog` is `#[cfg(test)]`.
//!
//! ## Tests not ported
//!
//! All tests of the five test files are ported: `async_log_unittest.cc` (5
//! tests), `networking_log_unittest.cc` (6), `routine_log_unittest.cc` (6),
//! `telemetry_log_unittest.cc` (3) and `soundscape_types_unittest.cc` (12).
//! They use the fixed text of [`diagnostics::log_test_helpers::FixedTimeFormatter`]
//! and a [`chromium_base::task::TaskQueue`] in place of the task runner.
//!
//! ## Differences from the C++
//!
//! - `base::Time::LocalExplode` and `mktime` depend on the system time zone.
//!   [`time::astronomer_util::get_sunrise_sunset`] takes the time zone as a
//!   [`time::astronomer_util::LocalTimeZone`]. [`time::astronomer_util::UtcTimeZone`]
//!   is the zone whose local time is UTC. Calendar fields are computed here
//!   for the proleptic Gregorian calendar.
//! - `AsyncLog` runs its writes on a background thread, one thread for each
//!   log. Writes that are still queued when the log is dropped are still run.
//!   The C++ task has `SKIP_ON_SHUTDOWN`. If the thread cannot start, the
//!   writes run on the calling thread.
//! - `AsyncLog::get_contents` and `NetworkingLog::get_network_events` return
//!   bytes, not text. A file that cannot be read gives empty contents, as in C++.
//! - `NetworkingLog` stores the latest network states in a `BTreeMap`, which
//!   is in the same key order as the `base::flat_map` of the C++.
//! - `NetworkingLog::update_network_state` takes an `Option<Network>`. A `None`
//!   network is ignored, as the C++ does after its `LOG(ERROR)`.
//! - A network of type `Unsupported` makes [`diagnostics::networking_log`]
//!   panic, as `NOTREACHED()` ends the process in C++.
//! - Type properties that do not match the network type give no type lines,
//!   and give "" as the SSID and the BSSID. The C++ accessor `get_wifi()` is
//!   called without checking the union.
//! - A prefix outside 1 to 32 bits gives the mask `0.0.0.0`. The C++ shifts by
//!   an amount that is out of range.
//! - A non-finite hour or minute of sunrise or sunset becomes 0 when it is
//!   stored in the integer fields. The `as` conversion does this.
//! - `base::Uuid` is the mojom `Uuid` type, with the methods of the trait
//!   `focus_mode::sounds::soundscape::soundscape_types::BaseUuid`. An empty
//!   value is an invalid uuid.
//! - The `DCHECK`s of the networking log are `debug_assert!`s. `CHECK_IS_TEST`
//!   is not needed: the test-only method is `#[cfg(test)]`.
//! - The `kOpended` enumerator of `EndingMomentBubbleClosedReason` keeps its
//!   C++ spelling as `Opended`.
//! - The enum values that the C++ ends with `kMaxValue` are `MAX_VALUE`
//!   constants on the enums.
//! - Mojom enumerators of `RoutineType` and `StandardRoutineResult` are the
//!   types of `ash_public_s2::mojom_enums`, which keep the C++ names.
//! - The `base::NumberToString` of the integer fields is the Rust `Display`.

pub mod brightness_control_delegate;
pub mod diagnostics;
pub mod focus_mode;
pub mod keyboard_brightness_control_delegate;
pub mod model;
pub mod notification_center;
pub mod palette;
pub mod time;
