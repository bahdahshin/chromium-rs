// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `components/sync/base`.
//!
//! ## C++ files covered
//!
//! - `components/sync/base/data_type.h`, ported to [`data_type`]
//! - `components/sync/base/data_type.cc`, ported to [`data_type`]
//!
//! ## Not ported
//!
//! - The `DLOG(WARNING)` for an unknown field number, and the `DVLOG(1)` for
//!   an unset oneof. Nothing is logged.
//! - The `operator<<` streams. They are [`std::fmt::Display`] instead.
//!
//! ## Tests not ported
//!
//! - The gtest `SCOPED_TRACE` calls, which only add context to failures.
//! - The serialized `IsInitialized` checks of `DefaultFieldValues`. The
//!   round trip through `encode` and `decode` is kept.
//!
//! ## Differences from the C++
//!
//! - C++ `CHECK`s that stop the process are returned as values instead:
//!   [`data_type::get_specifics_field_number_from_data_type`] returns `None`
//!   for a type that is not a protocol type, and
//!   [`data_type::data_type_to_protocol_root_tag`] returns `None` for
//!   `UNSPECIFIED`.
//! - `AddDefaultFieldValue` does nothing for `UNSPECIFIED`. The C++ reaches
//!   `NOTREACHED()` there and then falls through into the `BOOKMARKS` case.
//! - `DataTypeSet` ignores a type outside the real range. The C++ sets a bit
//!   that its `base::EnumSet` would DCHECK on.
//! - `AlwaysPreferredUserTypes` is a plain function, not a `constexpr` one.

#![deny(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)]

pub mod data_type;

pub use data_type::*;
