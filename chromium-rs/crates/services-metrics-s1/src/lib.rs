// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `services/metrics/public/cpp`.
//!
//! ## Files ported
//!
//! - `services/metrics/public/cpp/ukm_source_id.h` and `ukm_source_id.cc`, in
//!   [`ukm_source_id`].
//!
//! ## Not ported
//!
//! - `metrics_export.h`: the `METRICS_EXPORT` macro has no meaning in Rust.
//!
//! ## Tests not ported
//!
//! - None. The tests of `ukm_source_id_unittest.cc` are in the
//!   [`ukm_source_id`] module.
//!
//! ## Differences from the C++
//!
//! - The `DCHECK`s of `ConvertToSourceId` and `SourceIdObj::FromOtherId` are
//!   not ported. They only restrict which types callers may use.
//! - `SourceIdObj::New` gets its process bits from
//!   `chromium_base::token::SystemRandom`, once per process.
//! - `GetType` falls back to `Type::Default` for a value that the type mask
//!   cannot produce. Every value of the mask is a `Type`, so it is never used.

pub mod ukm_source_id;
