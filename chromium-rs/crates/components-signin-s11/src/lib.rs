// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the files of slice `components-signin-s11`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `components/segmentation_platform/embedder/default_model/device_tier_segment.{h,cc}`
//! - `components/segmentation_platform/embedder/default_model/frequent_feature_user_model.{h,cc}`
//! - `components/segmentation_platform/embedder/default_model/metrics_clustering.{h,cc}`
//! - `components/segmentation_platform/internal/selection/segment_score_provider.{h,cc}`
//! - `components/signin/public/browser/signin_metrics_service.{h,cc}`
//!
//! ## Not ported
//!
//! - None of the functions of the C++ files listed above is left out.
//!
//! ## Tests not ported
//!
//! - `segment_score_provider_unittest.cc`: the tests are ported against a fake
//!   [`SegmentInfoSource`] instead of the `TestSegmentInfoDatabase`, which no
//!   crate provides. The mapping setup of the C++ fixture is not ported,
//!   because the provider does not read it.
//!
//! ## Differences from the C++
//!
//! - `SigninMetricsService` takes the identity manager through
//!   [`public::browser::signin_metrics_service::SigninIdentityManager`]. The real
//!   `IdentityManager` implements it, and the tests use a fake one. The
//!   service and the observer forwarder are held in `Rc`, not raw pointers, so
//!   the identity manager can keep the observer. `Shutdown` and the destructor
//!   stop the observation.
//! - The Dice branches of the C++ (`ENABLE_DICE_SUPPORT`) are ported as built
//!   for desktop, where Dice is enabled.
//! - The metrics of `SigninMetricsService` go to `chromium_base::metrics::Histograms`.
//!   `UmaHistogramCustomTimes` and `UmaHistogramCustomCounts` keep the sample, not
//!   the bucket limits. Times are recorded in milliseconds.
//! - The account management recorder of the service gets its finders from the
//!   constructor argument, since the C++ builds its default finder itself.
//! - `DefaultModelProvider` classes take the feature list, and the sequence
//!   that the C++ gets from `SequencedTaskRunner::GetCurrentDefault()`, as
//!   arguments: `GetConfig(features)` and a `TaskQueue` on `execute_model_with_input`.
//! - `MetricsClustering`: `base::Time::Now()` is the system clock here.
//! - `FrequentFeatureUserModel`: the C++ `int += float` sum is computed in
//!   `f32` and cut to `i32`, as the C++ implicit conversion does.
//! - `SegmentScoreProvider` gets its database through [`SegmentInfoSource`].
//!   The C++ `SegmentInfoDatabase*` is a borrow here, and the provider reads
//!   the database only in `initialize`.

pub mod embedder {
    pub mod default_model {
        pub mod device_tier_segment;
        pub mod frequent_feature_user_model;
        pub mod metrics_clustering;
    }
}

pub mod public {
    pub mod browser {
        pub mod signin_metrics_service;
    }
}

pub mod internal {
    pub mod selection {
        pub mod segment_score_provider;
    }
}

#[cfg(test)]
mod test_support;
