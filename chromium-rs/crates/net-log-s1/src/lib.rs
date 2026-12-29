// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of Chromium's `net/log`, with the traffic annotation header and the
//! storage access status that it includes.
//!
//! C++ files covered:
//!
//! - `net/log/net_log_source_type_list.h` and `net/log/net_log_source_type.h`
//!   as [`net_log_source_type`]
//! - `net/log/net_log_source.h` and `net/log/net_log_source.cc` as
//!   [`net_log_source`]
//! - `net/log/net_log_event_type_list.h`, `net/log/net_log_event_type.h` and
//!   `net/log/net_log_event_type.cc` as [`net_log_event_type`]
//! - `net/log/net_log_capture_mode.h` and `net/log/net_log_capture_mode.cc` as
//!   [`net_log_capture_mode`]
//! - `net/log/net_log_values.h` and `net/log/net_log_values.cc` as
//!   [`net_log_values`]
//! - `net/log/net_log.h` and `net/log/net_log.cc` as [`net_log`]
//! - `net/log/net_log_entry.h` and `net/log/net_log_entry.cc` as [`net_log_entry`]
//! - `net/traffic_annotation/network_traffic_annotation.h` as
//!   [`network_traffic_annotation`]
//! - `net/storage_access_api/status.h` as [`status`]
//!
//! Also ported here, although no slice lists it, because `net_log.cc` needs it:
//! `net/log/net_log_heavily_redacted_allowlist.h` as
//! [`heavily_redacted_allowlist`].
//!
//! ## Not ported
//!
//! - `net/log/net_log_with_source.h` and `net/log/net_log_with_source.cc` are in
//!   the `net-extras-s1` slice. The NetLog constructor that they use, with a
//!   pass key, is [`net_log::NetLog::new`] here, which any caller may use.
//! - The macros `NO_TRAFFIC_ANNOTATION_YET` and `TRAFFIC_ANNOTATION_WITHOUT_PROTO`
//!   are defined only on systems other than Linux and ChromeOS, so they are not
//!   ported. `MISSING_TRAFFIC_ANNOTATION` is ported as a macro.
//! - `NetworkTrafficAnnotationTag::FromJavaAnnotation` is only compiled for
//!   Android, and it is not ported.
//! - The destructor of `NetLog::ThreadSafeObserver` checks that the observer is
//!   not attached. An observer here is shared, so the check is not made.
//! - Observer and NetLog state that the C++ checks with `DCHECK` and that only
//!   a debugger would see, such as `DCHECK(net_log_)` in the accessors, is not
//!   kept. The checks that remain are `debug_assert!`.
//!
//! ## Tests not ported
//!
//! - `net/log/net_log_unittest.cc`, `BasicEventsWithSource`: it depends on
//!   `NetLogWithSource`, which is in the `net-extras-s1` slice. `BasicGlobalEvents`
//!   is ported with the system clock, so it checks that each time lies between
//!   the clock reads around it, and not the exact mock times of the C++ test.
//!   The other tests are ported with the same inputs, and use a NetLog of their
//!   own.
//! - `net/log/net_log_capture_mode_unittest.cc`, `SanitizeUrlForNetLog`: the
//!   URLs are parsed by the URL parser, which no crate has. The sanitizing
//!   logic is in [`net_log_capture_mode::sanitize_url_for_net_log`], but no test
//!   gives it a parsed URL.
//! - `net/log/net_log_values_unittest.cc`: the numbers are compared as values,
//!   not as JSON text. `chromium-base` writes a whole double with a `.0`.
//!
//! ## Differences from the C++
//!
//! - Observers are `Arc<Mutex<dyn ThreadSafeObserver>>`. The observer's
//!   `capture_mode()` and `net_log()` accessors are the NetLog methods
//!   `observer_capture_mode` and `has_observer`. The protected helpers of
//!   `ThreadSafeCaptureModeObserver`, `GetObserverCaptureModes` and
//!   `AddEntryAtTimeWithMaterializedParams`, are NetLog methods.
//! - `NetLog::Get()` is a singleton in a `OnceLock`. The C++ `AddEntry`
//!   overloads that take a capture mode and those that do not are two methods:
//!   `add_entry_with_capture_mode` and `add_entry_with_params`.
//! - `RemoveObserver` and `RemoveCaptureModeObserver` return `false` for an
//!   observer that is not attached, where the C++ `CHECK` crashes. Observers are
//!   called with `on_add_entry` in the order they were added, and an entry that
//!   is missing for an observer's mode is skipped, where the C++ `CHECK` crashes.
//! - `TimeTicks::Now()` and `Time::Now()` are read from the standard library's
//!   clocks in [`clock`]. The C++ mock time does not reach the NetLog.
//! - The enum variants have Rust names, and `label()` gives the C++ name. `kNone`
//!   and similar become `None`, and `kInvalidId` becomes
//!   `NetLogSource::INVALID_ID`.
//! - `NetLogStringValue` and `SanitizeUrlForNetLog` take and return bytes, since
//!   the C++ strings may hold bytes that are not UTF-8. `base::Value` strings
//!   are `String`.
//! - `base::EscapeNonASCIIAndPercent`, which no crate has, is written in
//!   [`net_log_values`].
//! - In the traffic annotation, the completing id is kept in every build, and
//!   its checks are `debug_assert!`. The C++ keeps it only in debug builds.
//!   `ComputeAnnotationHash` reads `char` as signed, as on x86 Linux.
//! - The tests use a `NetLog` of their own and not the singleton, since Rust
//!   tests run in parallel.
//! - The clock in [`clock`] adds one microsecond to the time since the first
//!   read. The C++ clock has no such step. It keeps a reading from being the
//!   null `TimeTicks`.

pub mod clock;
pub mod heavily_redacted_allowlist;
pub mod net_log;
pub mod net_log_capture_mode;
pub mod net_log_entry;
pub mod net_log_event_type;
pub mod net_log_source;
pub mod net_log_source_type;
pub mod net_log_values;
pub mod network_traffic_annotation;
pub mod status;
