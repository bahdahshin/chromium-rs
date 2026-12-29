// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `components/segmentation_platform/internal`:
//! the metadata utilities, the config holder and the signal storage config.
//!
//! The module of a file is its path under `components/segmentation_platform`,
//! so `internal/metadata/metadata_utils.h` is `internal::metadata::metadata_utils`.
//!
//! ## C++ files covered
//!
//! - `internal/metadata/metadata_utils.{h,cc}` as
//!   [`internal::metadata::metadata_utils`]
//! - `internal/database/config_holder.{h,cc}` as
//!   [`internal::database::config_holder`]
//! - `internal/database/signal_storage_config.{h,cc}` as
//!   [`internal::database::signal_storage_config`]
//!
//! ## Not ported
//!
//! - `base::HashMetricName` is the trait `MetricNameHasher`, which the caller
//!   passes in where the C++ hashes a name. The tests use a stand-in hash for
//!   it, which is only compared with itself.
//! - The `leveldb_proto` database is the trait `ProtoDatabase`. The C++ `FakeDB`
//!   is replaced by a fake in the tests, which keeps its entries in memory.
//!
//! ## Tests not ported
//!
//! None. All 33 tests of `metadata_utils_unittest.cc` and all 4 tests of
//! `signal_storage_config_unittest.cc` are ported. `config_holder.cc` has no
//! unit test.
//!
//! ## Differences from the C++
//!
//! - `ValidationResult` drops the `k` prefix of the C++ names.
//! - `ConvertToTimeDelta` and `SignalTypeToSignalKind` return a value for
//!   values that the C++ does not handle (`NOTREACHED` or falling off the end
//!   of the function). The Rust returns the zero delta and `Kind::Unknown`.
//! - A UMA feature whose aggregation is not in the list is reported as
//!   `FeatureAggregationNotFound`, where the C++ reaches `NOTREACHED`.
//! - Integer arithmetic on proto values wraps on overflow, where the C++
//!   overflow is undefined.
//! - The C++ `CHECK`s of `ConfigHolder` are `assert!`s.
//! - `ConfigHolder::get_config_for_segmentation_key` returns a shared reference.
//!   The C++ returns a mutable pointer from a const method, which the Rust does
//!   not allow.
//! - `SignalStorageConfig` takes the hasher as an argument of
//!   `meets_signal_collection_requirement` and `on_signal_collection_started`,
//!   where the C++ uses `base::HashMetricName`.
//! - The database must run each callback after the call that started it has
//!   returned, as the C++ `ProtoDatabase` does by posting them to a task
//!   runner. The `init` and `load` callbacks borrow the state that the call
//!   holds, so a database that runs them inside the call panics.
//! - `SignalStorageConfig` owns its clock (`Box<dyn Clock>`). The C++ keeps a
//!   raw pointer to a clock that the caller owns.
//! - `InitAndLoad` opens the database with the options for a device that is not
//!   low end. The C++ reads whether the device is low end.
//! - The `ProtoDatabase` callbacks hold weak references to the state, as the
//!   C++ weak pointers do, so a callback that arrives after the config is
//!   dropped does nothing.

pub mod internal;
