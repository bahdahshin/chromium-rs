// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/download/public/background_service/clients.h` and
//! `clients.cc`.

use std::collections::BTreeMap;

/// A list of all clients that are able to make download requests through the
/// DownloadService.
///
/// The numbers are stored in databases, and are never reused. The variants
/// are declared in the order of their numbers, so that the derived ordering
/// is the ordering of the numbers, as a `std::map` keyed by this type has it.
#[repr(i32)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DownloadClient {
    // Test client values. Meant to be used by the testing framework and not
    // production code.
    Test3 = -3,
    Test2 = -2,
    Test = -1,
    /// Represents an uninitialized DownloadClient variable.
    #[default]
    Invalid = 0,
    OfflinePagePrefetch = 1,
    BackgroundFetch = 2,
    /// Used by debug surfaces in the app (the WebUI, for example).
    Debugging = 3,
    MountainInternal = 4,
    /// Deprecated. Do not reuse this value.
    PluginVmImage = 5,
    OptimizationGuidePredictionModels = 6,
    Bruschetta = 7,
    /// New clients should be added above here.
    Boundary = 8,
}

/// `BackgroundDownloadClientToString()`: a name for a client, used in
/// histograms and the debugging web UI.
///
/// # Panics
///
/// Panics for `DownloadClient::Boundary`, which is a count and not a client.
/// The C++ calls `NOTREACHED()` for it.
pub fn background_download_client_to_string(client: DownloadClient) -> String {
    match client {
        DownloadClient::Test
        | DownloadClient::Test2
        | DownloadClient::Test3
        | DownloadClient::Invalid => "__Test__",
        DownloadClient::OfflinePagePrefetch => "OfflinePage",
        DownloadClient::BackgroundFetch => "BackgroundFetch",
        DownloadClient::Debugging => "Debugging",
        DownloadClient::MountainInternal => "MountainInternal",
        DownloadClient::PluginVmImage => "PluginVmImage",
        DownloadClient::OptimizationGuidePredictionModels => "OptimizationGuidePredictionModels",
        DownloadClient::Bruschetta => "Bruschetta",
        DownloadClient::Boundary => panic!("DownloadClient::Boundary is not a client"),
    }
    .to_owned()
}

/// `DownloadClientMap`: the clients by their identifier. The client type is a
/// parameter, because the `Client` trait has associated types.
pub type DownloadClientMap<C> = BTreeMap<DownloadClient, Box<C>>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_names() {
        assert_eq!(
            background_download_client_to_string(DownloadClient::Test),
            "__Test__"
        );
        assert_eq!(
            background_download_client_to_string(DownloadClient::Test2),
            "__Test__"
        );
        assert_eq!(
            background_download_client_to_string(DownloadClient::Test3),
            "__Test__"
        );
        assert_eq!(
            background_download_client_to_string(DownloadClient::Invalid),
            "__Test__"
        );
        assert_eq!(
            background_download_client_to_string(DownloadClient::OfflinePagePrefetch),
            "OfflinePage"
        );
        assert_eq!(
            background_download_client_to_string(DownloadClient::BackgroundFetch),
            "BackgroundFetch"
        );
        assert_eq!(
            background_download_client_to_string(DownloadClient::Debugging),
            "Debugging"
        );
        assert_eq!(
            background_download_client_to_string(DownloadClient::MountainInternal),
            "MountainInternal"
        );
        assert_eq!(
            background_download_client_to_string(DownloadClient::PluginVmImage),
            "PluginVmImage"
        );
        assert_eq!(
            background_download_client_to_string(DownloadClient::OptimizationGuidePredictionModels),
            "OptimizationGuidePredictionModels"
        );
        assert_eq!(
            background_download_client_to_string(DownloadClient::Bruschetta),
            "Bruschetta"
        );
    }

    #[test]
    fn ordering_follows_the_numbers() {
        let mut clients = vec![
            DownloadClient::Bruschetta,
            DownloadClient::Test,
            DownloadClient::Invalid,
            DownloadClient::Test3,
            DownloadClient::Test2,
        ];
        clients.sort();
        assert_eq!(
            clients,
            vec![
                DownloadClient::Test3,
                DownloadClient::Test2,
                DownloadClient::Test,
                DownloadClient::Invalid,
                DownloadClient::Bruschetta,
            ]
        );
        assert_eq!(DownloadClient::Boundary as i32, 8);
    }
}
