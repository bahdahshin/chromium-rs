// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of Chromium's `components/segmentation_platform/embedder/default_model`
//! files that the slice covers, and `components/web_package/web_bundle_builder`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `components/web_package/web_bundle_builder.h`, `.cc`:
//!   [`web_bundle_builder`]
//! - `components/segmentation_platform/embedder/default_model/power_user_segment.h`,
//!   `.cc`: [`power_user_segment`]
//! - `components/segmentation_platform/embedder/default_model/tips_notifications_ranker.h`,
//!   `.cc`: [`tips_notifications_ranker`]
//!
//! - `components/segmentation_platform/internal/execution/processing/uma_feature_processor.h`,
//!   `.cc`: [`uma_feature_processor`], without the `QueryProcessor` trait
//!   impl, see the differences below.
//! - `components/segmentation_platform/internal/segmentation_ukm_helper.h`,
//!   `.cc`: [`segmentation_ukm_helper`].
//!
//! ## Not ported
//!
//! Every file of the slice is ported. The classes that the ported files need
//! and whose implementation files are in no slice are ported in this crate:
//! [`signal_sample_view`] (`database/signal_sample_view.{h,cc}`) and
//! [`feature_aggregator_impl`] (`execution/processing/feature_aggregator_impl.{h,cc}`).
//!
//! ## Tests not ported
//!
//! - `uma_feature_processor_unittest.cc`: the six `TEST_P` also run with the
//!   UMA data from the SQL database (`UseSqlDatabase` true). That run needs
//!   `UkmDatabaseImpl`, whose implementation file `ukm_database_impl.cc` is in
//!   no slice, and an SQL engine, which the tree does not have. The other run
//!   (`UseSqlDatabase` false) is ported as `#[test]` in
//!   [`uma_feature_processor::tests`], with `SignalDatabaseImpl` (leveldb)
//!   replaced by an in-memory fake that keeps the samples and answers
//!   `get_samples` and `get_all_samples`. The fixture's writes to the UKM
//!   database are not made, since only the SQL run reads them.
//! - `feature_aggregator_impl_unittest.cc` and `signal_sample_view_unittest.cc`:
//!   their classes are ported here only because the UMA tests need them, and
//!   their implementation files are in no slice. The three `#[test]` of
//!   [`signal_sample_view`] are written for this port.
//! - `web_bundle_builder_unittest.cc`: `ByteByByteComparison` and
//!   `MoreThan23ResponsesInABundle` compare the output with the files
//!   `simple_b2.wbn` and `24_responses.wbn` in
//!   `components/test/data/web_package`. Those files are not in the source
//!   tree, so the expected bytes cannot be read.
//!
//! All 11 `TEST` of `segmentation_ukm_helper_unittest.cc` are ported as `#[test]`
//! in [`segmentation_ukm_helper::tests`]. The UKM recorder that they read is
//! a fake, which implements `UkmRecorder` from `services-network-s8`.
//!
//! ## Test checks that differ from the C++
//!
//! The C++ tests of the power user and tips models use `DefaultModelTestBase`,
//! whose implementation file is in no slice. Its checks are in `src/test_support.rs`:
//!
//! - `ExpectInitAndFetchModel` checks the metadata with
//!   `metadata_utils::ValidateMetadataAndFeatures`, as C++ does.
//! - `ExpectClassifierResults` computes the labels with
//!   `metadata_utils::CreatePredictionResult` and `PostProcessor`, as C++ does.
//!   The C++ time is `base::Time::Now()`; the Rust tests use a fixed time,
//!   which the labels do not depend on.
//! - The metric names are hashed with `chromium_base::metrics_hashes`, as
//!   `base::HashMetricName` is in C++.
//!
//! ## Differences from the C++
//!
//! - C++ reads the feature flags as globals. The Rust
//!   `TipsNotificationsRanker` holds a `FeatureList` that
//!   `TipsNotificationsRanker::get_config` takes, and the flags of the
//!   priority list are read from it. The power user model does not read any
//!   parameter, so it takes the flag list in `get_config` only.
//! - `WebBundleBuilder::AddExchange`, `AddIndexEntry` and `AddPrimaryURL`
//!   with a `GURL` use its canonical spec as text. The spec is ASCII.
//! - [`web_bundle_builder`] panics if the CBOR writer fails. The values that
//!   it builds do not make the writer fail.
//! - The `MetadataWriter` calls use the Rust `MetadataWriter` of
//!   `components-segmentation-platform-s1`. Its binned classifier takes
//!   `(f32, String)` bins, as the C++ `std::pair<float, std::string>`.
//! - `UmaFeatureProcessor` does not implement `QueryProcessor`. Its
//!   `QueryProcessor::process` gets only the marker trait
//!   `input_delegate::FeatureProcessorState`, which has no methods, so the
//!   error flag cannot be read through it. The processing is in
//!   `UmaFeatureProcessor::process_state`, which takes
//!   [`uma_feature_processor::UmaProcessorState`]. A caller that holds a
//!   `Box<dyn QueryProcessor>` cannot run this processor until the trait gives
//!   the state. That needs a change in `components-segmentation-platform-s2`.
//! - `processing::Data` of `feature_list_query_processor.h` is in
//!   [`uma_feature_processor::Data`] with the two feature fields that the
//!   processor reads. Its `DataType` is not kept.
//! - The storage service is the trait `UmaStorage`. The processor holds a
//!   `Weak` to it, as the C++ holds a `WeakPtr`. The feature flags are read from
//!   the `FeatureList` that the constructor takes.
//! - The processor and the helper call the database and the aggregator through
//!   `Rc`. The C++ callbacks that hold a `WeakPtr` to the processor hold a `Weak`
//!   to its state.
//! - Callbacks that the C++ posts to the current sequence are posted to the
//!   `TaskQueue` that `process_state` gets.
//! - `FeatureAggregatorImpl::process` and `make_sql_query` give `None` and an
//!   empty query for an `UNKNOWN` aggregation, where the C++ has a NOTREACHED.
//!   The database answers an empty query with an error.
//! - `SegmentationUkmHelper` is a value that the caller owns, and
//!   `get_instance` gives one per thread with the default sampling rate. The
//!   C++ singleton reads the field trial parameters, and no global feature list
//!   exists here.
//! - `base::RandIntInclusive` is `SystemRandom::int_in`. The metric names of the
//!   generated `Segmentation_ModelExecution` builder are written as text, see
//!   the module documentation.
//! - The `VLOG` output of the helper is built and dropped; no log is written.
//!
//! ## Modules

pub mod feature_aggregator_impl;
pub mod power_user_segment;
pub mod segmentation_ukm_helper;
pub mod signal_sample_view;
pub mod tips_notifications_ranker;
pub mod uma_feature_processor;
pub mod web_bundle_builder;

#[cfg(test)]
mod test_support;
