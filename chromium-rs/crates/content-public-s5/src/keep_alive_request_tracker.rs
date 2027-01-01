// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/keep_alive_request_tracker.h` and
//! `keep_alive_request_tracker.cc`.
//!
//! The tracker follows a fetch keepalive request through its stages, and
//! passes each stage to the metrics of the embedder. In C++ the metrics are
//! the subclass, which overrides `AddStageMetrics`. Here they are a type
//! parameter, which implements [`KeepAliveStageMetrics`].

use chromium_mojom::services::network::public::mojom::url_loader_completion_status::URLLoaderCompletionStatus;
use std::fmt;

/// `KeepAliveRequestTracker::RequestType`: the kind of request that is tracked.
/// The values are persisted to logs, and are never renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum RequestType {
    /// `kFetch`.
    Fetch = 0,
    // `kAttribution = 1` is obsolete, and is not used.
    /// `kFetchLater`.
    FetchLater = 2,
}

impl RequestType {
    /// `kMaxValue`, which is `kFetchLater`.
    pub const MAX_VALUE: Self = Self::FetchLater;
}

/// `KeepAliveRequestTracker::RequestStageType`: a stage of the request. The
/// values are persisted to logs, and are never renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum RequestStageType {
    /// `kLoaderCreated`: the browser-side loader is created.
    LoaderCreated = 0,
    /// `kRequestStarted`: the loader starts to load the request.
    RequestStarted = 1,
    /// `kFirstRedirectReceived`.
    FirstRedirectReceived = 2,
    /// `kSecondRedirectReceived`.
    SecondRedirectReceived = 3,
    /// `kThirdOrLaterRedirectReceived`.
    ThirdOrLaterRedirectReceived = 4,
    /// `kResponseReceived`.
    ResponseReceived = 5,
    /// `kRequestFailed`.
    RequestFailed = 6,
    /// `kLoaderDisconnectedFromRenderer`.
    LoaderDisconnectedFromRenderer = 7,
    /// `kRequestCancelledByRenderer`. Only for [`RequestType::FetchLater`].
    RequestCancelledByRenderer = 8,
    /// `kRequestCancelledAfterTimeLimit`: the loader cancels everything after
    /// it has been disconnected from the renderer for a time limit.
    RequestCancelledAfterTimeLimit = 9,
    /// `kBrowserShutdown`.
    BrowserShutdown = 10,
    /// `kLoaderCompleted`.
    LoaderCompleted = 11,
    /// `kRequestRetried`: the loader retried the request from the beginning.
    RequestRetried = 12,
    /// `kRequestBlockedByClient`.
    RequestBlockedByClient = 13,
}

impl RequestStageType {
    /// `kMaxValue`, which is `kRequestBlockedByClient`.
    pub const MAX_VALUE: Self = Self::RequestBlockedByClient;
}

impl fmt::Display for RequestStageType {
    /// The `operator<<` of the C++: the name of the stage.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::LoaderCreated => "Loader Created",
            Self::RequestStarted => "Request Started",
            Self::FirstRedirectReceived => "First Redirect Received",
            Self::SecondRedirectReceived => "Second Redirect Received",
            Self::ThirdOrLaterRedirectReceived => "Third or Later Redirect Received",
            Self::ResponseReceived => "Response Received",
            Self::RequestFailed => "Request Failed",
            Self::LoaderDisconnectedFromRenderer => "Loader Disconnected from Renderer",
            Self::RequestCancelledByRenderer => "Request Cancelled by Renderer",
            Self::RequestCancelledAfterTimeLimit => "Request Cancelled after Time Limit",
            Self::BrowserShutdown => "Browser Shutdown",
            Self::LoaderCompleted => "Loader Completed",
            Self::RequestRetried => "Request Retried",
            Self::RequestBlockedByClient => "Request Blocked by Client",
        };
        f.write_str(name)
    }
}

/// `KeepAliveRequestTracker::RequestStage`: a stage, and the status of the
/// loader when the stage has one.
#[derive(Clone, Debug)]
pub struct RequestStage {
    /// The stage. Named `type` in C++.
    pub stage_type: RequestStageType,
    /// The status of the loader. `None` when the stage has no status.
    pub status: Option<URLLoaderCompletionStatus>,
}

impl RequestStage {
    /// `RequestStage(type, status)`.
    pub fn new(stage_type: RequestStageType, status: Option<URLLoaderCompletionStatus>) -> Self {
        Self { stage_type, status }
    }

    /// `explicit RequestStage(type)`: a stage without a status.
    pub fn without_status(stage_type: RequestStageType) -> Self {
        Self::new(stage_type, None)
    }
}

/// The part of the subclass of the C++ tracker that the tracker calls.
pub trait KeepAliveStageMetrics {
    /// `AddStageMetrics`: adds the UKM metrics for `stage`. Called before the
    /// stage becomes the current stage.
    fn add_stage_metrics(&mut self, stage: &RequestStage);
}

/// `KeepAliveRequestTracker`, with the metrics `M` of the subclass.
#[derive(Debug)]
pub struct KeepAliveRequestTracker<M> {
    metrics: M,
    request_type: RequestType,
    // The last request stage.
    current_stage: RequestStage,
    // The previous request stage.
    previous_stage: Option<RequestStage>,
    // The number of redirects that the request has had so far.
    num_redirects: u32,
    // The number of retries that the request has had so far.
    num_retries: u32,
}

impl<M: KeepAliveStageMetrics> KeepAliveRequestTracker<M> {
    /// The constructor. The initial stage is `kLoaderCreated`.
    pub fn new(request_type: RequestType, metrics: M) -> Self {
        Self {
            metrics,
            request_type,
            current_stage: RequestStage::without_status(RequestStageType::LoaderCreated),
            previous_stage: None,
            num_redirects: 0,
            num_retries: 0,
        }
    }

    /// `GetRequestType()`: the kind of request that is tracked.
    pub fn request_type(&self) -> RequestType {
        self.request_type
    }

    /// The metrics, as the subclass of the C++ would be.
    pub fn metrics(&self) -> &M {
        &self.metrics
    }

    /// The metrics, mutably.
    pub fn metrics_mut(&mut self) -> &mut M {
        &mut self.metrics
    }

    /// `AdvanceToNextStage`: moves to the stage `next_stage_type`, with its
    /// status.
    ///
    /// # Panics
    ///
    /// Panics when the stage is `kLoaderCreated`, or when a stage has a status
    /// it must not have, or has none when it must have one. These are the
    /// `CHECK`s of the C++.
    pub fn advance_to_next_stage(
        &mut self,
        next_stage_type: RequestStageType,
        next_stage_status: Option<URLLoaderCompletionStatus>,
    ) {
        let next_stage = RequestStage::new(next_stage_type, next_stage_status);
        // kLoaderCreated is the initial stage, which is set by the constructor.
        assert_ne!(next_stage.stage_type, RequestStageType::LoaderCreated);
        match next_stage.stage_type {
            // Rejected by the assertion above.
            RequestStageType::LoaderCreated => unreachable!(),
            RequestStageType::RequestStarted
            | RequestStageType::FirstRedirectReceived
            | RequestStageType::SecondRedirectReceived
            | RequestStageType::ThirdOrLaterRedirectReceived
            | RequestStageType::ResponseReceived
            | RequestStageType::LoaderDisconnectedFromRenderer
            | RequestStageType::RequestCancelledByRenderer
            | RequestStageType::RequestCancelledAfterTimeLimit
            | RequestStageType::BrowserShutdown => {
                assert!(next_stage.status.is_none());
            }
            RequestStageType::RequestFailed
            | RequestStageType::LoaderCompleted
            | RequestStageType::RequestRetried
            | RequestStageType::RequestBlockedByClient => {
                assert!(next_stage.status.is_some());
            }
        }
        self.metrics.add_stage_metrics(&next_stage);
        self.previous_stage = Some(self.current_stage.clone());
        self.current_stage = next_stage;
    }

    /// `GetCurrentStage()`.
    pub fn current_stage(&self) -> &RequestStage {
        &self.current_stage
    }

    /// `GetPreviousStage()`: `None` until the first stage is advanced.
    pub fn previous_stage(&self) -> Option<&RequestStage> {
        self.previous_stage.as_ref()
    }

    /// `GetNextRedirectStageType()`: the stage of the next redirect, from the
    /// number of redirects so far. The third and later redirects share a stage.
    pub fn next_redirect_stage_type(&self) -> RequestStageType {
        match self.num_redirects {
            0 => RequestStageType::FirstRedirectReceived,
            1 => RequestStageType::SecondRedirectReceived,
            _ => RequestStageType::ThirdOrLaterRedirectReceived,
        }
    }

    /// `GetNumRedirects()`.
    pub fn num_redirects(&self) -> u32 {
        self.num_redirects
    }

    /// `IncreaseNumRedirects()`. The count wraps around, as an unsigned integer
    /// does in C++.
    pub fn increase_num_redirects(&mut self) {
        self.num_redirects = self.num_redirects.wrapping_add(1);
    }

    /// `GetNumRetries()`.
    pub fn num_retries(&self) -> u32 {
        self.num_retries
    }

    /// `IncreaseNumRetries()`. The count wraps around, as in C++.
    pub fn increase_num_retries(&mut self) {
        self.num_retries = self.num_retries.wrapping_add(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Recorder {
        stages: Vec<RequestStageType>,
    }

    impl KeepAliveStageMetrics for Recorder {
        fn add_stage_metrics(&mut self, stage: &RequestStage) {
            self.stages.push(stage.stage_type);
        }
    }

    fn tracker() -> KeepAliveRequestTracker<Recorder> {
        KeepAliveRequestTracker::new(RequestType::FetchLater, Recorder::default())
    }

    #[test]
    fn enum_values_are_frozen() {
        assert_eq!(RequestType::Fetch as i32, 0);
        assert_eq!(RequestType::FetchLater as i32, 2);
        assert_eq!(RequestStageType::LoaderCreated as i32, 0);
        assert_eq!(RequestStageType::RequestBlockedByClient as i32, 13);
        assert_eq!(
            RequestStageType::MAX_VALUE,
            RequestStageType::RequestBlockedByClient
        );
        assert_eq!(RequestType::MAX_VALUE, RequestType::FetchLater);
    }

    #[test]
    fn stage_names_match_the_cpp_strings() {
        assert_eq!(
            RequestStageType::LoaderCreated.to_string(),
            "Loader Created"
        );
        assert_eq!(
            RequestStageType::ThirdOrLaterRedirectReceived.to_string(),
            "Third or Later Redirect Received"
        );
        assert_eq!(
            RequestStageType::RequestCancelledAfterTimeLimit.to_string(),
            "Request Cancelled after Time Limit"
        );
        assert_eq!(
            RequestStageType::RequestBlockedByClient.to_string(),
            "Request Blocked by Client"
        );
    }

    #[test]
    fn starts_at_loader_created_without_previous_stage() {
        let tracker = tracker();
        assert_eq!(tracker.request_type(), RequestType::FetchLater);
        assert_eq!(
            tracker.current_stage().stage_type,
            RequestStageType::LoaderCreated
        );
        assert!(tracker.current_stage().status.is_none());
        assert!(tracker.previous_stage().is_none());
        assert_eq!(tracker.num_redirects(), 0);
        assert_eq!(tracker.num_retries(), 0);
    }

    #[test]
    fn advancing_keeps_previous_stage_and_calls_metrics_first() {
        let mut tracker = tracker();
        tracker.advance_to_next_stage(RequestStageType::RequestStarted, None);
        tracker.advance_to_next_stage(RequestStageType::ResponseReceived, None);
        assert_eq!(
            tracker.current_stage().stage_type,
            RequestStageType::ResponseReceived
        );
        assert_eq!(
            tracker.previous_stage().map(|s| s.stage_type),
            Some(RequestStageType::RequestStarted)
        );
        assert_eq!(
            tracker.metrics().stages,
            vec![
                RequestStageType::RequestStarted,
                RequestStageType::ResponseReceived
            ]
        );
    }

    #[test]
    #[should_panic]
    fn advancing_to_loader_created_panics() {
        tracker().advance_to_next_stage(RequestStageType::LoaderCreated, None);
    }

    #[test]
    #[should_panic]
    fn stage_without_status_rejects_a_status() {
        tracker().advance_to_next_stage(
            RequestStageType::RequestStarted,
            Some(URLLoaderCompletionStatus::default()),
        );
    }

    #[test]
    #[should_panic]
    fn failed_stage_requires_a_status() {
        tracker().advance_to_next_stage(RequestStageType::RequestFailed, None);
    }

    #[test]
    fn failed_stage_with_status_is_accepted() {
        let mut tracker = tracker();
        tracker.advance_to_next_stage(
            RequestStageType::RequestFailed,
            Some(URLLoaderCompletionStatus::default()),
        );
        assert!(tracker.current_stage().status.is_some());
        assert_eq!(
            tracker.metrics().stages,
            vec![RequestStageType::RequestFailed]
        );
    }

    #[test]
    fn next_redirect_stage_follows_the_count() {
        let mut tracker = tracker();
        assert_eq!(
            tracker.next_redirect_stage_type(),
            RequestStageType::FirstRedirectReceived
        );
        tracker.increase_num_redirects();
        assert_eq!(
            tracker.next_redirect_stage_type(),
            RequestStageType::SecondRedirectReceived
        );
        tracker.increase_num_redirects();
        assert_eq!(
            tracker.next_redirect_stage_type(),
            RequestStageType::ThirdOrLaterRedirectReceived
        );
        tracker.increase_num_redirects();
        assert_eq!(
            tracker.next_redirect_stage_type(),
            RequestStageType::ThirdOrLaterRedirectReceived
        );
        assert_eq!(tracker.num_redirects(), 3);
    }

    #[test]
    fn retries_are_counted() {
        let mut tracker = tracker();
        tracker.increase_num_retries();
        tracker.increase_num_retries();
        assert_eq!(tracker.num_retries(), 2);
    }
}
