// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/download/public/background_service/download_params.h`
//! and `download_params.cc`.

use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::time::Time;
use chromium_mojom::services::network::public::mojom::fetch_api::{CredentialsMode, RequestMode};
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use net_base_s4::isolation_info::IsolationInfo;
use net_http_s1::http_request_headers::HttpRequestHeaders;
use services_network_s1::shared_url_loader_factory::SharedURLLoaderFactory;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

use crate::clients::DownloadClient;

/// The parameters that determine under what device conditions a download will
/// occur.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SchedulingParams {
    /// Cancel the download after this time. Will cancel in-progress downloads.
    /// `Time::MAX` if not specified. Not supported on iOS.
    pub cancel_time: Time,
    /// The suggested priority. Non-UI priorities may not be honored by the
    /// DownloadService based on internal criteria and settings.
    pub priority: Priority,
    pub network_requirements: NetworkRequirements,
    pub battery_requirements: BatteryRequirements,
    /// Whether starting a `Priority::High` download should be postponed during
    /// an ongoing navigation (already-started downloads are not paused).
    /// `Priority::Low` and `Priority::Normal` downloads always pause during
    /// navigation regardless of this flag. Not supported on iOS.
    pub pause_on_navigation: bool,
}

/// `SchedulingParams::NetworkRequirements`. The C++ `COUNT` value is not a
/// variant.
#[repr(i32)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NetworkRequirements {
    /// The download can occur under all network conditions.
    #[default]
    None = 0,
    /// The download should occur when the network isn't metered. However if the
    /// device does not provide that opportunity over a long period of time, the
    /// DownloadService may start allowing these downloads to run on metered
    /// networks as well.
    Optimistic = 1,
    /// The download can occur only if the network isn't metered.
    Unmetered = 2,
}

/// `SchedulingParams::BatteryRequirements`. The C++ `COUNT` value is not a
/// variant.
#[repr(i32)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BatteryRequirements {
    /// The download can occur under all battery scenarios.
    #[default]
    BatteryInsensitive = 0,
    /// The download can only occur when device is charging or above optimal
    /// battery percentage.
    BatterySensitive = 1,
    /// Download can only occur when the device is charging.
    BatteryCharging = 2,
}

/// `SchedulingParams::Priority`. The C++ `COUNT` value is not a variant.
#[repr(i32)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Priority {
    /// The lowest priority. Requires that the device is idle or Chrome is
    /// running. Gets paused or postponed during on-going navigation.
    Low = 0,
    /// The normal priority. Requires that the device is idle or Chrome is
    /// running. Gets paused or postponed during on-going navigation.
    #[default]
    Normal = 1,
    /// The highest background priority. Does not require the device to be idle.
    High = 2,
    /// The highest priority. This will act (scheduling requirements aside) as a
    /// user-initiated download.
    Ui = 3,
}

impl Priority {
    /// `SchedulingParams::Priority::DEFAULT`, the same value as `Normal`.
    pub const DEFAULT: Priority = Priority::Normal;
}

impl Default for SchedulingParams {
    fn default() -> Self {
        Self {
            cancel_time: Time::MAX,
            priority: Priority::DEFAULT,
            network_requirements: NetworkRequirements::None,
            battery_requirements: BatteryRequirements::BatteryInsensitive,
            pause_on_navigation: false,
        }
    }
}

/// The parameters that define the actual download request to make.
#[derive(Clone)]
pub struct RequestParams {
    pub url: GURL,
    /// The request method ("GET" is the default value).
    pub method: String,
    pub request_headers: HttpRequestHeaders,
    /// If the request will fetch HTTP error response body and treat them as a
    /// successful download. Not supported on iOS.
    pub fetch_error_body: bool,
    /// Whether the download is not trustworthy and requires safe browsing
    /// checks. Not supported on iOS.
    pub require_safety_checks: bool,
    /// The credentials mode of the request. Not supported on iOS.
    pub credentials_mode: CredentialsMode,
    /// The fetch request mode of the request. Not supported on iOS.
    pub fetch_request_mode: RequestMode,
    /// The isolation info of the request, this won't be persisted to db and
    /// will be invalidate during download resumption in new browser session.
    /// Not supported on iOS.
    pub isolation_info: Option<IsolationInfo>,
    /// First-party URL redirect policy: During server redirects, whether the
    /// first-party URL for cookies will need to be changed. Download is normally
    /// considered a main frame navigation. However, this is not true for
    /// background fetch.
    pub update_first_party_url_on_redirect: bool,
    /// The origin that initiated the request. This is used to perform security
    /// checks. Normally, these checks aren't required for downloads, but
    /// necessary for background fetch.
    pub initiator: Option<Origin>,
    /// The custom URLLoaderFactory to use for the request. If None, a default
    /// URLLoaderFactory will be used.
    pub url_loader_factory: Option<Rc<dyn SharedURLLoaderFactory>>,
}

impl RequestParams {
    /// `RequestParams::RequestParams()`.
    pub fn new() -> Self {
        Self {
            url: GURL::default(),
            method: "GET".to_owned(),
            request_headers: HttpRequestHeaders::new(),
            fetch_error_body: false,
            require_safety_checks: true,
            credentials_mode: CredentialsMode::kInclude,
            fetch_request_mode: RequestMode::kNavigate,
            isolation_info: None,
            update_first_party_url_on_redirect: true,
            initiator: None,
            url_loader_factory: None,
        }
    }
}

/// `DownloadParams::CustomData`. Keys and values are bytes: the C++ strings
/// are not checked for UTF-8.
pub type CustomData = BTreeMap<Vec<u8>, Vec<u8>>;

/// `DownloadParams::StartResult`. The C++ `COUNT` value is not a variant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartResult {
    /// The download is accepted and persisted.
    Accepted,
    /// The DownloadService has too many downloads. Backoff and retry.
    Backoff,
    /// The DownloadService has no knowledge of the DownloadClient associated
    /// with this request.
    UnexpectedClient,
    /// Failed to create the download. The guid is already in use.
    UnexpectedGuid,
    /// The download was cancelled by the Client while it was being persisted.
    ClientCancelled,
    /// The DownloadService was unable to accept and persist this download due
    /// to an internal error like the underlying DB store failing to write to
    /// disk.
    InternalError,
}

/// `DownloadParams::StartCallback`: told the guid and the result.
pub type StartCallback = Box<dyn FnOnce(&str, StartResult)>;

/// Parameters of a download to start through the DownloadService.
pub struct DownloadParams {
    /// The feature that is requesting this download.
    pub client: DownloadClient,
    /// A unique GUID that represents this download. See
    /// `base::Uuid::GenerateRandomV4().AsLowercaseString()`.
    pub guid: String,
    /// A callback that will be notified if this download has been accepted and
    /// persisted by the DownloadService. None when the C++ callback is null.
    pub callback: Option<StartCallback>,
    /// Custom key value pair to store custom data for various purposes. Has a
    /// 1024 bytes size limit for each key or value. Will be sent back to
    /// clients when download is completed or failed. Not supported on iOS.
    pub custom_data: CustomData,
    /// The parameters that determine under what device conditions this download
    /// will occur.
    pub scheduling_params: SchedulingParams,
    /// The parameters that define the actual download request to make.
    pub request_params: RequestParams,
    /// Traffic annotation for the network request.
    pub traffic_annotation: MutableNetworkTrafficAnnotationTag,
}

impl Default for DownloadParams {
    /// `DownloadParams::DownloadParams()`: the client is `INVALID`.
    fn default() -> Self {
        Self {
            client: DownloadClient::Invalid,
            guid: String::new(),
            callback: None,
            custom_data: CustomData::new(),
            scheduling_params: SchedulingParams::default(),
            request_params: RequestParams::new(),
            traffic_annotation: MutableNetworkTrafficAnnotationTag::default(),
        }
    }
}

impl Default for RequestParams {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scheduling_params_defaults() {
        let params = SchedulingParams::default();
        assert_eq!(params.cancel_time, Time::MAX);
        assert_eq!(params.priority, Priority::Normal);
        assert_eq!(params.network_requirements, NetworkRequirements::None);
        assert_eq!(
            params.battery_requirements,
            BatteryRequirements::BatteryInsensitive
        );
        assert!(!params.pause_on_navigation);
        assert_eq!(Priority::DEFAULT, Priority::Normal);
    }

    #[test]
    fn request_params_defaults() {
        let params = RequestParams::new();
        assert_eq!(params.method, "GET");
        assert!(!params.fetch_error_body);
        assert!(params.require_safety_checks);
        assert_eq!(params.credentials_mode, CredentialsMode::kInclude);
        assert_eq!(params.fetch_request_mode, RequestMode::kNavigate);
        assert!(params.update_first_party_url_on_redirect);
        assert!(params.isolation_info.is_none());
        assert!(params.initiator.is_none());
        assert!(params.url_loader_factory.is_none());
    }

    #[test]
    fn download_params_defaults() {
        let params = DownloadParams::default();
        assert_eq!(params.client, DownloadClient::Invalid);
        assert!(params.callback.is_none());
        assert!(params.custom_data.is_empty());
        assert_eq!(params.traffic_annotation.unique_id_hash_code, 0);
    }
}
