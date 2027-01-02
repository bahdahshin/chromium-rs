// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The messages of `components/download/internal/background_service/proto`:
//! `entry.proto`, `request.proto` and `scheduling.proto`, package `protodb`.
//!
//! No crate generates these messages yet, so they are written out here as
//! plain structures with the fields of the `.proto` files. A proto2 getter that
//! has no value returns the default of its field, as in C++: the default is the
//! first value of an enum, `0` for numbers, the empty string and false, except
//! for the fields that say otherwise (`require_safety_checks` is true).
//!
//! Fields that hold data from the clients (header names and values, custom
//! data, the target path and the response headers) are bytes, so that they keep
//! every byte. The URLs, the method and the guid are `String`: a canonical URL
//! and a method are ASCII, and a guid is written as ASCII by the service.

/// `protodb::DownloadClient`. Its values are the numbers of the `.proto` file.
#[repr(i32)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DownloadClient {
    #[default]
    Invalid = 0,
    Test = 1,
    Test2 = 2,
    Test3 = 3,
    OfflinePagePrefetch = 4,
    BackgroundFetch = 5,
    Debugging = 6,
    MountainInternal = 7,
    /// Deprecated. Do not reuse this value.
    PluginVmImage = 8,
    OptimizationGuidePredictionModels = 9,
    Bruschetta = 10,
    /// New clients should be added above here.
    Boundary = 11,
}

/// `protodb::Entry_State`: `Entry::State` as stored.
#[repr(i32)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EntryState {
    #[default]
    New = 0,
    Available = 1,
    Active = 2,
    Paused = 3,
    Complete = 4,
}

/// `protodb::SchedulingParams_NetworkRequirements`.
#[repr(i32)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SchedulingNetworkRequirements {
    #[default]
    None = 0,
    Optimistic = 1,
    Unmetered = 2,
}

/// `protodb::SchedulingParams_BatteryRequirements`.
#[repr(i32)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SchedulingBatteryRequirements {
    #[default]
    BatteryInsensitive = 0,
    BatterySensitive = 1,
    BatteryCharging = 2,
}

/// `protodb::SchedulingParams_Priority`.
#[repr(i32)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SchedulingPriority {
    #[default]
    Low = 0,
    Normal = 1,
    High = 2,
    Ui = 3,
}

/// `protodb::SchedulingParams`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SchedulingParams {
    /// Uses the internal time representation.
    pub cancel_time: i64,
    pub priority: SchedulingPriority,
    pub network_requirements: SchedulingNetworkRequirements,
    pub battery_requirements: SchedulingBatteryRequirements,
    pub pause_on_navigation: bool,
}

/// `protodb::RequestHeader`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RequestHeader {
    pub key: Vec<u8>,
    pub value: Vec<u8>,
}

/// `protodb::RequestParams`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RequestParams {
    pub url: String,
    pub method: String,
    pub headers: Vec<RequestHeader>,
    pub fetch_error_body: bool,
    /// `[default = true]`.
    pub require_safety_checks: bool,
    /// `network::mojom::CredentialsMode`. `None` when the field is not set.
    pub credentials_mode: Option<i32>,
    /// `network::mojom::RequestMode`. `None` when the field is not set.
    pub fetch_request_mode: Option<i32>,
}

impl Default for RequestParams {
    fn default() -> Self {
        Self {
            url: String::new(),
            method: String::new(),
            headers: Vec::new(),
            fetch_error_body: false,
            require_safety_checks: true,
            credentials_mode: None,
            fetch_request_mode: None,
        }
    }
}

/// `protodb::CustomData`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CustomData {
    pub key: Vec<u8>,
    pub value: Vec<u8>,
}

/// `protodb::Entry`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    pub name_space: DownloadClient,
    pub guid: String,
    pub scheduling_params: SchedulingParams,
    pub request_params: RequestParams,
    pub state: EntryState,
    pub target_file_path: Vec<u8>,
    pub create_time: i64,
    pub completion_time: i64,
    pub attempt_count: u32,
    pub traffic_annotation: i32,
    pub bytes_downloaded: u64,
    pub last_cleanup_check_time: i64,
    pub resumption_count: u32,
    pub has_upload_data: bool,
    pub url_chain: Vec<String>,
    pub response_headers: Vec<u8>,
    pub did_received_response: bool,
    pub require_response_headers: bool,
    pub custom_data: Vec<CustomData>,
}
