// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/wallet/core/browser/network/wallet_request.h` and `.cc`: the
//! base of the requests that the Wallet server answers.
//!
//! Differences from the C++:
//!
//! - `net::HttpRequestHeaders` is not in a crate that this crate can depend on,
//!   so the headers are a list of (name, value) pairs.
//! - The request content is the bytes of the serialized proto, so it is a
//!   `Vec<u8>`.
//! - `base::TimeDelta` is a `std::time::Duration` here.
//! - `version_info::GetVersionNumber()` is not in a crate. The version is a
//!   parameter of [`build_client_info`].
//! - `OnResponse` is `&&` in C++, which takes the request by value. Here it takes
//!   a `Box<Self>`, because the trait is used through a trait object.

use std::time::Duration;

use components_offline_pages_s2::wallet_http_client::HttpResponse;

use crate::wallet_api::{ChromeClientInfo, ChromeClientInfoPlatform, ClientInfo};

/// `WalletRequest::WalletNetworkRequestType`. The numbers are persisted to logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WalletNetworkRequestType {
    UpsertPass = 0,
    UpsertPrivatePass = 1,
    GetUnmaskedPrivatePass = 2,
    GetDetailsForUpsertPass = 3,
}

impl WalletNetworkRequestType {
    /// `WalletNetworkRequestType::kMaxValue`.
    pub const MAX_VALUE: Self = Self::GetDetailsForUpsertPass;
}

/// `WalletRequest`.
pub trait WalletRequest {
    /// `GetRequestUrlPath()`: the URL path for this type of request.
    fn get_request_url_path(&self) -> String;

    /// `GetRequestContent()`: the content of the HTTP request.
    fn get_request_content(&self) -> Vec<u8>;

    /// `GetRequestHeaders()`: the HTTP request headers. The default is none.
    fn get_request_headers(&self) -> Vec<(String, String)> {
        Vec::new()
    }

    /// `GetRequestType()`: the type of the request.
    fn get_request_type(&self) -> WalletNetworkRequestType;

    /// `GetTimeout()`: the timeout for the HTTP request.
    fn get_timeout(&self) -> Duration;

    /// `OnResponse(http_response) &&`: handles the response from the server.
    fn on_response(self: Box<Self>, http_response: HttpResponse);
}

/// The platform that the `ClientInfo` reports, as `GetPlatform()` gives it. The
/// ChromeOS branch is selected by the `chromeos` feature of this crate, which
/// stands for `BUILDFLAG(IS_CHROMEOS)`. It is checked before Linux, as in C++.
pub fn get_platform() -> ChromeClientInfoPlatform {
    if cfg!(target_os = "windows") {
        ChromeClientInfoPlatform::Windows
    } else if cfg!(target_os = "macos") {
        ChromeClientInfoPlatform::MacOs
    } else if cfg!(feature = "chromeos") {
        ChromeClientInfoPlatform::ChromeOs
    } else if cfg!(target_os = "linux") {
        ChromeClientInfoPlatform::Linux
    } else if cfg!(target_os = "android") {
        ChromeClientInfoPlatform::Android
    } else if cfg!(target_os = "ios") {
        ChromeClientInfoPlatform::Ios
    } else {
        // Unsupported platforms like Fuchsia.
        ChromeClientInfoPlatform::Unspecified
    }
}

/// `WalletRequest::BuildClientInfo()`. `version` is
/// `version_info::GetVersionNumber()`, which is not in a crate, so the caller
/// gives it.
pub fn build_client_info(version: &str) -> ClientInfo {
    ClientInfo {
        chrome_client_info: Some(ChromeClientInfo {
            version: Some(version.to_string()),
            platform: Some(get_platform()),
            unknown_fields: Vec::new(),
        }),
        unknown_fields: Vec::new(),
    }
}
