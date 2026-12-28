// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of slice `chromeos-ash-s22` of Chromium's `chromeos/ash/components`.
//!
//! The C++ files covered, each with its Rust module in this crate:
//!
//! - `settings/timezone_settings.{h,cc}`: `timezone_settings`. Complete, with
//!   both tests of `timezone_settings_unittest.cc`.
//! - `report/device_metrics/actives/twenty_eight_day_impl.{h,cc}`:
//!   `twenty_eight_day_impl`. The object `TwentyEightDayImpl` is ported with all
//!   its methods and its logic, and with all 7 tests of
//!   `twenty_eight_day_impl_unittest.cc`.
//!
//! The full list of functions, with the Rust name of each, is in `PORTED.tsv`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `twenty_eight_day_impl`: no adapter from `services-network-s7`
//!   `SimpleURLLoader` to the traits `RequestSender` and `UrlLoader` is in this
//!   crate. The caller must start the real loader in `RequestSender::send`, and
//!   hand the response to `TwentyEightDayImpl::complete_request`.
//! - Logging (`LOG`, `VLOG`, `LOG_IF`) in both files: the crate has no logging,
//!   so the messages are not written.
//! - `base::SysInfo` and the version information: the object reads the Chrome
//!   milestone and the hardware class through `BaseVersionInfo` and
//!   `MachineStatistics`, which the caller passes in `Services`.
//! - ICU: the time zone calls are the traits `IcuTimeZone` (from
//!   `chromeos-ash-s21`) and `TimeZoneFactory`. The time zone database is not
//!   in this tree.
//! - `timezone_settings`: `TimezoneSettings::GetInstance` is `get_instance`, which
//!   makes the object; the caller keeps it. There is no process-wide singleton.
//! - `timezone_settings`: the background task of `SetTimezone`
//!   (`ThreadPool::PostTask`): the constructor takes a closure that receives the
//!   ID of the new time zone. The caller decides where it runs.
//! - `timezone_settings`: `base::SysInfo::IsRunningOnChromeOS` is the argument
//!   `running_on_chromeos` of `get_instance`.
//!
//! ## Tests not ported
//!
//! - None. Both tests of `timezone_settings_unittest.cc`, `KnownTimeZoneTest.IdMatch`
//!   and `KnownTimeZoneTest.NoMatch`, are ported as `known_time_zone_id_match` and
//!   `known_time_zone_no_match`. Their fake time zones take the canonical IDs of
//!   the aliases from ICU, and two zones have the same rules when their canonical
//!   IDs are equal. The ICU rule data itself is not in this crate.
//! - None of `twenty_eight_day_impl_unittest.cc` is left out: its 7 tests are in
//!   `twenty_eight_day_impl/object_tests.rs`.
//!
//! ## Differences from the C++
//!
//! - Observers are `Rc<dyn TimezoneObserver>` and are held weakly, as the
//!   `ObserverList` of `chromium-base` does.
//! - `TimezoneSettings::set_timezone` takes `&mut self`, so an observer cannot
//!   call back into the settings during the notification.
//! - Time zone IDs are UTF-16 (`Vec<u16>`), as `std::u16string`. An ID that is
//!   not valid UTF-16 is converted with replacement characters before ICU sees it.
//! - The bytes of the link target are kept as `Vec<u8>`, and the target is cut
//!   to 255 bytes as `readlink` into a 256-byte buffer does.
//! - `KnownOrSelf` (`known_or`) returns the argument when no known time zone
//!   matches. The C++ member `GetKnownTimezoneOrNull` returns null, and each
//!   caller then uses the argument, so the result is the same.
//! - `UTCMidnight` is the floor of the time to a whole day from the origin of
//!   `chromium-base` times, which starts at midnight UTC.
//! - `twenty_eight_day_impl`: the object reads the PSM client manager from
//!   `Services::psm_client`, which takes `&mut`. The parameters hold the manager
//!   shared, so their `get_psm_client_manager` is not used by the object.
//! - `twenty_eight_day_impl`: the requests are not sent from inside the object.
//!   `RequestSender::send` starts one, and the response is delivered later by
//!   `TwentyEightDayImpl::complete_request`. The callbacks of the C++ run in
//!   `complete_request`, in the same order.
//! - `twenty_eight_day_impl`: the callback of `run` is a `Box<dyn FnOnce()>`. The
//!   feature list, the histograms, the crypto primitives, the version information,
//!   the statistics and the API keys are passed in `Services`; the C++ reads them
//!   from globals.
//! - `twenty_eight_day_impl`: a phase-one membership response that lacks one of
//!   the three window ids ends the use case without a check in, and leaves the
//!   last ping timestamp as it was.
//! - `twenty_eight_day_impl`: `GetWeakPtr` returns a weak handle with `is_alive`,
//!   which is false once the object is dropped. Nothing else is cancelled: the
//!   requests in progress belong to the object, so dropping it drops them.
//! - `twenty_eight_day_impl`: the net codes are `net_base_s2::net_error_list`
//!   values. `NetError()` is read through `UrlLoader::net_error`.

pub mod timezone_settings;
pub mod twenty_eight_day_impl;
