// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/background_fetch_delegate.h` and `.cc`.
//!
//! The delegate is used on the UI thread. Its `Client` is held weakly, as the
//! C++ `base::WeakPtr<Client>` is.

use std::rc::{Rc, Weak};

use chromium_mojom::bindings::PendingRemote;
use chromium_mojom::mojo::public::mojom::base::byte_size::ByteSize;
use chromium_mojom::services::network::public::mojom::data_pipe_getter::DataPipeGetter;
use chromium_mojom::services::network::public::mojom::fetch_api::{CredentialsMode, RequestMode};
use net_http_s1::http_request_headers::HttpRequestHeaders;
use net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag;
use services_network_s1::shared_url_loader_factory::SharedURLLoaderFactory;
use third_party_api::skia::Bitmap;
use ui_gfx_s1::geometry::size::Size;
use url_s2::gurl::GURL;

use crate::background_fetch_description::BackgroundFetchDescription;
use crate::background_fetch_response::{BackgroundFetchResponse, BackgroundFetchResult};
use crate::stand_ins::BackgroundFetchFailureReason;

/// `content::BackgroundFetchPermission`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackgroundFetchPermission {
    /// Background Fetch is allowed.
    Allowed,
    /// Background Fetch should be started in a paused state, to let the user
    /// decide whether to continue.
    Ask,
    /// Background Fetch is blocked.
    Blocked,
}

/// `BackgroundFetchDelegate::Client::GetUploadDataResponse`: request
/// parameters that are not persisted and are provided again when a download
/// is resumed after a restart.
#[derive(Default)]
pub struct GetUploadDataResponse {
    /// The request body to use for the download. `None` if there is none.
    pub data_pipe_getter: Option<PendingRemote<dyn DataPipeGetter>>,
    /// The size of the request body.
    pub size: ByteSize,
    /// The custom URLLoaderFactory to use for the request.
    pub url_loader_factory: Option<Rc<dyn SharedURLLoaderFactory>>,
}

/// `BackgroundFetchDelegate::GetUploadDataCallback`.
pub type GetUploadDataCallback = Box<dyn FnOnce(GetUploadDataResponse)>;

/// `BackgroundFetchDelegate::GetIconDisplaySizeCallback`.
pub type GetIconDisplaySizeCallback = Box<dyn FnOnce(Size)>;

/// `BackgroundFetchDelegate::Client`: signals the progress of a background
/// fetch to the fetch. Held by the delegate as a weak pointer.
pub trait BackgroundFetchDelegateClient {
    /// `Client::OnJobCancelled`: the delegate cancelled the whole job, for
    /// example because the user clicked cancel on a notification.
    fn on_job_cancelled(
        &self,
        job_unique_id: &str,
        download_guid: &str,
        reason_to_abort: BackgroundFetchFailureReason,
    );

    /// `Client::OnDownloadStarted`: called after the download has started with
    /// the initial response (headers and URL chain).
    fn on_download_started(
        &self,
        job_unique_id: &str,
        download_guid: &str,
        response: Box<BackgroundFetchResponse>,
    );

    /// `Client::OnDownloadUpdated`: the current progress of the download.
    fn on_download_updated(
        &self,
        job_unique_id: &str,
        download_guid: &str,
        bytes_uploaded: u64,
        bytes_downloaded: u64,
    );

    /// `Client::OnDownloadComplete`: the result of the download.
    fn on_download_complete(
        &self,
        job_unique_id: &str,
        download_guid: &str,
        result: Box<BackgroundFetchResult>,
    );

    /// `Client::OnUIActivated`: the UI of a fetch job was activated.
    fn on_ui_activated(&self, job_unique_id: &str);

    /// `Client::OnUIUpdated`: the UI has been updated.
    fn on_ui_updated(&self, job_unique_id: &str);

    /// `Client::GetUploadData`: the download needs the upload data of
    /// `download_guid`.
    fn get_upload_data(
        &self,
        job_unique_id: &str,
        download_guid: &str,
        callback: GetUploadDataCallback,
    );
}

/// `content::BackgroundFetchDelegate`: launches background fetches, in
/// general through the DownloadService or DownloadManager. Used on the UI
/// thread.
pub trait BackgroundFetchDelegate {
    /// `BackgroundFetchDelegate::GetIconDisplaySize`: the size of the icon
    /// shown with the Background Fetch UI.
    fn get_icon_display_size(&self, callback: GetIconDisplaySizeCallback);

    /// `BackgroundFetchDelegate::CreateDownloadJob`: creates a download group
    /// identified by the unique ID of the description. Updates are
    /// communicated to `client`.
    fn create_download_job(
        &self,
        client: Weak<dyn BackgroundFetchDelegateClient>,
        fetch_description: Box<BackgroundFetchDescription>,
    );

    /// `BackgroundFetchDelegate::DownloadUrl`: a new download identified by
    /// `download_guid` in the job `job_unique_id`.
    #[allow(clippy::too_many_arguments)]
    fn download_url(
        &self,
        job_unique_id: &str,
        download_guid: &str,
        method: &str,
        url: &GURL,
        credentials_mode: CredentialsMode,
        request_mode: RequestMode,
        traffic_annotation: &NetworkTrafficAnnotationTag,
        headers: &HttpRequestHeaders,
        has_request_body: bool,
        url_loader_factory: Rc<dyn SharedURLLoaderFactory>,
    );

    /// `BackgroundFetchDelegate::Abort`: aborts the downloads of a job.
    fn abort(&self, job_unique_id: &str);

    /// `BackgroundFetchDelegate::MarkJobComplete`: called after the fetch has
    /// completed, so that the delegate can clean up.
    fn mark_job_complete(&self, job_unique_id: &str);

    /// `BackgroundFetchDelegate::UpdateUI`: sets a new title or icon for the
    /// UI of the job. `None` keeps the current value.
    fn update_ui(&self, job_unique_id: &str, title: Option<&str>, icon: Option<&Bitmap>);
}
