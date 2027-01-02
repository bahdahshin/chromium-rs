// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of parts of Chromium's `components/translate/core/browser` and
//! `components/translate/core/common`, with the `exo` and `dbus` files of the
//! same slice.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Ported
//!
//! - `components/translate/core/common/language_detection_details.h` and `.cc`:
//!   [`language_detection_details`].
//! - `components/exo/frame_timing_history.h` and `.cc`: [`frame_timing_history`].
//! - `components/exo/wayland/output_configuration_change.h` and `.cc`:
//!   [`output_configuration_change`].
//! - `components/translate/core/browser/ranker_model.h` and `.cc`:
//!   [`ranker_model`]. Its proto messages are in [`translate_ranker_proto`],
//!   written by hand, since `ranker_model.pb.h` is not in `chromium-proto`.
//! - `components/translate/core/browser/ranker_model_loader.h`:
//!   [`ranker_model_loader`].
//! - `components/translate/core/browser/ranker_url_fetcher.h` and `.cc`:
//!   [`ranker_url_fetcher`].
//! - `components/translate/core/browser/ranker_model_loader_impl.h` and `.cc`:
//!   [`ranker_model_loader_impl`].
//! - `components/exo/pointer_delegate.h`: [`pointer_delegate`].
//! - `components/exo/wayland/client_tracker.h` and `.cc`: [`client_tracker`].
//!   The Wayland display is the trait `WlDisplay`.
//! - `components/dbus/utils/name_has_owner.h` and `.cc`: [`name_has_owner`].
//! - `components/dbus/utils/check_for_service_and_start.h` and `.cc`:
//!   [`check_for_service_and_start`].
//! - `components/dbus/utils/read_message.h`: [`read_message`]. The messages are
//!   [`dbus_message`], a model of `dbus::Message`.
//! - `components/webrtc_logging/browser/log_cleanup.h` and `.cc`:
//!   [`log_cleanup`].
//! - `components/openscreen_platform/network_util.h` and `.cc`:
//!   [`network_util`]. The openscreen types are in [`openscreen_types`].
//! - `components/openscreen_platform/net_udp_socket.h` and `.cc`:
//!   [`net_udp_socket`].
//!
//! ## Tests ported
//!
//! Every C++ unit test of the files above is ported:
//! `check_for_service_and_start_unittest.cc` (4 tests),
//! `client_tracker_unittest.cc` (2), `log_cleanup_unittest.cc` (31),
//! `net_udp_socket_unittest.cc` (2), `ranker_model_unittest.cc` (2) and
//! `ranker_model_loader_impl_unittest.cc` (11).
//!
//! ## Not compared with the C++
//!
//! - The constants of openscreen (`kUdpMaxPacketSize`), of the DBus headers and
//!   of the protos are not in the tree. `DBUS_START_REPLY_*` use the values of the
//!   DBus specification. The DSCP values of [`openscreen_types::DscpMode`] are the
//!   RFC values.
//! - The Wayland, openscreen and DBus libraries are modelled by traits and by the
//!   types of [`dbus_message`] and [`openscreen_types`], with fakes in the tests.
//!   The C++ tests use the real libraries.
//!
//! ## Differences from the C++
//!
//! - `RankerModelLoaderImpl` runs its file access on the same `TaskQueue` as its
//!   replies, since the crate has no thread pool. Its constructor takes the queue,
//!   the histograms and the SHA-256 primitives, which the C++ takes from the
//!   global state. The download body is bytes, as a model is binary data.
//! - `NetUdpSocket` reads into a fresh `FillOnceIOBuffer` for each read.
//! - `FrameTimingHistory::get_frame_transfer_duration_estimate` uses
//!   `time_ticks_now`, the monotonic clock of this crate, in place of
//!   `TimeTicks::Now()`, which chromium-base does not have.
//! - `log_cleanup` reads the directory through `/proc/self/fd`, and its log
//!   messages are omitted.
//! - `FrameTimingHistory::FrameReceivedAtRemoteSide` panics where the C++ CHECK
//!   fails. Its DCHECKs are `debug_assert!`.
//! - `OutputConfigurationChange` holds references to the outputs. The C++
//!   `raw_ptr` can be null, which a reference cannot be.

use std::sync::OnceLock;
use std::time::Instant;

use chromium_base::time::{TimeDelta, TimeTicks};

/// `base::TimeTicks::Now()`: monotonic time. It counts from the first call in
/// this process, plus one microsecond so that the value is never null.
/// `base::Time::Now()`: wall-clock time, from the system clock.
pub(crate) fn wall_clock_now() -> chromium_base::time::Time {
    let since_epoch = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    chromium_base::time::Time::UNIX_EPOCH
        + TimeDelta::from_micros(i64::try_from(since_epoch.as_micros()).unwrap_or(i64::MAX))
}

/// `base::TimeTicks::Now()`: monotonic time. It counts from the first call in
/// this process, plus one microsecond so that the value is never null.
pub(crate) fn time_ticks_now() -> TimeTicks {
    static ORIGIN: OnceLock<Instant> = OnceLock::new();
    let origin = ORIGIN.get_or_init(Instant::now);
    let micros = i64::try_from(origin.elapsed().as_micros()).unwrap_or(i64::MAX - 1);
    TimeTicks::from_origin(TimeDelta::from_micros(micros.saturating_add(1)))
}

pub mod check_for_service_and_start;
#[cfg(test)]
mod check_for_service_and_start_tests;
pub mod client_tracker;
#[cfg(test)]
mod client_tracker_tests;
pub mod dbus_message;
pub mod frame_timing_history;
pub mod language_detection_details;
pub mod log_cleanup;
#[cfg(test)]
mod log_cleanup_tests;
pub mod name_has_owner;
pub mod net_udp_socket;
#[cfg(test)]
mod net_udp_socket_tests;
pub mod network_util;
pub mod openscreen_types;
pub mod output_configuration_change;
pub mod pointer_delegate;
pub mod ranker_model;
pub mod ranker_model_loader;
pub mod ranker_model_loader_impl;
#[cfg(test)]
mod ranker_model_loader_impl_tests;
#[cfg(test)]
mod ranker_model_tests;
pub mod ranker_url_fetcher;
pub mod read_message;
pub mod translate_ranker_proto;
