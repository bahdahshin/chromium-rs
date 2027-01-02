// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/background_fetch_description.h` and `.cc`.

use net_base_s4::isolation_info::IsolationInfo;
use third_party_api::skia::Bitmap;
use url_s3::origin::Origin;

/// `content::BackgroundFetchDescription`: everything needed to create a
/// BackgroundFetch download job.
#[derive(Clone, Debug)]
pub struct BackgroundFetchDescription {
    /// Fetch identifiers: the unique ID of the job.
    pub job_unique_id: String,
    /// The origin of the fetch.
    pub origin: Origin,
    /// UI params: the title of the fetch.
    pub title: String,
    /// UI params: the icon of the fetch.
    pub icon: Bitmap,
    /// Progress trackers.
    pub completed_requests: i32,
    /// Progress trackers.
    pub total_requests: i32,
    /// Progress trackers, in bytes.
    pub downloaded_bytes: u64,
    /// Progress trackers, in bytes.
    pub uploaded_bytes: u64,
    /// Progress trackers, in bytes.
    pub download_total_bytes: u64,
    /// Progress trackers, in bytes.
    pub upload_total_bytes: u64,
    /// Initialization params: the GUIDs of the downloads in progress.
    pub outstanding_guids: Vec<String>,
    /// Initialization params.
    pub start_paused: bool,
    /// Network params. Generally present, but absent for fetches that were
    /// started before this was added.
    pub isolation_info: Option<IsolationInfo>,
}

impl BackgroundFetchDescription {
    /// `BackgroundFetchDescription::BackgroundFetchDescription`.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        job_unique_id: String,
        origin: Origin,
        title: String,
        icon: Bitmap,
        completed_requests: i32,
        total_requests: i32,
        downloaded_bytes: u64,
        uploaded_bytes: u64,
        download_total_bytes: u64,
        upload_total_bytes: u64,
        outstanding_guids: Vec<String>,
        start_paused: bool,
        isolation_info: Option<IsolationInfo>,
    ) -> Self {
        BackgroundFetchDescription {
            job_unique_id,
            origin,
            title,
            icon,
            completed_requests,
            total_requests,
            downloaded_bytes,
            uploaded_bytes,
            download_total_bytes,
            upload_total_bytes,
            outstanding_guids,
            start_paused,
            isolation_info,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_keeps_every_field() {
        let description = BackgroundFetchDescription::new(
            "job".to_string(),
            Origin::default(),
            "title".to_string(),
            Bitmap::default(),
            1,
            4,
            10,
            20,
            30,
            40,
            vec!["guid".to_string()],
            true,
            None,
        );
        assert_eq!(description.job_unique_id, "job");
        assert_eq!(description.title, "title");
        assert_eq!(description.completed_requests, 1);
        assert_eq!(description.total_requests, 4);
        assert_eq!(description.upload_total_bytes, 40);
        assert_eq!(description.outstanding_guids, vec!["guid".to_string()]);
        assert!(description.start_paused);
        assert!(description.isolation_info.is_none());
    }
}
