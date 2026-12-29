// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's ash/constants.
//!
//! ## Files covered
//!
//! - `ash/constants/ash_pref_names.h` -> [`ash_pref_names`]
//!
//! ## Not ported
//!
//! Nothing. The header has no functions. Every constant is ported.
//!
//! ## Tests not ported
//!
//! The C++ has no unit tests for this header. The module has its own tests,
//! which check a few values against the C++ strings.
//!
//! ## Differences from the C++
//!
//! - The C++ `ash::prefs` namespace is the module [`ash_pref_names`].
//! - Each `k...` name is SCREAMING_SNAKE_CASE, without the `k`. For example,
//!   `kAssistiveInputFeatureSettings` is `ASSISTIVE_INPUT_FEATURE_SETTINGS`.
//!   The `k` is dropped and the rest is converted, so `kESimProfiles` is
//!   `ESIM_PROFILES`.
//! - The values are the same strings. `inline constexpr char[]`,
//!   `static constexpr char[]` and `const char[]` all become `pub const ...:
//!   &str`. The C++ linkage keywords do not apply in Rust.
//! - Only the comment lines directly above a constant are kept, as `///` doc
//!   comments. Other comments are dropped. A `// static` line is dropped too.
//! - Comment blocks that note pending work are dropped, because the
//!   crate keeps no notes about unfinished work.
//! - Adjacent string literals in the C++ are joined into one value.

pub mod ash_pref_names;
