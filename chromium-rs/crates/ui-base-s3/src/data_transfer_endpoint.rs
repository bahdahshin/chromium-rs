// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/base/data_transfer_policy/data_transfer_endpoint.h` and `.cc`.
//!
//! A [`DataTransferEndpoint`] says where clipboard data comes from, or goes to:
//! a URL, or a kind of endpoint such as the clipboard history.
//!
//! The enum has the ChromeOS values. On Linux the C++ enum has only the first
//! three values, which are the same numbers here.

use url_s2::gurl::GURL;

/// `ui::EndpointType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EndpointType {
    /// This type should not be used if any of the following types is.
    Default = 0,
    /// A website URL, such as `www.example.com`.
    Url = 1,
    /// The clipboard history UI, which has privileged access to any data.
    ClipboardHistory = 2,
    /// A VM whose type is not identified (ChromeOS).
    UnknownVm = 3,
    /// ARC (ChromeOS).
    Arc = 4,
    /// Borealis OS (ChromeOS).
    Borealis = 5,
    /// Crostini (ChromeOS).
    Crostini = 6,
    /// Deprecated Plugin VM endpoint. Do not reuse (ChromeOS).
    PluginVm = 7,
}

/// `ui::DataTransferEndpointOptions`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DataTransferEndpointOptions {
    /// Whether the user is notified when a transfer is restricted.
    pub notify_if_restricted: bool,
    /// Whether the endpoint is in an off-the-record (incognito) session.
    pub off_the_record: bool,
}

impl Default for DataTransferEndpointOptions {
    fn default() -> Self {
        Self {
            notify_if_restricted: true,
            off_the_record: false,
        }
    }
}

/// `ui::DataTransferEndpoint`: the source or destination of clipboard data.
#[derive(Clone, Debug, PartialEq)]
pub struct DataTransferEndpoint {
    endpoint_type: EndpointType,
    url: Option<GURL>,
    off_the_record: bool,
    notify_if_restricted: bool,
}

impl DataTransferEndpoint {
    /// `DataTransferEndpoint(const GURL& url, options)`. The URL should be valid
    /// (`DCHECK`).
    pub fn from_url(url: GURL, options: DataTransferEndpointOptions) -> Self {
        debug_assert!(url.is_valid());
        Self {
            endpoint_type: EndpointType::Url,
            url: Some(url),
            off_the_record: options.off_the_record,
            notify_if_restricted: options.notify_if_restricted,
        }
    }

    /// `DataTransferEndpoint(EndpointType type, options)`.
    ///
    /// # Panics
    ///
    /// Panics if `endpoint_type` is [`EndpointType::Url`]: the endpoint then needs
    /// a URL (`CHECK_NE`).
    pub fn from_type(endpoint_type: EndpointType, options: DataTransferEndpointOptions) -> Self {
        assert_ne!(endpoint_type, EndpointType::Url);
        Self {
            endpoint_type,
            url: None,
            off_the_record: options.off_the_record,
            notify_if_restricted: options.notify_if_restricted,
        }
    }

    /// `IsUrlType()`.
    pub fn is_url_type(&self) -> bool {
        self.endpoint_type == EndpointType::Url
    }

    /// `GetURL()`: the URL, or none if the endpoint has no URL.
    pub fn get_url(&self) -> Option<&GURL> {
        self.url.as_ref()
    }

    /// `type()`: the endpoint type. The name is `endpoint_type` in Rust, since
    /// `type` is a keyword.
    pub fn endpoint_type(&self) -> EndpointType {
        self.endpoint_type
    }

    /// `off_the_record()`.
    pub fn off_the_record(&self) -> bool {
        self.off_the_record
    }

    /// `notify_if_restricted()`.
    pub fn notify_if_restricted(&self) -> bool {
        self.notify_if_restricted
    }

    /// `IsSameURLWith(other)`: both endpoints are URLs of the same type, and the
    /// URLs are equal.
    pub fn is_same_url_with(&self, other: &DataTransferEndpoint) -> bool {
        self.is_url_type() && self.endpoint_type == other.endpoint_type && self.url == other.url
    }
}

#[cfg(test)]
mod tests;
