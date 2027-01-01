// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/download/database/download_namespace.h` and
//! `download_namespace.cc`.

/// `download::DownloadNamespace`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum DownloadNamespace {
    /// `NAMESPACE_UNKNOWN`.
    NamespaceUnknown = 0,
    /// Regular browser downloads, either through context menu or navigation.
    NamespaceBrowserDownload = 1,
}

/// `DownloadNamespaceToString`.
pub fn download_namespace_to_string(download_namespace: DownloadNamespace) -> String {
    match download_namespace {
        DownloadNamespace::NamespaceBrowserDownload => "download".to_owned(),
        DownloadNamespace::NamespaceUnknown => "unknown".to_owned(),
    }
}

/// `DownloadNamespaceFromString`. The input may hold any bytes, as a
/// `std::string` does, so it is compared as bytes.
pub fn download_namespace_from_string(namespace_string: &[u8]) -> DownloadNamespace {
    if namespace_string == b"download" {
        DownloadNamespace::NamespaceBrowserDownload
    } else {
        DownloadNamespace::NamespaceUnknown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_string_names_each_namespace() {
        assert_eq!(
            download_namespace_to_string(DownloadNamespace::NamespaceBrowserDownload),
            "download"
        );
        assert_eq!(
            download_namespace_to_string(DownloadNamespace::NamespaceUnknown),
            "unknown"
        );
    }

    #[test]
    fn from_string_round_trips_and_rejects_others() {
        assert_eq!(
            download_namespace_from_string(b"download"),
            DownloadNamespace::NamespaceBrowserDownload
        );
        assert_eq!(
            download_namespace_from_string(b"unknown"),
            DownloadNamespace::NamespaceUnknown
        );
        assert_eq!(
            download_namespace_from_string(b"download\0"),
            DownloadNamespace::NamespaceUnknown
        );
        assert_eq!(
            download_namespace_from_string(&[0xff, 0xfe]),
            DownloadNamespace::NamespaceUnknown
        );
    }
}
