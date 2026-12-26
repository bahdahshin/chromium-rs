// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/model_execution/model_execution_fetcher.h`
//! and `model_execution_fetcher.cc`.
//!
//! The C++ `ModelExecutionFetcher` is an abstract class. Here it is the trait
//! [`ModelExecutionFetcher`]. The C++ takes the `signin::IdentityManager*` and
//! the protobuf `request_metadata` message. The identity manager is an
//! associated type, and the request metadata is passed already serialized,
//! since the Rust `Message` trait is not object safe. The protected static
//! `RecordRequestStatusHistogram` is the free function
//! [`record_request_status_histogram`], which takes the histogram recorder.

use chromium_base::metrics::Histograms;
use chromium_base::time::TimeDelta;
use chromium_proto::components::optimization_guide::proto::model_execution::ExecuteResponse;
use components_optimization_guide_s1::feature_keys::ModelBasedCapabilityKey;
use components_optimization_guide_s3::optimization_guide_model_execution_error::OptimizationGuideModelExecutionError;
use components_optimization_guide_s6::optimization_guide_util::get_string_name_for_model_capability_execution_feature;

/// `ModelExecutionFetcherRequestStatus`. The values are recorded in histograms,
/// so they must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum ModelExecutionFetcherRequestStatus {
    Success = 1,
    ResponseError = 2,
    FetcherBusy = 4,
    RequestCanceled = 7,
    UserNotSignedIn = 8,
}

/// `ModelExecuteResponseCallback`: receives the response, or the error.
pub type ModelExecuteResponseCallback =
    Box<dyn FnOnce(Result<ExecuteResponse, OptimizationGuideModelExecutionError>)>;

/// `optimization_guide::ModelExecutionFetcher`.
pub trait ModelExecutionFetcher {
    /// The type of `signin::IdentityManager`.
    type IdentityManager: ?Sized;

    /// `ExecuteModel(feature, identity_manager, request_metadata, timeout,
    /// callback)`. `request_metadata` is the serialized request message.
    fn execute_model(
        &self,
        feature: ModelBasedCapabilityKey,
        identity_manager: Option<&Self::IdentityManager>,
        request_metadata: &[u8],
        timeout: Option<TimeDelta>,
        callback: ModelExecuteResponseCallback,
    );
}

/// `ModelExecutionFetcher::RecordRequestStatusHistogram(feature, status)`.
pub fn record_request_status_histogram(
    histograms: &Histograms,
    feature: ModelBasedCapabilityKey,
    status: ModelExecutionFetcherRequestStatus,
) {
    let name = format!(
        "OptimizationGuide.ModelExecutionFetcher.RequestStatus.{}",
        get_string_name_for_model_capability_execution_feature(feature)
    );
    histograms.record(&name, status as i64);
}
