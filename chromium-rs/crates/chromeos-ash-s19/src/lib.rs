// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of five C++ file pairs of Chromium's `chromeos/ash/components`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `chromeos/ash/components/mojo_proxy/mojo_core/public/cpp/system/simple_watcher.h`
//!   and `.cc`, as [`simple_watcher`].
//! - `chromeos/ash/components/network/hotspot_util.h` and `.cc`, as
//!   [`hotspot_util`].
//! - `chromeos/ash/components/phonehub/notification_access_setup_operation.h` and
//!   `.cc`, as [`notification_access_setup_operation`].
//! - `chromeos/ash/components/platform_keys/keystore_types.h` and `.cc`, as
//!   [`keystore_types`].
//! - `chromeos/ash/components/quick_start/quick_start_metrics.h` and `.cc`, as
//!   [`quick_start_metrics`].
//!
//! ## Not ported
//!
//! - `SimpleWatcher`: the `SEQUENCE_CHECKER` and `DCHECK_CALLED_ON_VALID_SEQUENCE`
//!   checks, the `TRACE_EVENT` and heap profiler annotations, and the
//!   `TaskAnnotator` IPC tags. The `DCHECK`s that remain are `debug_assert!`s.
//! - `hotspot_util`: the `NET_LOG(ERROR)` calls. Logging is not ported.
//! - `quick_start_metrics`: the `QS_LOG` calls. Logging is not ported. The
//!   header declares `RecordCapturePortalEncountered`,
//!   `RecordRedirectToEnterpriseEnrollment` and `RecordForcedUpdateRequired`.
//!   No definition is in the source tree, so they are not ported.
//! - `quick_start_metrics`: the generated structured metrics classes of
//!   `cr_os_events`. [`quick_start_metrics::StructuredEvent`] records what the
//!   C++ sets on them. The generated class names and the `static_cast` values of
//!   the generated enums were not compared with the generated headers, which are
//!   not in the source tree.
//! - `hotspot_util`: the `shill::k...` string constants. The header
//!   `third_party/cros_system_api/dbus/shill/dbus-constants.h` is not in the
//!   source tree, so the values are not known here. The caller passes them in a
//!   [`hotspot_util::ShillTetheringNames`]. No value is assumed.
//! - `keystore_types`: nothing. Every C++ function is a defaulted special member,
//!   which Rust derives.
//!
//! ## Tests not ported
//!
//! The C++ source has no unit test for these five files. The Rust tests were
//! written from the C++ code.
//!
//! ## Differences from the C++
//!
//! - UMA histograms and structured metrics go into a
//!   [`quick_start_metrics::MetricsSink`] that the caller passes in. The static
//!   functions take the sink as the first argument. The notification access
//!   operation takes a [`chromium_base::metrics::Histograms`]. The stand-in keeps
//!   each raw sample. The histogram bucket ranges of the C++ are not modelled.
//! - A time histogram records milliseconds. An enum histogram records the
//!   enum's numeric value.
//! - `base::ElapsedTimer` is a `std::time::Instant`.
//! - `SimpleWatcher` takes the trap functions and the sequenced task runner as
//!   parameters. The C++ default runner `SequencedTaskRunner::GetCurrentDefault()`
//!   has no counterpart, so the runner is required. The trap handler is a plain
//!   function, so the trap context is a number that refers to a table entry. The
//!   watcher is reached through a thread-local table with a weak reference, so a
//!   posted task that runs after the watcher is gone does nothing. The C++ posts
//!   with `base::BindOnce` and a `WeakPtr`.
//! - `SimpleWatcher::Arm` returns the ready result and state as an
//!   `Option<ReadyState>`, where the C++ uses out parameters.
//! - Callbacks are `Rc<dyn Fn(...)>`, which the watcher copies before a call, as
//!   the C++ copies its `RepeatingCallback`.
//! - `hotspot_util` takes a `&HotspotConfig` where the C++ takes a
//!   `HotspotConfigPtr` that must not be null.
//! - `hotspot_util`: an SSID that is not valid UTF-8 is decoded with U+FFFD for
//!   each invalid sequence. The C++ `std::string` keeps the bytes, but the mojom
//!   field is a `String`.
//! - `hotspot_util`: a hex SSID is decoded as the C++ `base::HexStringToString`
//!   does. Bytes before the first invalid digit pair are kept.
//! - `keystore_types`: the C++ `base::expected` is `Result`.

pub mod hotspot_util;
pub mod keystore_types;
pub mod notification_access_setup_operation;
pub mod quick_start_metrics;
pub mod simple_watcher;
