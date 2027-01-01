// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/web_applications/scheduler/fetch_install_info_from_install_url_result.{h,cc}`.
//!
//! The C++ callback receives a `WebAppInstallInfo`, which no crate has. The
//! callback type is therefore generic over that payload.

use std::fmt;

/// The result of fetching the `WebAppInstallInfo` from an `install_url`.
/// These values are persisted to logs. The numeric values are kept as they
/// are in the C++ (see [`FetchInstallInfoResult::value`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FetchInstallInfoResult {
    /// Successfully fetched the `WebAppInstallInfo`.
    AppInfoObtained = 0,
    /// The web contents was destroyed before the command could complete.
    WebContentsWasDestroyed = 1,
    /// The given `install_url` failed to load.
    UrlLoadingFailure = 2,
    /// The site did not have a valid web app manifest.
    NoValidManifest = 3,
    /// The manifest ID of the fetched manifest did not match the expected ID.
    WrongManifestId = 4,
    /// A generic failure occurred.
    Failure = 5,
    /// The system was shut down.
    Shutdown = 6,
}

impl FetchInstallInfoResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: FetchInstallInfoResult = FetchInstallInfoResult::Shutdown;

    /// The numeric value of the entry, as recorded in the logs.
    pub fn value(self) -> u32 {
        self as u32
    }
}

impl fmt::Display for FetchInstallInfoResult {
    /// `operator<<`: writes the name of the entry, such as `kAppInfoObtained`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            FetchInstallInfoResult::AppInfoObtained => "kAppInfoObtained",
            FetchInstallInfoResult::WebContentsWasDestroyed => "kWebContentsWasDestroyed",
            FetchInstallInfoResult::UrlLoadingFailure => "kUrlLoadingFailure",
            FetchInstallInfoResult::NoValidManifest => "kNoValidManifest",
            FetchInstallInfoResult::WrongManifestId => "kWrongManifestId",
            FetchInstallInfoResult::Failure => "kFailure",
            FetchInstallInfoResult::Shutdown => "kShutdown",
        };
        f.write_str(name)
    }
}

/// `FetchInstallInfoFromInstallUrlCallback`: receives the install info, or
/// `None` when it could not be fetched.
pub type FetchInstallInfoFromInstallUrlCallback<T> = Box<dyn FnOnce(Option<Box<T>>)>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_writes_the_entry_name() {
        assert_eq!(
            "kAppInfoObtained",
            FetchInstallInfoResult::AppInfoObtained.to_string()
        );
        assert_eq!(
            "kWebContentsWasDestroyed",
            FetchInstallInfoResult::WebContentsWasDestroyed.to_string()
        );
        assert_eq!(
            "kUrlLoadingFailure",
            FetchInstallInfoResult::UrlLoadingFailure.to_string()
        );
        assert_eq!(
            "kNoValidManifest",
            FetchInstallInfoResult::NoValidManifest.to_string()
        );
        assert_eq!(
            "kWrongManifestId",
            FetchInstallInfoResult::WrongManifestId.to_string()
        );
        assert_eq!("kFailure", FetchInstallInfoResult::Failure.to_string());
        assert_eq!("kShutdown", FetchInstallInfoResult::Shutdown.to_string());
    }

    #[test]
    fn values_match_the_logs() {
        assert_eq!(0, FetchInstallInfoResult::AppInfoObtained.value());
        assert_eq!(1, FetchInstallInfoResult::WebContentsWasDestroyed.value());
        assert_eq!(2, FetchInstallInfoResult::UrlLoadingFailure.value());
        assert_eq!(3, FetchInstallInfoResult::NoValidManifest.value());
        assert_eq!(4, FetchInstallInfoResult::WrongManifestId.value());
        assert_eq!(5, FetchInstallInfoResult::Failure.value());
        assert_eq!(6, FetchInstallInfoResult::Shutdown.value());
        assert_eq!(6, FetchInstallInfoResult::MAX_VALUE.value());
    }
}
