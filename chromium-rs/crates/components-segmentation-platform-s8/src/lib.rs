// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the segmentation platform slice s8.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `components/segmentation_platform/embedder/default_model/database_api_clients.{h,cc}`
//! - `components/segmentation_platform/embedder/default_model/device_switcher_model.{h,cc}`
//! - `components/segmentation_platform/embedder/default_model/feed_user_segment.{h,cc}`
//! - `components/segmentation_platform/embedder/default_model/most_visited_tiles_user.{h,cc}`
//! - `components/segmentation_platform/embedder/default_model/password_manager_user_segment.{h,cc}`
//! - `components/segmentation_platform/embedder/default_model/tablet_productivity_user_model.{h,cc}`
//! - `components/segmentation_platform/embedder/home_modules/tips_manager/signal_constants.h`
//! - `components/segmentation_platform/internal/database/signal_database_impl.{h,cc}`
//! - `components/segmentation_platform/internal/database/signal_sample_view.{h,cc}`
//! - `components/segmentation_platform/internal/dummy_ukm_data_manager.{h,cc}`
//! - `components/cbor/rust/wrapper/functions.{h,cc}` (in `cbor::rust::wrapper::functions`)
//! - `components/content_settings/core/browser/single_value_wildcard_rule_iterator.{h,cc}`
//! - `components/content_settings/core/browser/user_modifiable_provider.{h,cc}`
//!
//! ## Not ported
//!
//! - `SignalSampleView::end` and `SignalSampleView::EndIndex`. The Rust
//!   iterator ends by itself, so there is no end index.
//! - The task runner argument of `SignalDatabaseImpl` and the
//!   `base::SequencedTaskRunner` it used for `DeleteSoon`. The Rust
//!   `SignalDatabaseImpl` drops the database when its owner drops it, so no
//!   task runner is needed.
//!
//! ## Tests not ported
//!
//! None. All the unit tests of the slice are ported: `database_api_clients`,
//! `device_switcher_model`, `feed_user_segment`, `most_visited_tiles_user`,
//! `password_manager_user_segment` and `tablet_productivity_user_model` (in
//! their model files), and `signal_database_impl` and `signal_sample_view`
//! (in `internal::database`). The `DefaultModelTestBase` helpers that those
//! tests use are in `test_support`, which is compiled only for tests. That
//! module ports only the helpers that the models of this crate need.
//!
//! ## Differences from the C++
//!
//! - `DummyUkmDataManager`: the C++ `NOTREACHED()` in `GetOrCreateUrlHandler`
//!   and `GetUkmDatabase` becomes a `None` return.
//! - `DatabaseApiClients::ExecuteModelWithInput`: the C++ `NOTREACHED()`
//!   becomes a callback with no result.
//! - `DatabaseApiClients::add_sum_query` and `add_sum_group_query` take the
//!   `SegmentationModelMetadata` and push the `SqlFeature` proto directly,
//!   because the `MetadataWriter` SQL helper needs a `&'static str`.
//! - `DatabaseApiClients::add_sum_group_query`: the C++ `DCHECK` that the
//!   metric list is not empty is a `debug_assert`, so debug builds panic on an
//!   empty list. Release builds build the `VALUES` list with nothing in it.
//! - The `ModelProvider::Response(1, score)` of `TabletProductivityUserModel`
//!   is a vector with one value, `score`, as the C++ `std::vector` constructor
//!   gives.
//! - `cbor::rust::MapBuilder` appends each entry in C++, and then builds the
//!   map with the `sorted_unique` constructor, which takes the entries as
//!   they are. This port keeps the entries sorted by the CBOR order and keeps
//!   one entry for each key, so the map is valid whatever order the caller
//!   inserts in.
//! - `SignalDatabaseImpl::initialize` passes `false` for the low-end device
//!   flag of the database options. The C++ `CreateSimpleOptions()` reads
//!   `base::SysInfo::IsLowEndDeviceOrPartialLowEndModeEnabled()`.
//! - `SignalDatabaseImpl` tests use a fixed time in place of `base::Time::Now()`.
//!   The C++ `WriteMultipleSamplesAndRunCompaction` test returns early after
//!   its compaction check, and the port keeps that return.
//! - Default model tests compare the float responses with a tolerance of
//!   `1e-4`, not exact equality.

pub mod cbor;
pub mod content_settings;
pub mod embedder;
pub mod internal;
#[cfg(test)]
pub mod test_support;
