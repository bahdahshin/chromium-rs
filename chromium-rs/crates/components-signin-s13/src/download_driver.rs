// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/download/internal/background_service/download_driver.h`.
//!
//! The C++ `DownloadDriver::Client` is a nested class. Rust has no nested
//! traits, so it is [`DownloadDriverClient`]. The client pointer that
//! `Initialize` takes is a `Weak` reference, because the C++ pointer is not
//! owned by the driver either.
//!
//! `scoped_refptr` fields are `Option<Rc<_>>`, and `std::optional` is
//! `Option`. `std::set` is a `BTreeSet`. `base::FilePath` is a `Path`.
//! `DownloadDriver::Resume` is a provided method that calls
//! `resume_with_factory` with no factory and no optional arguments.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::path::Path;
use std::rc::{Rc, Weak};

use chromium_mojom::services::network::public::mojom::fetch_api::RequestMode;
use components_contextual_tasks_s1::driver_entry::DriverEntry;
use components_download_s1::download_params::RequestParams;
use net_base_s4::isolation_info::IsolationInfo;
use net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag;
use services_network_s1::resource_request_body::ResourceRequestBody;
use services_network_s1::shared_url_loader_factory::SharedURLLoaderFactory;
use url_s3::origin::Origin;

/// `download::FailureType`.
#[repr(i32)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FailureType {
    #[default]
    NotRecoverable = 0,
    Recoverable = 1,
}

/// `DownloadDriver::Client`: the callbacks that the driver calls on the
/// download service.
pub trait DownloadDriverClient {
    /// `OnDriverReady`.
    fn on_driver_ready(&mut self, success: bool);
    /// `OnDriverHardRecoverComplete`.
    fn on_driver_hard_recover_complete(&mut self, success: bool);
    /// `OnDownloadCreated`.
    fn on_download_created(&mut self, download: &DriverEntry);
    /// `OnDownloadFailed`.
    fn on_download_failed(&mut self, download: &DriverEntry, failure_type: FailureType);
    /// `OnDownloadSucceeded`.
    fn on_download_succeeded(&mut self, download: &DriverEntry);
    /// `OnDownloadUpdated`.
    fn on_download_updated(&mut self, download: &DriverEntry);
    /// `IsTrackingDownload`.
    fn is_tracking_download(&self, guid: &str) -> bool;
    /// `OnUploadProgress`.
    fn on_upload_progress(&self, guid: &str, bytes_uploaded: u64);
}

/// `download::DownloadDriver`: the interface of the platform download driver.
pub trait DownloadDriver {
    /// `Initialize(Client*)`.
    fn initialize(&mut self, client: Weak<RefCell<dyn DownloadDriverClient>>);
    /// `HardRecover()`.
    fn hard_recover(&mut self);
    /// `IsReady()`.
    fn is_ready(&self) -> bool;
    /// `Start`.
    fn start(
        &mut self,
        request_params: &RequestParams,
        guid: &str,
        file_path: &Path,
        post_body: Option<Rc<ResourceRequestBody>>,
        traffic_annotation: &NetworkTrafficAnnotationTag,
    );
    /// `Remove`.
    fn remove(&mut self, guid: &str, remove_file: bool);
    /// `Pause`.
    fn pause(&mut self, guid: &str);
    /// `Resume`: `ResumeWithFactory` with no factory and no optional values.
    fn resume(&mut self, guid: &str) {
        self.resume_with_factory(guid, None, None, None, None);
    }
    /// `ResumeWithFactory`.
    fn resume_with_factory(
        &mut self,
        guid: &str,
        factory: Option<Rc<dyn SharedURLLoaderFactory>>,
        request_initiator: Option<Origin>,
        isolation_info: Option<IsolationInfo>,
        fetch_request_mode: Option<RequestMode>,
    );
    /// `Find`.
    fn find(&self, guid: &str) -> Option<DriverEntry>;
    /// `GetActiveDownloads`.
    fn get_active_downloads(&self) -> BTreeSet<String>;
    /// `EstimateMemoryUsage`.
    fn estimate_memory_usage(&self) -> usize;
}
