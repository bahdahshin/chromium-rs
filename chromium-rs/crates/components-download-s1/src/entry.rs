// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/download/internal/background_service/entry.h` and
//! `entry.cc`.

use std::path::PathBuf;
use std::rc::Rc;

use chromium_base::time::Time;
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use net_http_s1::http_response_headers::HttpResponseHeaders;
use url_s2::gurl::GURL;

use crate::clients::DownloadClient;
use crate::download_params::{CustomData, DownloadParams, RequestParams, SchedulingParams};

/// `Entry::State`. The C++ `COUNT` value is not a variant.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// A newly added download. The Entry is not guaranteed to be persisted in
    /// the model yet.
    New = 0,
    /// The download has been persisted and is available to start, pending
    /// scheduler criteria.
    Available = 1,
    /// The download is active. The DownloadDriver is aware of it and it is
    /// either being downloaded or suspended by the scheduler due to device
    /// characteristics or throttling.
    Active = 2,
    /// The download has been paused by the owning Client. The download will not
    /// be run until it is resumed by the Client.
    Paused = 3,
    /// The download is 'complete' and successful. At this point we are leaving
    /// this entry around to make sure the files on disk are cleaned up.
    Complete = 4,
}

/// One download, as the download service keeps it.
#[derive(Clone)]
pub struct Entry {
    /// The feature that is requesting this download.
    pub client: DownloadClient,
    /// A unique GUID that represents this download. See
    /// `base::Uuid::GenerateRandomV4().AsLowercaseString()`.
    pub guid: String,
    /// The time when the entry is created.
    pub create_time: Time,
    /// The parameters that determine under what device conditions this download
    /// will occur.
    pub scheduling_params: SchedulingParams,
    /// The parameters that define the actual download request to make.
    pub request_params: RequestParams,
    /// Custom key value pair provided by client and will sent back to client.
    /// See `custom_data` in `DownloadParams` for more details.
    pub custom_data: CustomData,
    /// The state of the download to help the scheduler and loggers make the
    /// right decisions about the download object.
    pub state: State,
    /// Target file path for this download.
    pub target_file_path: PathBuf,
    /// Time the download was marked as complete, `Time::default()` (null) if the
    /// download is not yet complete.
    pub completion_time: Time,
    /// Last time when the entry was checked for cleanup, default is
    /// `completion_time`.
    pub last_cleanup_check_time: Time,
    /// Size of the download file in bytes, 0 if download is not successfully
    /// completed.
    pub bytes_downloaded: u64,
    /// Size of the upload payload in bytes.
    /// NOTE: This value isn't persisted, and there is no need to since there are
    /// no retries for uploads.
    pub bytes_uploaded: u64,
    /// Stores the number of retries for this download.
    pub attempt_count: u32,
    /// Stores the number of resumptions for this download.
    pub resumption_count: u32,
    /// Stores whether this request has some data to be uploaded. This is set to
    /// true only when the client has provided with the upload data and is not
    /// cleared afterwards. Retry and resumption logic are impacted by this.
    pub has_upload_data: bool,
    /// Traffic annotation for the network request.
    pub traffic_annotation: MutableNetworkTrafficAnnotationTag,
    /// The url chain of the download. Download may encounter redirects, and
    /// fetches the content from the last url in the chain.
    pub url_chain: Vec<GURL>,
    /// The response headers for the download request.
    pub response_headers: Option<Rc<HttpResponseHeaders>>,
    /// If the response is received. `response_headers` may be None in the
    /// response for certain protocol, or without network connection.
    pub did_received_response: bool,
    /// If the download requires response headers to be persisted. False for
    /// older proto version.
    pub require_response_headers: bool,
}

impl Default for Entry {
    /// `Entry::Entry()`.
    fn default() -> Self {
        Self {
            client: DownloadClient::Invalid,
            guid: String::new(),
            create_time: Time::default(),
            scheduling_params: SchedulingParams::default(),
            request_params: RequestParams::new(),
            custom_data: CustomData::new(),
            state: State::New,
            target_file_path: PathBuf::new(),
            completion_time: Time::default(),
            last_cleanup_check_time: Time::default(),
            bytes_downloaded: 0,
            bytes_uploaded: 0,
            attempt_count: 0,
            resumption_count: 0,
            has_upload_data: false,
            traffic_annotation: MutableNetworkTrafficAnnotationTag::default(),
            url_chain: Vec::new(),
            response_headers: None,
            did_received_response: false,
            require_response_headers: true,
        }
    }
}

impl Entry {
    /// `Entry::Entry(const DownloadParams& params)`. `now` is the time the
    /// entry is created, which the C++ reads from `base::Time::Now()`.
    pub fn from_params(params: &DownloadParams, now: Time) -> Self {
        Self {
            client: params.client,
            guid: params.guid.clone(),
            create_time: now,
            scheduling_params: params.scheduling_params.clone(),
            request_params: params.request_params.clone(),
            custom_data: params.custom_data.clone(),
            traffic_annotation: params.traffic_annotation.clone(),
            ..Self::default()
        }
    }

    /// `Entry::EstimateMemoryUsage()`. It adds up the bytes of the strings and
    /// of the custom data. `base::trace_event::EstimateMemoryUsage` also counts
    /// container overhead, which is not modelled here.
    pub fn estimate_memory_usage(&self) -> usize {
        let custom_data: usize = self
            .custom_data
            .iter()
            .map(|(key, value)| key.len() + value.len())
            .sum();
        self.guid.len()
            + self.request_params.url.spec().len()
            + self.request_params.method.len()
            + self.request_params.request_headers.to_bytes().len()
            + self.target_file_path.as_os_str().len()
            + custom_data
    }
}

/// `GURL::operator==`: two URLs are equal when their specs are.
fn gurl_equal(a: &GURL, b: &GURL) -> bool {
    a.spec() == b.spec()
}

/// `AreHeadersEqual()`: two missing header sets are equal, and two present sets
/// are equal when their raw headers are.
fn are_headers_equal(
    h1: Option<&Rc<HttpResponseHeaders>>,
    h2: Option<&Rc<HttpResponseHeaders>>,
) -> bool {
    match (h1, h2) {
        (Some(a), Some(b)) => a.raw_headers() == b.raw_headers(),
        (None, None) => true,
        _ => false,
    }
}

impl PartialEq for Entry {
    /// `Entry::operator==`. It compares the fields listed in the C++ function,
    /// and not `isolation_info`, `initiator` or the URL loader factory.
    fn eq(&self, other: &Self) -> bool {
        self.client == other.client
            && self.guid == other.guid
            && self.scheduling_params == other.scheduling_params
            && gurl_equal(&self.request_params.url, &other.request_params.url)
            && self.request_params.method == other.request_params.method
            && self.request_params.request_headers.to_bytes()
                == other.request_params.request_headers.to_bytes()
            && self.state == other.state
            && self.target_file_path == other.target_file_path
            && self.create_time == other.create_time
            && self.completion_time == other.completion_time
            && self.last_cleanup_check_time == other.last_cleanup_check_time
            && self.bytes_downloaded == other.bytes_downloaded
            && self.bytes_uploaded == other.bytes_uploaded
            && self.attempt_count == other.attempt_count
            && self.resumption_count == other.resumption_count
            && self.has_upload_data == other.has_upload_data
            && self.traffic_annotation == other.traffic_annotation
            && self.url_chain.len() == other.url_chain.len()
            && self
                .url_chain
                .iter()
                .zip(other.url_chain.iter())
                .all(|(a, b)| gurl_equal(a, b))
            && are_headers_equal(
                self.response_headers.as_ref(),
                other.response_headers.as_ref(),
            )
            && self.did_received_response == other.did_received_response
            && self.require_response_headers == other.require_response_headers
            && self.custom_data == other.custom_data
    }
}
