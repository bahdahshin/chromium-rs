// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of these C++ files:
//!
//! - `components/compose/core/browser/compose_metrics.{h,cc}`: [`compose_metrics`]
//! - `components/compose/core/browser/compose_enums.mojom`: [`compose_enums`]
//! - `components/on_device_translation/public/supported_languages.{h,cc}`: [`supported_languages`]
//! - `components/contextual_cueing/contextual_cueing_enums.{h,cc}`: [`contextual_cueing_enums`]
//! - `components/keep_alive_registry/keep_alive_types.{h,cc}`: [`keep_alive_types`]
//! - `components/drive/file_errors.{h,cc}`: [`file_errors`]
//! - `components/security_interstitials/core/https_only_mode_metrics.{h,cc}`: [`https_only_mode_metrics`]
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! Every function of these files is ported.
//!
//! `base::i18n::LanguageTag` has no crate. The language tags are kept as the
//! text of the tag, in [`supported_languages::SUPPORTED_LANGUAGE_TAGS`].
//!
//! `base::File::Error` has no crate. Its enum is ported in [`base_file_error`].
//!
//! The generated header `compose_enums.mojom.h` has no crate. Its enum is
//! ported from the `.mojom` file in [`compose_enums`].
//!
//! ## Tests not ported
//!
//! The C++ files have no unit tests. The tests of this crate check the names,
//! the values and the samples of each function, as read from the C++.
//!
//! ## Differences from the C++
//!
//! - The C++ functions record to the global UMA system. Here the histogram
//!   samples are recorded in a [`chromium_base::metrics::Histograms`] that the
//!   caller passes in. Times are recorded in milliseconds, and enum values as
//!   their numbers.
//! - `base::RecordAction` is a [`compose_metrics::UserActionSink`] that the
//!   caller passes in.
//! - The UKM entries go to the recorder of the thread, as in C++
//!   (`services_network_s8::metrics::public::cpp::ukm_recorder::get`).
//! - Histogram bucket bounds are not recorded: the stand-in keeps only the
//!   samples.
//! - `operator<<` is [`std::fmt::Display`].
//! - The `GetName` overloads of the contextual cueing enums are the methods
//!   `get_name`. The `operator<<` of `KeepAliveOrigin` and
//!   `KeepAliveRestartOption` is their `Display` impl, which writes `name()`.
//! - A C++ `kMaxValue` is the associated constant `MAX_VALUE`, and
//!   `FILE_ERROR_MAX` is `FileError::MAX`.
//! - `log_compose_session_close_metrics` panics where the C++ code has
//!   `NOTREACHED`, for the reasons that the C++ code treats as impossible.
//! - `supported_language_pair_from_non_english_supported_language` panics for
//!   English, as the C++ `CHECK_NE` does.

pub mod base_file_error;
pub mod compose_enums;
pub mod compose_metrics;
pub mod contextual_cueing_enums;
pub mod file_errors;
pub mod https_only_mode_metrics;
pub mod keep_alive_types;
pub mod supported_languages;
