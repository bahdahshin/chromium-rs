// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of files from Chromium's `chromeos/printing`, `chromeos/constants`,
//! `chromeos/system`, `chromeos/dbus/missive`, `chromeos/services/network_config`,
//! `skia/ext` and `skia/public/mojom`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files covered
//!
//! Fully ported:
//!
//! - `chromeos/printing/printing_constants.h`: [`printing_constants`]
//! - `chromeos/printing/ppd_cache.h` and `.cc`: [`ppd_cache`]
//! - `chromeos/printing/ppd_metadata_parser.h` and `.cc`: [`ppd_metadata_parser`]
//! - `chromeos/printing/ppd_metadata_matchers.h`: [`ppd_metadata_matchers`],
//!   which is a test helper and compiled only for tests
//! - `chromeos/constants/devicetype.h` and `.cc`: [`devicetype`]
//! - `chromeos/system/cpu_temperature_reader.h` and `.cc`:
//!   [`cpu_temperature_reader`]
//! - `chromeos/services/network_config/public/cpp/cros_network_config_observer.h`
//!   and `.cc`: [`cros_network_config_observer`]
//! - `chromeos/dbus/missive/history_tracker.h` and `.cc`: [`history_tracker`]
//! - `skia/ext/skcolorspace_trfn.cc`: [`skcolorspace_trfn`], and the constants
//!   `INVALID` and `REC709_APPLE` of the header
//! - `skia/ext/SkDiscardableMemory_chrome.h` and `.cc`: [`sk_discardable_memory_chrome`]
//! - `skia/ext/skia_trace_memory_dump_impl.h` and `.cc`:
//!   [`skia_trace_memory_dump_impl`]
//! - `skia/public/mojom/blend_mode_mojom_traits.h`: [`blend_mode_mojom_traits`]
//!
//! ## Not ported
//!
//! - `skia/ext/skcolorspace_trfn.h`: `kSRGB`, `kRec2020` and
//!   `kSRGBExtended1023Over510` are defined from Skia's named curves
//!   `SkNamedTransferFn`, whose values are not in the source tree. The constants
//!   `INVALID` and `REC709_APPLE` are in [`skcolorspace_trfn::named_transfer_fn_ext`].
//! - `skia/config/SkUserConfig.h`: the C preprocessor defines of the Skia build.
//!
//! ## Tests not ported
//!
//! - `skia/ext/skcolorspace_trfn_unittest.cc`: `ScaleTrfn` and
//!   `ScaleTrfnHighHdrHeadroom` use the Skia named curves `kIEC61966_2_1` and
//!   `kSRGB`, which are not in the source tree. The tests of [`skcolorspace_trfn`]
//!   make the same checks with the sRGB parameters of IEC 61966-2-1 in the test
//!   code, as a stand-in curve: `scale_round_trips`,
//!   `scale_really_scales_the_curve` and `every_parameter_is_checked` for
//!   `ScaleTrfn`, and `high_hdr_headroom_scales_are_recovered` for
//!   `ScaleTrfnHighHdrHeadroom`. Their expected values are the ones of the C++
//!   tests, and the float comparison is `EXPECT_FLOAT_EQ`, at most 4 units in the
//!   last place.
//! - No other C++ test is left out: every test of `ppd_cache_unittest.cc`,
//!   `devicetype_unittest.cc`, `history_tracker_unittest.cc`,
//!   `cpu_temperature_reader_unittest.cc` and `ppd_metadata_parser_unittest.cc`
//!   (34 tests) is ported.
//!
//! ## Differences from the C++
//!
//! - The PPD metadata parser reads `base::Value` JSON with
//!   [`chromium_base::value::Value::from_json_with`] and
//!   `JSON_PARSE_CHROMIUM_EXTENSIONS`. The maps are `BTreeMap`s, which are sorted
//!   by key as the `base::flat_map`s are. Milestones are [`version::Version`],
//!   a small port of `base::Version`: the constructor, validity, comparison and
//!   component list. The wildcard functions of `base::Version` are not ported.
//! - A milestone is converted with `as i32`, which saturates. The C++ casts with
//!   `static_cast<int>`, which is undefined for values outside the range of `int`.
//! - The device type reads the command line and the lsb-release values through
//!   the caller's [`devicetype::SysInfo`] and a command line passed as an
//!   argument. `LOG` calls are left out.
//! - CPU temperature labels are `Vec<u8>`, as the C++ `std::string`. The sysfs
//!   directories are read with `std::fs`, in the order of the directory.
//! - The PPD cache takes the SHA-256 implementation as a
//!   [`crypto_s1::primitives::Primitives`] value, since this crate has no
//!   cryptography of its own. Its task runners are [`chromium_base::task::TaskQueue`]s
//!   that run on the thread that runs them. The replies run in the same task
//!   as the operation. Entries are bytes, as in C++.
//! - The history tracker is a thread-local singleton. Its observers are `Weak`
//!   references, as `base::CheckedObserver` makes them. Its replies run in the
//!   same task as the operation.
//! - The network config observer is the mojom observer with empty methods. A
//!   Rust observer that needs some of them implements the mojom trait itself.
//! - The DiscardableMemory allocator of `base` is passed to
//!   [`sk_discardable_memory_chrome::create`] by the caller. Tracing is not in
//!   chromium-base. [`skia_trace_memory_dump_impl`] therefore defines the traits
//!   `ProcessMemoryDump`, `MemoryAllocatorDump` and `MemoryDumpManager` with the
//!   calls that it makes, and `DiscardableMemory` has the method
//!   `create_memory_allocator_dump`. Skia's interface `SkTraceMemoryDump` is not
//!   in the tree, so its overrides are inherent methods of
//!   [`skia_trace_memory_dump_impl::SkiaTraceMemoryDumpImpl`]. Its `NOTREACHED()`
//!   calls panic.

pub mod blend_mode_mojom_traits;
pub mod cpu_temperature_reader;
pub mod cros_network_config_observer;
pub mod devicetype;
pub mod history_tracker;
pub mod ppd_cache;
#[cfg(test)]
pub mod ppd_metadata_matchers;
pub mod ppd_metadata_parser;
pub mod printing_constants;
pub mod sk_discardable_memory_chrome;
pub mod skcolorspace_trfn;
pub mod skia_trace_memory_dump_impl;
pub mod version;
