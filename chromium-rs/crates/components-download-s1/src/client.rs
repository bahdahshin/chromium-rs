// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/download/public/background_service/client.h` and
//! `client.cc`.

use std::rc::Rc;

use net_base_s4::isolation_info::IsolationInfo;
use net_http_s1::http_response_headers::HttpResponseHeaders;
use services_network_s1::resource_request_body::ResourceRequestBody;
use services_network_s1::shared_url_loader_factory::SharedURLLoaderFactory;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

/// Contains request parameters that are not persisted and need to be
/// re-provided by the client when a download is resumed after a restart.
#[derive(Default)]
pub struct DownloadRequestParameters {
    /// The request body to use for the download.
    pub post_body: Option<Rc<ResourceRequestBody>>,
    /// The custom URLLoaderFactory to use for the request.
    pub url_loader_factory: Option<Rc<dyn SharedURLLoaderFactory>>,
    /// The initiator of the request.
    pub initiator: Option<Origin>,
    /// The IsolationInfo to use for the request.
    pub isolation_info: Option<IsolationInfo>,
}

/// `GetUploadDataCallback`: receives the request parameters from the client.
pub type GetUploadDataCallback = Box<dyn FnOnce(DownloadRequestParameters)>;

/// Used by `OnDownloadFailed` to determine the reason of the abort.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FailureReason {
    /// Used when the download has been aborted after reaching a threshold where
    /// we decide it is not worth attempting to start again. This could be
    /// either due to a specific number of failed retry attempts or a specific
    /// number of wasted bytes due to the download restarting.
    Network,
    /// Used when the download was not completed before the
    /// DownloadParams::cancel_after timeout.
    TimedOut,
    /// Used when the upload data was not received from the client before
    /// timeout.
    UploadTimedOut,
    /// Used when the download was cancelled by the Client.
    Cancelled,
    /// Used when the download was aborted by the Client in response to the
    /// download starting (see OnDownloadStarted()).
    Aborted,
    /// Used when the failure reason is unknown. This generally means that we
    /// detect that the download failed during a restart, but aren't sure
    /// exactly what triggered the failure before shutdown.
    Unknown,
}

/// The Client interface required by any feature that wants to start a download
/// through the DownloadService. Should be registered immediately at startup
/// when the DownloadService is created (see the factory).
///
/// Clients must track their own download state and ignore callbacks that are
/// no longer relevant, including callbacks received after cancellation. See
/// BackgroundDownloadService::CancelDownload().
///
/// `CompletionInfo` and `DownloadMetaData` are defined in
/// `download_metadata.h`, which no crate ports yet. Clients choose them.
pub trait Client {
    /// `download::CompletionInfo`.
    type CompletionInfo;
    /// `download::DownloadMetaData`.
    type DownloadMetaData;

    /// Called when the DownloadService is initialized and ready to be
    /// interacted with. `downloads` is a list of all downloads the
    /// DownloadService is aware of that are associated with this Client,
    /// including in-progress downloads and recently completed downloads.
    /// If `state_lost` is true, the service ran into an error initializing and
    /// had to destroy all internal persisted state. At this point any saved
    /// files might not be available and any previously scheduled downloads are
    /// gone.
    fn on_service_initialized(&mut self, state_lost: bool, downloads: &[Self::DownloadMetaData]);

    /// Called when the DownloadService fails to initialize and should not be
    /// used.
    fn on_service_unavailable(&mut self);

    /// Will be called when a download has been started and the headers have
    /// been retrieved. The download will be downloading at the time this call
    /// is made.
    fn on_download_started(
        &mut self,
        guid: &str,
        url_chain: &[GURL],
        headers: Option<&Rc<HttpResponseHeaders>>,
    ) {
        let _ = (guid, url_chain, headers);
    }

    /// Will be called when there is an update to the current progress state of
    /// the underlying download. Note that `bytes_downloaded` may go backwards if
    /// the download had to be started over from the beginning due to an
    /// interruption. This will be called frequently if the download is actively
    /// downloading, with byte updates coming in as they are processed by the
    /// internal download driver.
    fn on_download_updated(&mut self, guid: &str, bytes_uploaded: u64, bytes_downloaded: u64) {
        let _ = (guid, bytes_uploaded, bytes_downloaded);
    }

    /// Called when a download failed. Check [`FailureReason`] for a list of
    /// possible reasons why this failure occurred. Note that this will also be
    /// called for cancelled downloads. The `CompletionInfo` will be provided
    /// with the URL chain and response headers filled in if available.
    fn on_download_failed(
        &mut self,
        guid: &str,
        completion_info: &Self::CompletionInfo,
        reason: FailureReason,
    ) {
        let _ = (guid, completion_info, reason);
    }

    /// Called when a download has been successfully completed. The file and the
    /// database record will be automatically removed if it is not renamed or
    /// deleted after a window of time (12 hours, but finch configurable). The
    /// timeout is meant to be a failsafe to ensure that we clean up properly.
    /// On iOS, the client needs to move the file immediately, and the file is
    /// supposed to be deleted on next Chrome launch.
    fn on_download_succeeded(&mut self, guid: &str, completion_info: &Self::CompletionInfo);

    /// Called by the service to ask the client whether it is okay to remove a
    /// completed file. If true, the file is deleted. If false, the file life
    /// time is granted another grace period (12 hours, configurable) after which
    /// the service will try again. If `force_delete` is true which happens when
    /// the file was completed too long ago, the file will be deleted regardless
    /// of the outcome of this function.
    fn can_service_remove_downloaded_file(&mut self, guid: &str, force_delete: bool) -> bool;

    /// Called by the service to ask the client to provide the upload data. The
    /// client is responsible for calling `callback` with an appropriate
    /// request body, or with an empty body if it is a regular download. Not
    /// supported on iOS.
    fn get_upload_data(&mut self, guid: &str, callback: GetUploadDataCallback);

    /// Called by the service to ask whether the client needs to repopulate
    /// request parameters (e.g. re-providing URLLoaderFactory) upon a restart.
    fn requires_custom_request_parameters(&self) -> bool {
        false
    }
}
