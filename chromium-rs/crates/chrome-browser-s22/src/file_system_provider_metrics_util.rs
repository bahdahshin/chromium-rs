// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/extensions/file_manager/file_system_provider_metrics_util.h`.
//!
//! The UMA metric name of the mounted File System Providers, the list of the
//! known providers with their UMA values, and the lookup of a provider id in
//! that list. The C++ `base::MakeFixedFlatMap` is the slice
//! [`UMA_FOR_FILE_SYSTEM_PROVIDER`], in the same order, and
//! [`uma_for_file_system_provider`] is its `find`.

/// `kFileSystemProviderMountedMetricName`: the UMA metric name.
pub const FILE_SYSTEM_PROVIDER_MOUNTED_METRIC_NAME: &str = "FileBrowser.FileSystemProviderMounted";

/// `FileSystemProviderMountedType`: the known File System Providers. The value
/// of each variant is its UMA enumeration index.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileSystemProviderMountedType {
    Unknown = 0,
    ZipUnpacker = 1,
    FileSystemForDropbox = 2,
    FileSystemForOnedrive = 3,
    SftpFileSystem = 4,
    BoxForChromeos = 5,
    TedTalks = 6,
    WebdavFileSystem = 7,
    CloudStorage = 8,
    Scan = 9,
    FileSystemForSmbCifs = 10,
    AddMyDocuments = 11,
    WickedGoodUnarchiver = 12,
    NetworkFileShareForChromeos = 13,
    LanFolder = 14,
    ZipArchiver = 15,
    SecureShellApp = 16,
    NativeNetworkSmb = 17,
}

impl FileSystemProviderMountedType {
    /// `kMaxValue`: the largest UMA index.
    pub const K_MAX_VALUE: Self = Self::NativeNetworkSmb;

    /// The UMA enumeration index of the provider.
    pub const fn uma_value(self) -> i32 {
        self as i32
    }
}

/// `kUmaForFileSystemProvider`: the known provider ids and their UMA values.
/// The ids look like extension ids, but they are provider ids, which may but
/// need not be extension ids. A provider that is not listed has no entry, so
/// [`uma_for_file_system_provider`] gives `None` for it.
pub const UMA_FOR_FILE_SYSTEM_PROVIDER: &[(&str, FileSystemProviderMountedType)] = &[
    (
        "hlffpaajmfllggclnjppbblobdhokjhe",
        FileSystemProviderMountedType::FileSystemForDropbox,
    ),
    (
        "jbfdfcehgafdbfpniaimfbfomafoadgo",
        FileSystemProviderMountedType::FileSystemForOnedrive,
    ),
    (
        "gbheifiifcfekkamhepkeogobihicgmn",
        FileSystemProviderMountedType::SftpFileSystem,
    ),
    (
        "dikonaebkejmpbpcnnmfaeopkaenicgf",
        FileSystemProviderMountedType::BoxForChromeos,
    ),
    (
        "iibcngmpkgghccnakicfmgajlkhnohep",
        FileSystemProviderMountedType::TedTalks,
    ),
    (
        "hmckflbfniicjijmdoffagjkpnjgbieh",
        FileSystemProviderMountedType::WebdavFileSystem,
    ),
    (
        "ibfbhbegfkamboeglpnianlggahglbfi",
        FileSystemProviderMountedType::CloudStorage,
    ),
    (
        "pmnllmkmjilbojkpgplbdmckghmaocjh",
        FileSystemProviderMountedType::Scan,
    ),
    (
        "mfhnnfciefdpolbelmfkpmhhmlkehbdf",
        FileSystemProviderMountedType::FileSystemForSmbCifs,
    ),
    (
        "plmanjiaoflhcilcfdnjeffklbgejmje",
        FileSystemProviderMountedType::AddMyDocuments,
    ),
    (
        "mljpablpddhocfbnokacjggdbmafjnon",
        FileSystemProviderMountedType::WickedGoodUnarchiver,
    ),
    (
        "ndjpildffkeodjdaeebdhnncfhopkajk",
        FileSystemProviderMountedType::NetworkFileShareForChromeos,
    ),
    (
        "gmhmnhjihabohahcllfgjooaoecglhpi",
        FileSystemProviderMountedType::LanFolder,
    ),
    (
        "pnhechapfaindjhompbnflcldabbghjo",
        FileSystemProviderMountedType::SecureShellApp,
    ),
    (
        "okddffdblfhhnmhodogpojmfkjmhinfp",
        FileSystemProviderMountedType::SecureShellApp,
    ),
    (
        "iodihamcpbpeioajjeobimgagajmlibd",
        FileSystemProviderMountedType::SecureShellApp,
    ),
    (
        "algkcnfjnajfhgimadimbjhmpaeohhln",
        FileSystemProviderMountedType::SecureShellApp,
    ),
    ("@smb", FileSystemProviderMountedType::NativeNetworkSmb),
];

/// The UMA value of `provider_id`, or `None` if the provider is not known.
pub fn uma_for_file_system_provider(provider_id: &str) -> Option<FileSystemProviderMountedType> {
    UMA_FOR_FILE_SYSTEM_PROVIDER
        .iter()
        .find(|(id, _)| *id == provider_id)
        .map(|(_, uma)| *uma)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metric_name_and_max_value() {
        assert_eq!(
            FILE_SYSTEM_PROVIDER_MOUNTED_METRIC_NAME,
            "FileBrowser.FileSystemProviderMounted"
        );
        assert_eq!(FileSystemProviderMountedType::K_MAX_VALUE.uma_value(), 17);
        assert_eq!(FileSystemProviderMountedType::Unknown.uma_value(), 0);
    }

    #[test]
    fn known_providers_map_to_their_uma_values() {
        assert_eq!(
            uma_for_file_system_provider("hlffpaajmfllggclnjppbblobdhokjhe"),
            Some(FileSystemProviderMountedType::FileSystemForDropbox)
        );
        assert_eq!(
            uma_for_file_system_provider("okddffdblfhhnmhodogpojmfkjmhinfp"),
            Some(FileSystemProviderMountedType::SecureShellApp)
        );
        assert_eq!(
            uma_for_file_system_provider("@smb"),
            Some(FileSystemProviderMountedType::NativeNetworkSmb)
        );
        assert_eq!(uma_for_file_system_provider("unknown-provider"), None);
        assert_eq!(UMA_FOR_FILE_SYSTEM_PROVIDER.len(), 18);
    }
}
