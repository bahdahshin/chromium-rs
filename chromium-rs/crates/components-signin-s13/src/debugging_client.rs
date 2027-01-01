// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `DebuggingClient`, from
//! `components/download/internal/background_service/debugging_client.{h,cc}`.
//!
//! The client ignores all events. Its upload data is an empty request.

use chromium_base::task::TaskQueue;
use components_download_s1::client::{
    Client, DownloadRequestParameters, FailureReason, GetUploadDataCallback,
};
use components_download_s2::download_metadata::{CompletionInfo, DownloadMetaData};
use net_http_s1::http_response_headers::HttpResponseHeaders;
use std::rc::Rc;
use url_s2::gurl::GURL;

/// A client for downloads that are started by the debugging surfaces.
///
/// The C++ posts the upload callback to the current sequence. Here the
/// caller gives the [`TaskQueue`] to post to.
pub struct DebuggingClient {
    task_queue: TaskQueue,
}

impl DebuggingClient {
    pub fn new(task_queue: TaskQueue) -> Self {
        Self { task_queue }
    }
}

impl Client for DebuggingClient {
    type CompletionInfo = CompletionInfo;
    type DownloadMetaData = DownloadMetaData;

    fn on_service_initialized(&mut self, _state_lost: bool, _downloads: &[DownloadMetaData]) {}

    fn on_service_unavailable(&mut self) {}

    fn on_download_started(
        &mut self,
        _guid: &str,
        _url_chain: &[GURL],
        _headers: Option<&Rc<HttpResponseHeaders>>,
    ) {
    }

    fn on_download_updated(&mut self, _guid: &str, _bytes_uploaded: u64, _bytes_downloaded: u64) {}

    fn on_download_failed(
        &mut self,
        _guid: &str,
        _completion_info: &CompletionInfo,
        _reason: FailureReason,
    ) {
    }

    fn on_download_succeeded(&mut self, _guid: &str, _completion_info: &CompletionInfo) {
        // The downloaded file is removed after the timeout window in the
        // service, and not by this client.
    }

    fn can_service_remove_downloaded_file(&mut self, _guid: &str, _force_delete: bool) -> bool {
        true
    }

    fn get_upload_data(&mut self, _guid: &str, callback: GetUploadDataCallback) {
        self.task_queue
            .post(move || callback(DownloadRequestParameters::default()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn upload_data_is_posted_as_empty_parameters() {
        let queue = TaskQueue::default();
        let mut client = DebuggingClient::new(queue.clone());
        let received = Rc::new(Cell::new(false));
        let received_in_callback = received.clone();
        client.get_upload_data(
            "guid",
            Box::new(move |parameters: DownloadRequestParameters| {
                assert!(parameters.post_body.is_none());
                assert!(parameters.url_loader_factory.is_none());
                assert!(parameters.initiator.is_none());
                assert!(parameters.isolation_info.is_none());
                received_in_callback.set(true);
            }),
        );
        // The callback is posted, not run here.
        assert!(!received.get());
        queue.run_until_idle();
        assert!(received.get());
    }

    #[test]
    fn can_remove_the_file_always() {
        let mut client = DebuggingClient::new(TaskQueue::default());
        assert!(client.can_service_remove_downloaded_file("guid", false));
        assert!(client.can_service_remove_downloaded_file("guid", true));
    }
}
