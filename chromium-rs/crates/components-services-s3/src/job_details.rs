// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/background_fetch/job_details.h` and `.cc`.
//!
//! The byte counters use wrapping arithmetic, as the C++ `uint64_t` does.

use std::collections::BTreeMap;
use std::rc::Weak;

use content_public_s7::background_fetch_delegate::BackgroundFetchDelegateClient;
use content_public_s7::background_fetch_description::BackgroundFetchDescription;

/// The state of one Background Fetch job.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Pending, and will start paused.
    PendingWillStartPaused,
    /// Pending, and will start downloading.
    PendingWillStartDownloading,
    /// Started, but paused.
    StartedButPaused,
    /// Started, and downloading.
    StartedAndDownloading,
    /// The job was aborted.
    Cancelled,
    /// All requests were processed, successfully or not.
    DownloadsComplete,
    /// The completion event (success, fail, abort) has been dispatched.
    JobComplete,
}

/// The data of one request of a job.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RequestData {
    /// Whether the request has an upload body.
    pub status: RequestStatus,
    pub body_size_bytes: u64,
    pub in_progress_uploaded_bytes: u64,
    pub in_progress_downloaded_bytes: u64,
}

/// `JobDetails::RequestData::Status`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RequestStatus {
    Absent,
    Included,
}

impl RequestData {
    /// `RequestData(bool has_upload_data)`.
    pub fn new(has_upload_data: bool) -> Self {
        Self {
            status: if has_upload_data {
                RequestStatus::Included
            } else {
                RequestStatus::Absent
            },
            body_size_bytes: 0,
            in_progress_uploaded_bytes: 0,
            in_progress_downloaded_bytes: 0,
        }
    }
}

/// The details of a job. Not copyable.
pub struct JobDetails {
    /// The client that receives the progress. Held weakly, as in the C++.
    pub client: Option<Weak<dyn BackgroundFetchDelegateClient>>,
    /// The GUIDs of the DownloadService requests that are being processed.
    pub current_fetch_guids: BTreeMap<String, RequestData>,
    pub job_state: State,
    /// The description of the fetch. Set before the job is used.
    pub fetch_description: Option<Box<BackgroundFetchDescription>>,
    pub cancelled_from_ui: bool,
    /// Runs when the job resumes.
    pub on_resume: Option<Box<dyn FnOnce()>>,
}

impl Default for JobDetails {
    /// `JobDetails()`. The job starts with the state `PendingWillStartPaused`
    /// here, as the C++ leaves it unset.
    fn default() -> Self {
        Self {
            client: None,
            current_fetch_guids: BTreeMap::new(),
            job_state: State::PendingWillStartPaused,
            fetch_description: None,
            cancelled_from_ui: false,
            on_resume: None,
        }
    }
}

impl JobDetails {
    /// The description.
    ///
    /// # Panics
    ///
    /// Panics if no description is set.
    fn description(&self) -> &BackgroundFetchDescription {
        self.fetch_description
            .as_deref()
            .expect("JobDetails::fetch_description is not set")
    }

    /// `MarkJobAsStarted()`.
    pub fn mark_job_as_started(&mut self) {
        if self.job_state == State::PendingWillStartDownloading {
            self.job_state = State::StartedAndDownloading;
        } else if self.job_state == State::PendingWillStartPaused {
            self.job_state = State::StartedButPaused;
        }
    }

    /// `UpdateJobOnDownloadComplete(download_guid)`.
    ///
    /// # Panics
    ///
    /// Panics if no description is set.
    pub fn update_job_on_download_complete(&mut self, download_guid: &str) {
        let description = self
            .fetch_description
            .as_deref_mut()
            .expect("JobDetails::fetch_description is not set");
        description.completed_requests = description.completed_requests.wrapping_add(1);
        if description.completed_requests == description.total_requests {
            self.job_state = State::DownloadsComplete;
        }
        self.current_fetch_guids.remove(download_guid);
    }

    /// `GetTotalBytes()`: the total number of bytes to process, or `u64::MAX`
    /// (the C++ `-1`) when progress is not reported by size.
    pub fn get_total_bytes(&self) -> u64 {
        if !self.should_report_progress_by_size() {
            return u64::MAX;
        }
        // Once all downloads are complete, the total is the processed bytes, in
        // case the given totals were too high. This avoids the progress bar
        // jumping.
        let description = self.description();
        let completed_bytes = description
            .downloaded_bytes
            .wrapping_add(description.uploaded_bytes);
        let total_bytes = description
            .download_total_bytes
            .wrapping_add(description.upload_total_bytes);
        if self.job_state == State::DownloadsComplete {
            completed_bytes
        } else {
            total_bytes
        }
    }

    /// `GetProcessedBytes()`: downloaded, uploaded and in-progress bytes.
    pub fn get_processed_bytes(&self) -> u64 {
        let description = self.description();
        description
            .downloaded_bytes
            .wrapping_add(description.uploaded_bytes)
            .wrapping_add(self.get_in_progress_bytes())
    }

    /// `GetDownloadedBytes()`: the downloaded bytes, including those of the
    /// requests in progress.
    pub fn get_downloaded_bytes(&self) -> u64 {
        self.current_fetch_guids.values().fold(
            self.description().downloaded_bytes,
            |bytes, current_fetch| bytes.wrapping_add(current_fetch.in_progress_downloaded_bytes),
        )
    }

    /// `GetInProgressBytes()`: the bytes of the requests in progress.
    pub fn get_in_progress_bytes(&self) -> u64 {
        self.current_fetch_guids
            .values()
            .fold(0u64, |bytes, current_fetch| {
                bytes
                    .wrapping_add(current_fetch.in_progress_downloaded_bytes)
                    .wrapping_add(current_fetch.in_progress_uploaded_bytes)
            })
    }

    /// `IsComplete()`: finished successfully, not aborted.
    pub fn is_complete(&self) -> bool {
        self.job_state == State::JobComplete
    }

    /// `UpdateInProgressBytes(download_guid, bytes_uploaded, bytes_downloaded)`.
    ///
    /// # Panics
    ///
    /// Panics if `download_guid` is not a current request (the C++ `CHECK`).
    pub fn update_in_progress_bytes(
        &mut self,
        download_guid: &str,
        bytes_uploaded: u64,
        bytes_downloaded: u64,
    ) {
        let request_data = self
            .current_fetch_guids
            .get_mut(download_guid)
            .expect("JobDetails::update_in_progress_bytes: unknown download guid");
        // Once download bytes arrive, the upload is complete and is counted in
        // `uploaded_bytes`.
        request_data.in_progress_uploaded_bytes = if bytes_downloaded > 0 {
            0
        } else {
            bytes_uploaded
        };
        request_data.in_progress_downloaded_bytes = bytes_downloaded;
    }

    /// `ShouldReportProgressBySize()`.
    ///
    /// # Panics
    ///
    /// Panics if no description is set.
    pub fn should_report_progress_by_size(&self) -> bool {
        let description = self.description();
        if description.download_total_bytes == 0 {
            // The download total was not set, so progress cannot be by size.
            return false;
        }
        if description.completed_requests < description.total_requests
            && self.get_downloaded_bytes() > description.download_total_bytes
        {
            // The download total was set too low.
            return false;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn description(total_requests: i32, download_total: u64) -> Box<BackgroundFetchDescription> {
        Box::new(BackgroundFetchDescription::new(
            "job".to_owned(),
            Default::default(),
            "title".to_owned(),
            Default::default(),
            0,
            total_requests,
            0,
            0,
            download_total,
            0,
            Vec::new(),
            false,
            None,
        ))
    }

    fn job(total_requests: i32, download_total: u64) -> JobDetails {
        JobDetails {
            fetch_description: Some(description(total_requests, download_total)),
            ..Default::default()
        }
    }

    #[test]
    fn mark_job_as_started_moves_pending_states() {
        let mut details = job(1, 100);
        details.job_state = State::PendingWillStartDownloading;
        details.mark_job_as_started();
        assert_eq!(details.job_state, State::StartedAndDownloading);

        details.job_state = State::PendingWillStartPaused;
        details.mark_job_as_started();
        assert_eq!(details.job_state, State::StartedButPaused);

        details.job_state = State::Cancelled;
        details.mark_job_as_started();
        assert_eq!(details.job_state, State::Cancelled);
    }

    #[test]
    fn progress_by_size_and_totals() {
        let mut details = job(2, 100);
        details.job_state = State::StartedAndDownloading;
        assert!(details.should_report_progress_by_size());
        assert_eq!(details.get_total_bytes(), 100);

        details
            .current_fetch_guids
            .insert("g1".to_owned(), RequestData::new(true));
        details.update_in_progress_bytes("g1", 7, 30);
        assert_eq!(details.get_downloaded_bytes(), 30);
        assert_eq!(details.get_in_progress_bytes(), 30);
        assert_eq!(details.get_processed_bytes(), 30);
    }

    #[test]
    fn no_total_means_no_progress_by_size() {
        let details = job(2, 0);
        assert!(!details.should_report_progress_by_size());
        assert_eq!(details.get_total_bytes(), u64::MAX);
    }

    #[test]
    fn downloads_set_too_low_means_no_progress_by_size() {
        let mut details = job(2, 10);
        details
            .current_fetch_guids
            .insert("g1".to_owned(), RequestData::new(false));
        details.update_in_progress_bytes("g1", 0, 50);
        assert!(!details.should_report_progress_by_size());
        assert_eq!(details.get_total_bytes(), u64::MAX);
    }

    #[test]
    fn upload_is_dropped_once_download_starts() {
        let mut details = job(1, 100);
        details
            .current_fetch_guids
            .insert("g".to_owned(), RequestData::new(true));
        details.update_in_progress_bytes("g", 20, 0);
        assert_eq!(details.get_in_progress_bytes(), 20);
        details.update_in_progress_bytes("g", 20, 5);
        assert_eq!(details.get_in_progress_bytes(), 5);
        assert_eq!(
            details.current_fetch_guids["g"].in_progress_uploaded_bytes,
            0
        );
    }

    #[test]
    fn last_download_completes_the_downloads() {
        let mut details = job(2, 100);
        details.job_state = State::StartedAndDownloading;
        if let Some(description) = details.fetch_description.as_mut() {
            description.downloaded_bytes = 90;
        }
        details
            .current_fetch_guids
            .insert("a".to_owned(), RequestData::new(false));
        details
            .current_fetch_guids
            .insert("b".to_owned(), RequestData::new(false));

        details.update_job_on_download_complete("a");
        assert_eq!(details.job_state, State::StartedAndDownloading);
        assert_eq!(
            details
                .fetch_description
                .as_ref()
                .map(|d| d.completed_requests),
            Some(1)
        );
        assert!(!details.current_fetch_guids.contains_key("a"));

        details.update_job_on_download_complete("b");
        assert_eq!(details.job_state, State::DownloadsComplete);
        // Complete: the total is the completed bytes.
        assert_eq!(details.get_total_bytes(), 90);
        assert!(!details.is_complete());
        details.job_state = State::JobComplete;
        assert!(details.is_complete());
    }

    #[test]
    fn request_data_status_follows_upload() {
        assert_eq!(RequestData::new(true).status, RequestStatus::Included);
        assert_eq!(RequestData::new(false).status, RequestStatus::Absent);
    }
}
