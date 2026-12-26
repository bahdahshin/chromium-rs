// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `components/sync/base`, `engine` and
//! `model` (the headers and sources of this slice).
//!
//! ## C++ files covered
//!
//! - `components/sync/base/*.h` and `*.cc` of this slice, in [`base`]
//! - `components/sync/engine/*.h` and `*.cc` of this slice, in [`engine`]
//! - `components/sync/engine/events/*`, in [`engine::events`]
//! - `components/sync/engine/net/http_post_provider_factory.h`, in
//!   [`engine::net`]
//! - `components/sync/model/type_entities_count.h`, in [`model`]
//!
//! ## Not ported
//!
//! - `ReportUnrecoverableError` never uploads, because the C++ upload ratio is
//!   0.0. The dump is passed in as a closure, and the port returns before it
//!   can run.
//! - The `LOG`, `DLOG` and `DVLOG` calls, and the `operator<<` streams. The
//!   streams are [`std::fmt::Display`] where the C++ has one.
//! - `base::trace_event` memory estimates are kept only for
//!   [`base::client_tag_hash::ClientTagHash::estimate_memory_usage`].
//! - `ClientTagHash`'s `base::FastHash` is not used: the Rust hash is the
//!   standard library one. The hash values are only used in memory.
//! - `kSyncAlwaysForceImmediateStartIfTransportDataMissing` is declared in
//!   `features.h`, but no file of the tree defines it, so it is not ported.
//! - The features and the Open tabs type that are compiled only for Android or
//!   iOS are not ported: `kSyncThemesIos`, `kSyncAutofillValuable`,
//!   `kSyncTrustedVaultErrorMessageDuration`, `kSyncSearchEnginesAndroidLFF`,
//!   `kAlwaysRegisterSessionsInvalidationsAndroid`, the Android and iOS
//!   country list of the Autofill AI features, and the Android and iOS branch
//!   of the open tabs type. Windows, Apple and Fuchsia code is not ported either.
//!
//! ## Tests not ported
//!
//! - None of the C++ tests of this slice are left out. The SHA-1 digests of
//!   `ClientTagHashTest.ShouldGenerateFromUnhashed` are supplied by a fake
//!   [`crypto_obsolete_s1::primitives::ObsoletePrimitives`] that knows only those
//!   four inputs, so the test also checks the exact bytes that are hashed.
//!
//! ## Differences from the C++
//!
//! - Feature flags are read from an explicit [`chromium_base::feature::FeatureList`]
//!   passed by the caller, and not from a process-wide list.
//! - The command line is passed by the caller, and not read from
//!   `base::CommandLine::ForCurrentProcess()`.
//! - Time zones: [`base::time::get_time_debug_string`] takes the local offset
//!   from UTC as a parameter, because the port has no time zone database.
//! - Histograms are recorded into a [`chromium_base::metrics::Histograms`]
//!   that the caller passes in.
//! - Pointers that the C++ passes as `Foo*` for an interface that no crate
//!   ports are associated types of a trait (see [`engine::engine_components_factory`]).

#![deny(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)]

pub mod base;
pub mod engine;
pub mod model;
