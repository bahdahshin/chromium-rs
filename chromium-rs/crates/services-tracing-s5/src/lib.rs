// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of the files of Chromium's `services/tracing` and of
//! `services/shape_detection` and `services/preferences` that this slice covers.
//!
//! The C++ files covered here:
//!
//! - `services/preferences/public/cpp/tracked/configuration.{h,cc}`: [`configuration`].
//! - `services/tracing/public/mojom/chrome_config_mojom_traits.{h,cc}`:
//!   [`chrome_config_mojom_traits`].
//! - `services/shape_detection/barcode_detection_provider_impl.{h,cc}`:
//!   [`barcode_detection_provider_impl`].
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `services/tracing/perfetto/consumer_host.{h,cc}`: the consumer host of the
//!   Perfetto service. It needs the Perfetto consumer endpoint and the tracing
//!   service classes, which are not ported yet. Every row in `PORTED.tsv` is
//!   `missing`.
//! - `services/tracing/public/cpp/background_tracing/tracing_scenario.{h,cc}`:
//!   the background tracing scenarios and their trigger and session handling.
//!   This is not ported yet, and every row in `PORTED.tsv` is `missing`.
//!
//! This crate is not complete. A file with a `missing` row in `PORTED.tsv` does
//! not count as ported.
//!
//! ## Tests not ported
//!
//! Neither of these files has been ported yet, so none of their tests is
//! ported. Their tests are the `TEST`, `TEST_F` and `TEST_P` cases at the start of
//! a line of:
//!
//! - `services/tracing/perfetto/consumer_host_unittest.cc`: 16 cases.
//! - `services/tracing/public/cpp/background_tracing/tracing_scenario_unittest.cc`:
//!   30 cases.
//!
//! The reason is the same for all 46: the classes they test are in the
//! `## Not ported` list above. The tests of `configuration.cc` and
//! `chrome_config_mojom_traits.cc` are written by hand from the C++ code, since
//! these files have no unit test file of their own.
//!
//! ## Differences from the C++
//!
//! - `prefs::TrackedPreferenceMetadata::name` is a `&'static str` where the C++
//!   has a `const char*`. Its reporting id is a `usize`, which is the C++
//!   `size_t`, and is stored as `u64` in the mojom struct.
//! - A `mojom::TrackedPreferenceMetadataPtr` is `Option<Box<...>>`, so a null
//!   entry is `None`. `clone_tracked_configuration` keeps `None` entries, as the
//!   C++ `StructPtr::Clone()` does.
//! - `chrome_config_mojom_traits::read` fills an existing `ChromeConfig`, as the C++
//!   `Read` does. It cannot fail, because a Rust `String` is always valid UTF-8.
//! - `BarcodeDetectionProviderImpl` logs nothing, since this crate has no
//!   logging. The C++ `DLOG(ERROR)` lines are dropped.
//! - The self-owned receivers of `BarcodeDetectionProviderImpl::create` are
//!   kept in a registry per thread, as in `services-device-s2`.

pub mod barcode_detection_provider_impl;
pub mod chrome_config_mojom_traits;
pub mod configuration;
