// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/download/public/common/download_danger_type.{h,cc}`.

/// `download::DownloadDangerType`. The numbers are persisted in histograms, so
/// each one keeps the value of its C++ enumerator.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum DownloadDangerType {
    /// The download is safe.
    NotDangerous = 0,
    /// A dangerous file to the system, such as a PDF or an extension from
    /// places other than the gallery.
    DangerousFile = 1,
    /// SafeBrowsing shows that the URL leads to a malicious file download.
    DangerousUrl = 2,
    /// SafeBrowsing shows that the file content is malicious.
    DangerousContent = 3,
    /// The content may be malicious, and SafeBrowsing has not finished.
    MaybeDangerousContent = 4,
    /// SafeBrowsing had too little data to decide if the content is malicious.
    UncommonContent = 5,
    /// The download was judged dangerous, but the user allowed it anyway.
    UserValidated = 6,
    /// SafeBrowsing has no data on the file, but the host is known to serve
    /// mostly malicious content.
    DangerousHost = 7,
    /// Applications and extensions that change browser or computer settings.
    PotentiallyUnwanted = 8,
    /// The URL is allowed by enterprise policy.
    AllowlistedByPolicy = 9,
    /// The download is waiting for a more detailed verdict.
    AsyncScanning = 10,
    /// The download is password protected, and policy blocks it.
    BlockedPasswordProtected = 11,
    /// The download is too large, and policy blocks it.
    BlockedTooLarge = 12,
    /// Deep scanning found sensitive content, and recommends a warning.
    SensitiveContentWarning = 13,
    /// Deep scanning found sensitive content, and recommends blocking.
    SensitiveContentBlock = 14,
    /// Deep scanning found no problems.
    DeepScannedSafe = 15,
    /// Deep scanning found a problem, but the user has already opened the file.
    DeepScannedOpenedDangerous = 16,
    /// The user is enrolled in Enhanced Safe Browsing or the Advanced
    /// Protection Program, and the server recommends a deep scan.
    PromptForScanning = 17,
    /// SafeBrowsing classified the file as associated with account compromise
    /// through stealing cookies. The value 18 is unused.
    DangerousAccountCompromise = 19,
    /// The user chose a deep scan, and the scan failed.
    DeepScannedFailed = 20,
    /// The server recommends that the user is asked for the password of this
    /// encrypted archive, for local scanning.
    PromptForLocalPasswordScanning = 21,
    /// The download is waiting for a verdict after a local password prompt.
    AsyncLocalPasswordScanning = 22,
    /// The scan was unsuccessful, and policy blocks the download.
    BlockedScanFailed = 23,
    /// Deep scanning found sensitive content, and the file is forced to
    /// Google Drive if the SafeBrowsing extension is installed.
    ForceSaveToGDrive = 24,
    /// Deep scanning found sensitive content, and the file is forced to
    /// OneDrive if the SafeBrowsing extension is installed.
    ForceSaveToOnedrive = 25,
    /// `DOWNLOAD_DANGER_TYPE_MAX`: the number of values. Not a danger type.
    Max = 26,
}

/// `download::GetDownloadDangerTypeString`: the name of a danger type, for
/// the extension API and logs.
///
/// # Panics
///
/// Panics for [`DownloadDangerType::Max`], as the C++ `NOTREACHED()` does.
pub fn get_download_danger_type_string(danger_type: DownloadDangerType) -> &'static str {
    match danger_type {
        DownloadDangerType::DangerousFile => "DangerousFile",
        DownloadDangerType::DangerousUrl => "DangerousURL",
        DownloadDangerType::DangerousContent => "DangerousContent",
        DownloadDangerType::DangerousHost => "DangerousHost",
        DownloadDangerType::UncommonContent => "UncommonContent",
        DownloadDangerType::PotentiallyUnwanted => "PotentiallyUnwanted",
        DownloadDangerType::AsyncScanning => "AsyncScanning",
        DownloadDangerType::BlockedPasswordProtected => "BlockedPasswordProtected",
        DownloadDangerType::BlockedTooLarge => "BlockedTooLarge",
        DownloadDangerType::SensitiveContentWarning => "SensitiveContentWarning",
        DownloadDangerType::SensitiveContentBlock => "SensitiveContentBlock",
        DownloadDangerType::DeepScannedFailed => "DeepScannedFailed",
        DownloadDangerType::DeepScannedSafe => "DeepScannedSafe",
        DownloadDangerType::DeepScannedOpenedDangerous => "DeepScannedOpenedDangerous",
        DownloadDangerType::PromptForScanning => "PromptForScanning",
        DownloadDangerType::DangerousAccountCompromise => "DangerousAccountCompromise",
        DownloadDangerType::NotDangerous => "NotDangerous",
        DownloadDangerType::MaybeDangerousContent => "MaybeDangerousContent",
        DownloadDangerType::UserValidated => "UserValidated",
        DownloadDangerType::AllowlistedByPolicy => "AllowlistedByPolicy",
        DownloadDangerType::PromptForLocalPasswordScanning => "PromptForLocalPasswordScanning",
        DownloadDangerType::AsyncLocalPasswordScanning => "AsyncLocalPasswordScanning",
        DownloadDangerType::BlockedScanFailed => "BlockedScanFailed",
        DownloadDangerType::ForceSaveToGDrive => "ForceSaveToGDrive",
        DownloadDangerType::ForceSaveToOnedrive => "ForceSaveToOnedrive",
        DownloadDangerType::Max => unreachable!("NOTREACHED: DOWNLOAD_DANGER_TYPE_MAX"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_match_the_enumerators() {
        assert_eq!(DownloadDangerType::NotDangerous as i32, 0);
        assert_eq!(DownloadDangerType::ForceSaveToOnedrive as i32, 25);
        assert_eq!(DownloadDangerType::Max as i32, 26);
    }

    #[test]
    fn strings() {
        assert_eq!(
            get_download_danger_type_string(DownloadDangerType::DangerousUrl),
            "DangerousURL"
        );
        assert_eq!(
            get_download_danger_type_string(DownloadDangerType::NotDangerous),
            "NotDangerous"
        );
        assert_eq!(
            get_download_danger_type_string(DownloadDangerType::ForceSaveToOnedrive),
            "ForceSaveToOnedrive"
        );
    }

    #[test]
    #[should_panic]
    fn max_is_not_a_danger_type() {
        let _ = get_download_danger_type_string(DownloadDangerType::Max);
    }
}
