// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/bruschetta/bruschetta_installer.h` and `.cc`.
//!
//! The installer itself is not in this crate. Its interface is the trait
//! [`BruschettaInstaller`], and observers are the trait
//! [`BruschettaInstallerObserver`].

use std::rc::Weak;

/// `bruschetta::BruschettaInstallResult`. The values are persisted to logs.
/// They are not renumbered, and the deprecated values 3, 5 and 12 are not
/// used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BruschettaInstallResult {
    Unknown = 0,
    Success = 1,
    InstallationProhibited = 2,
    DownloadError = 4,
    InvalidBootDisk = 6,
    InvalidPflash = 7,
    UnableToOpenImages = 8,
    CreateDiskError = 9,
    StartVmFailed = 10,
    InstallPflashError = 11,
    VmAlreadyExists = 13,
    ClearVekFailed = 14,
    ToolsDlcOfflineError = 15,
    ToolsDlcNeedUpdateError = 16,
    ToolsDlcNeedRebootError = 17,
    ToolsDlcDiskFullError = 18,
    ToolsDlcBusyError = 19,
    ToolsDlcUnknownError = 20,
    FirmwareDlcOfflineError = 21,
    FirmwareDlcNeedUpdateError = 22,
    FirmwareDlcNeedRebootError = 23,
    FirmwareDlcDiskFullError = 24,
    FirmwareDlcBusyError = 25,
    FirmwareDlcUnknownError = 26,
    ConciergeUnavailableError = 27,
    NotEnoughMemoryError = 28,
    NoAdidError = 29,
    InstallationFailed = 30,
}

impl BruschettaInstallResult {
    /// `BruschettaInstallResult::kMaxValue`.
    pub const MAX_VALUE: Self = Self::InstallationFailed;
}

/// `BruschettaInstallResultString`: the name of the enumerator, with its `k`
/// prefix, such as "kSuccess". The C++ returns UTF-16 text. The names are
/// ASCII, so they are returned as `&str`.
pub fn bruschetta_install_result_string(error: BruschettaInstallResult) -> &'static str {
    match error {
        BruschettaInstallResult::Unknown => "kUnknown",
        BruschettaInstallResult::Success => "kSuccess",
        BruschettaInstallResult::InstallationProhibited => "kInstallationProhibited",
        BruschettaInstallResult::DownloadError => "kDownloadError",
        BruschettaInstallResult::InvalidBootDisk => "kInvalidBootDisk",
        BruschettaInstallResult::InvalidPflash => "kInvalidPflash",
        BruschettaInstallResult::UnableToOpenImages => "kUnableToOpenImages",
        BruschettaInstallResult::CreateDiskError => "kCreateDiskError",
        BruschettaInstallResult::StartVmFailed => "kStartVmFailed",
        BruschettaInstallResult::InstallPflashError => "kInstallPflashError",
        BruschettaInstallResult::VmAlreadyExists => "kVmAlreadyExists",
        BruschettaInstallResult::ClearVekFailed => "kClearVekFailed",
        BruschettaInstallResult::ToolsDlcOfflineError => "kToolsDlcOfflineError",
        BruschettaInstallResult::ToolsDlcNeedUpdateError => "kToolsDlcNeedUpdateError",
        BruschettaInstallResult::ToolsDlcNeedRebootError => "kToolsDlcNeedRebootError",
        BruschettaInstallResult::ToolsDlcDiskFullError => "kToolsDlcDiskFullError",
        BruschettaInstallResult::ToolsDlcBusyError => "kToolsDlcBusyError",
        BruschettaInstallResult::ToolsDlcUnknownError => "kToolsDlcUnknownError",
        BruschettaInstallResult::FirmwareDlcOfflineError => "kFirmwareDlcOfflineError",
        BruschettaInstallResult::FirmwareDlcNeedUpdateError => "kFirmwareDlcNeedUpdateError",
        BruschettaInstallResult::FirmwareDlcNeedRebootError => "kFirmwareDlcNeedRebootError",
        BruschettaInstallResult::FirmwareDlcDiskFullError => "kFirmwareDlcDiskFullError",
        BruschettaInstallResult::FirmwareDlcBusyError => "kFirmwareDlcBusyError",
        BruschettaInstallResult::FirmwareDlcUnknownError => "kFirmwareDlcUnknownError",
        BruschettaInstallResult::ConciergeUnavailableError => "kConciergeUnavailableError",
        BruschettaInstallResult::NotEnoughMemoryError => "kNotEnoughMemoryError",
        BruschettaInstallResult::NoAdidError => "kNoAdidError",
        BruschettaInstallResult::InstallationFailed => "kInstallationFailed",
    }
}

/// `BruschettaInstaller::State`: the step that the installation is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    InstallStarted,
    ToolsDlcInstall,
    FirmwareDlcInstall,
    BootDiskDownload,
    PflashDownload,
    OpenFiles,
    CreateVmDisk,
    InstallPflash,
    StartVm,
    LaunchTerminal,
    ClearVek,
}

/// `BruschettaInstaller::Observer`. Observers are not owned by the installer:
/// it keeps a `Weak` to each one, as the C++ keeps a raw pointer.
pub trait BruschettaInstallerObserver {
    /// `Observer::StateChanged`.
    fn state_changed(&self, state: State);
    /// `Observer::Error`.
    fn error(&self, error: BruschettaInstallResult);
}

/// `bruschetta::BruschettaInstaller`: the interface of the installer.
pub trait BruschettaInstaller {
    /// `BruschettaInstaller::Cancel`.
    fn cancel(&mut self);
    /// `BruschettaInstaller::Install`.
    fn install(&mut self, vm_name: String, config_id: String);
    /// `BruschettaInstaller::AddObserver`.
    fn add_observer(&mut self, observer: Weak<dyn BruschettaInstallerObserver>);
    /// `BruschettaInstaller::RemoveObserver`.
    fn remove_observer(&mut self, observer: &Weak<dyn BruschettaInstallerObserver>);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn result_strings_are_the_enumerator_names() {
        assert_eq!(
            "kUnknown",
            bruschetta_install_result_string(BruschettaInstallResult::Unknown)
        );
        assert_eq!(
            "kInstallationFailed",
            bruschetta_install_result_string(BruschettaInstallResult::MAX_VALUE)
        );
        assert_eq!(
            "kNoAdidError",
            bruschetta_install_result_string(BruschettaInstallResult::NoAdidError)
        );
    }

    #[test]
    fn result_values_are_kept() {
        assert_eq!(30, BruschettaInstallResult::MAX_VALUE as i32);
        assert_eq!(4, BruschettaInstallResult::DownloadError as i32);
        assert_eq!(13, BruschettaInstallResult::VmAlreadyExists as i32);
    }
}
