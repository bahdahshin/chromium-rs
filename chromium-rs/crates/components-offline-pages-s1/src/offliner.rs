// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/offline_pages/core/background/offliner.h` and `offliner.cc`.
//!
//! `SavePageRequest` is a class of another slice, so the interface takes the
//! request type as a parameter `R`.

/// `Offliner::RequestStatus`. The values are the ones of the histogram
/// `OfflinePagesBackgroundOfflinerRequestStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RequestStatus {
    /// No status determined/reported yet. Interim status, not sent in callback.
    Unknown = 0,
    /// Page loaded but not (yet) saved. Interim status, not sent in callback.
    Loaded = 1,
    /// Offline page snapshot saved.
    Saved = 2,
    /// RequestCoordinator canceled request.
    RequestCoordinatorCanceled = 3,
    /// Loading was canceled.
    LoadingCanceled = 4,
    /// Loader failed to load page because the system or Chrome encountered an
    /// error.
    LoadingFailed = 5,
    /// Failed to save loaded page.
    SaveFailed = 6,
    /// Foreground transition canceled request.
    ForegroundCanceled = 7,
    /// RequestCoordinator canceled request attempt per time limit.
    RequestCoordinatorTimedOut = 8,
    /// Deprecated. The RequestCoordinator did not start loading the request.
    DeprecatedLoadingNotStarted = 9,
    /// Loader failed with hard error so should not retry the request.
    LoadingFailedNoRetry = 10,
    /// Loader failed with some error that suggests we should not continue
    /// processing another request at this time.
    LoadingFailedNoNext = 11,
    /// The RequestCoordinator tried to start loading the request but the
    /// loading request was not accepted.
    LoadingNotAccepted = 12,
    /// The RequestCoordinator did not start loading the request because
    /// updating the status in the request queue failed.
    QueueUpdateFailed = 13,
    /// Scheduler canceled processing of requests.
    BackgroundSchedulerCanceled = 14,
    /// We saved a snapshot on the last retry, after timeout.
    SavedOnLastRetry = 15,
    /// Indicates that attempt failed due to browser being killed.
    BrowserKilled = 16,
    /// The page initiated a download, we denied the downloads.
    LoadingFailedDownload = 17,
    /// The page initiated a download, and we passed it on to downloads.
    DownloadThrottled = 18,
    /// Loader failed to load page due to net error.
    LoadingFailedNetError = 19,
    /// Loader failed to load page due to HTTP error.
    LoadingFailedHttpError = 20,
    /// Loading was deferred because the active tab URL matches.
    LoadingDeferred = 21,
    /// The loaded page has a HTTPS certificate error.
    LoadedPageHasCertificateError = 22,
    /// The loaded page is blocked by SafeBrowsing.
    LoadedPageIsBlocked = 23,
    /// The loaded page is an interstitial or an error page.
    LoadedPageIsChromeInternal = 24,
}

/// `Offliner::ProgressCallback`: reports the bytes received from the network.
pub type ProgressCallback<R> = Box<dyn Fn(&R, i64)>;

/// `Offliner::CompletionCallback`: reports the completion status of a request.
pub type CompletionCallback<R> = Box<dyn FnOnce(&R, RequestStatus)>;

/// `Offliner::CancelCallback`: reports that the cancel operation has completed.
pub type CancelCallback<R> = Box<dyn FnOnce(&R)>;

/// `Offliner`: processes requests to load and save offline pages.
pub trait Offliner<R> {
    /// Processes `request` to load and save an offline page. Returns whether
    /// the request was accepted or not. `completion_callback` is guaranteed to
    /// be called if the request was accepted and `cancel` is not called on it.
    /// `progress_callback` is invoked periodically to report the number of
    /// bytes received from the network.
    fn load_and_save(
        &mut self,
        request: &R,
        completion_callback: CompletionCallback<R>,
        progress_callback: &ProgressCallback<R>,
    ) -> bool;

    /// Clears the currently processing request, if any, and skips running its
    /// completion callback. Returns false if there is nothing to cancel,
    /// otherwise returns true and the canceled request is delivered using
    /// `callback`.
    fn cancel(&mut self, callback: CancelCallback<R>) -> bool;

    /// Terminates a load that is in progress, for example on RAM pressure. It
    /// does nothing if no request is loading.
    fn terminate_load_if_in_progress(&mut self);

    /// Handles a timeout. Returns true if the low bar is met and a snapshot of
    /// the current web contents is tried. The result of offlining is then
    /// provided by the completion callback.
    fn handle_timeout(&mut self, request_id: i64) -> bool;
}

/// `Offliner::RequestStatusToString`.
///
/// # Panics
///
/// Panics on `DeprecatedLoadingNotStarted`, which the C++ `NOTREACHED()`s on.
pub fn request_status_to_string(request_status: RequestStatus) -> &'static str {
    match request_status {
        RequestStatus::Unknown => "UNKNOWN",
        RequestStatus::Loaded => "LOADED",
        RequestStatus::Saved => "SAVED",
        RequestStatus::RequestCoordinatorCanceled => "REQUEST_COORDINATOR_CANCELED",
        RequestStatus::LoadingCanceled => "LOADING_CANCELED",
        RequestStatus::LoadingFailed => "LOADING_FAILED",
        RequestStatus::SaveFailed => "SAVE_FAILED",
        RequestStatus::ForegroundCanceled => "FOREGROUND_CANCELED",
        RequestStatus::RequestCoordinatorTimedOut => "REQUEST_COORDINATOR_TIMED_OUT",
        RequestStatus::DeprecatedLoadingNotStarted => {
            unreachable!("DEPRECATED_LOADING_NOT_STARTED is not used")
        }
        RequestStatus::LoadingFailedNoRetry => "LOADING_FAILED_NO_RETRY",
        RequestStatus::LoadingFailedNoNext => "LOADING_FAILED_NO_NEXT",
        RequestStatus::LoadingNotAccepted => "LOADING_NOT_ACCEPTED",
        RequestStatus::QueueUpdateFailed => "QUEUE_UPDATE_FAILED",
        RequestStatus::BackgroundSchedulerCanceled => "BACKGROUND_SCHEDULER_CANCELED",
        RequestStatus::SavedOnLastRetry => "SAVED_ON_LAST_RETRY",
        RequestStatus::BrowserKilled => "BROWSER_KILLED",
        RequestStatus::LoadingFailedDownload => "LOADING_FAILED_DOWNLOAD",
        RequestStatus::DownloadThrottled => "DOWNLOAD_THROTTLED",
        RequestStatus::LoadingFailedNetError => "LOADING_FAILED_NET_ERROR",
        RequestStatus::LoadingFailedHttpError => "LOADING_FAILED_HTTP_ERROR",
        RequestStatus::LoadingDeferred => "LOADING_DEFERRED",
        RequestStatus::LoadedPageHasCertificateError => "LOADED_PAGE_HAS_CERTIFICATE_ERROR",
        RequestStatus::LoadedPageIsBlocked => "LOADED_PAGE_IS_BLOCKED",
        RequestStatus::LoadedPageIsChromeInternal => "LOADED_PAGE_IS_CHROME_INTERNAL",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_status_names() {
        assert_eq!(request_status_to_string(RequestStatus::Unknown), "UNKNOWN");
        assert_eq!(request_status_to_string(RequestStatus::Saved), "SAVED");
        assert_eq!(
            request_status_to_string(RequestStatus::LoadedPageIsChromeInternal),
            "LOADED_PAGE_IS_CHROME_INTERNAL"
        );
        assert_eq!(RequestStatus::LoadedPageIsChromeInternal as i32, 24);
    }
}
