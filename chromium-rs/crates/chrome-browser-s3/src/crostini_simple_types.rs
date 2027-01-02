// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/crostini/crostini_simple_types.h` and `.cc`.
//!
//! The enum values are kept as they are, since some are persisted to logs and
//! shown in messages. Values that the C++ comments out are not variants here.
//! `kMaxValue` is `MAX_VALUE`.

use std::path::PathBuf;

/// `crostini::CrostiniResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum CrostiniResult {
    Success = 0,
    CreateDiskImageFailed = 4,
    VmStartFailed = 5,
    VmStopFailed = 6,
    DestroyDiskImageFailed = 7,
    ListVmDisksFailed = 8,
    ClientError = 9,
    ContainerDownloadTimedOut = 11,
    ContainerCreateCancelled = 12,
    ContainerCreateFailed = 13,
    ContainerStartCancelled = 14,
    ContainerStartFailed = 15,
    InstallLinuxPackageFailed = 17,
    BlockingOperationAlreadyActive = 18,
    UninstallPackageFailed = 19,
    SshfsMountError = 20,
    OfflineWhenUpgradeRequired = 21,
    LoadComponentFailed = 22,
    CrostiniUninstallerRunning = 27,
    UnknownError = 29,
    ContainerExportImportFailed = 30,
    ContainerExportImportFailedVmStopped = 31,
    ContainerExportImportFailedVmStarted = 32,
    ContainerExportImportFailedArchitecture = 33,
    NotAllowed = 34,
    ContainerExportImportFailedSpace = 35,
    GetContainerSshKeysFailed = 36,
    ContainerExportImportCancelled = 37,
    RestartAborted = 38,
    RestartFailedVmStopped = 39,
    UpgradeContainerStarted = 40,
    UpgradeContainerAlreadyRunning = 41,
    UpgradeContainerNotSupported = 42,
    UpgradeContainerAlreadyUpgraded = 43,
    UpgradeContainerFailed = 44,
    CancelUpgradeContainerFailed = 45,
    ConciergeStartFailed = 46,
    ContainerConfigurationFailed = 47,
    LoadComponentUpdateInProgress = 48,
    NeverFinished = 49,
    ContainerSetupFailed = 50,
    StartLxdFailed = 51,
    InstallImageLoaderTimedOut = 52,
    CreateDiskImageTimedOut = 53,
    StartTerminaVmTimedOut = 54,
    StartLxdTimedOut = 55,
    CreateContainerTimedOut = 56,
    SetupContainerTimedOut = 57,
    StartContainerTimedOut = 58,
    FetchSshKeysTimedOut = 59,
    MountContainerTimedOut = 60,
    UnknownStateTimedOut = 61,
    NeedUpdate = 62,
    SharePathsFailed = 63,
    UnregisteredApplication = 64,
    VshConnectFailed = 65,
    ContainerStopFailed = 66,
    ContainerStopCancelled = 67,
    WaylandServerCreationFailed = 68,
    ConfigureContainerTimedOut = 69,
    RestartRequestCancelled = 70,
    CreateDiskImageNoResponse = 71,
    CreateDiskImageAlreadyExists = 72,
    UninstallTerminaFailed = 73,
    StartLxdFailedSignal = 74,
    ContainerCreateFailedSignal = 75,
    StopVmNoResponse = 76,
    SignalNotConnected = 77,
    InstallTerminaCancelled = 78,
    StartTimedOut = 79,
    DiskImageNoResponse = 80,
    DiskImageInProgress = 81,
    DiskImageFailed = 82,
    DiskImageFailedNoSpace = 83,
    DiskImageCancelled = 84,
    StartBaguetteVmTimedOut = 85,
    UninstallBaguetteFailed = 86,
    InstallBaguetteCancelled = 87,
    DownloadBaguetteFailed = 88,
    DiskImageBadImage = 89,
}

impl CrostiniResult {
    /// `CrostiniResult::kMaxValue`.
    pub const MAX_VALUE: CrostiniResult = CrostiniResult::DiskImageBadImage;
}

/// `crostini::RestartSource`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum RestartSource {
    Other,
    Installer,
}

/// `crostini::VmState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum VmState {
    Starting,
    Started,
    Stopping,
}

/// `crostini::DiskImageProgressStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum DiskImageProgressStatus {
    InProgress,
    FailureSpace,
}

/// `crostini::ImportContainerProgressStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum ImportContainerProgressStatus {
    Upload,
    Unpack,
    FailureArchitecture,
    FailureSpace,
}

/// `crostini::ContainerVersion`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum ContainerVersion {
    Unknown,
    Stretch,
    Buster,
    Bullseye,
    Bookworm,
}

/// `crostini::CorruptionStates`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum CorruptionStates {
    MountFailed = 0,
    MountRolledBack = 1,
    OtherCorruption = 2,
}

impl CorruptionStates {
    /// `CorruptionStates::kMaxValue`.
    pub const MAX_VALUE: CorruptionStates = CorruptionStates::OtherCorruption;
}

/// `crostini::CrostiniDiskImageType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum CrostiniDiskImageType {
    Unknown = 0,
    QCow2Sparse = 1,
    RawSparse = 2,
    RawPreallocated = 3,
    MultiDisk = 4,
}

impl CrostiniDiskImageType {
    /// `CrostiniDiskImageType::kMaxValue`.
    pub const MAX_VALUE: CrostiniDiskImageType = CrostiniDiskImageType::MultiDisk;
}

/// `crostini::ContainerOsVersion`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum ContainerOsVersion {
    Unknown = 0,
    DebianStretch = 1,
    DebianBuster = 2,
    DebianOther = 3,
    OtherOs = 4,
    DebianBullseye = 5,
    DebianBookworm = 6,
}

impl ContainerOsVersion {
    /// `ContainerOsVersion::kMaxValue`.
    pub const MAX_VALUE: ContainerOsVersion = ContainerOsVersion::DebianBookworm;
}

impl CrostiniResult {
    /// The name of the value, as in the C++ `CrostiniResultString()`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Success => "SUCCESS",
            Self::CreateDiskImageFailed => "CREATE_DISK_IMAGE_FAILED",
            Self::VmStartFailed => "VM_START_FAILED",
            Self::VmStopFailed => "VM_STOP_FAILED",
            Self::DestroyDiskImageFailed => "DESTROY_DISK_IMAGE_FAILED",
            Self::ListVmDisksFailed => "LIST_VM_DISKS_FAILED",
            Self::ClientError => "CLIENT_ERROR",
            Self::ContainerDownloadTimedOut => "CONTAINER_DOWNLOAD_TIMED_OUT",
            Self::ContainerCreateCancelled => "CONTAINER_CREATE_CANCELLED",
            Self::ContainerCreateFailed => "CONTAINER_CREATE_FAILED",
            Self::ContainerStartCancelled => "CONTAINER_START_CANCELLED",
            Self::ContainerStartFailed => "CONTAINER_START_FAILED",
            Self::InstallLinuxPackageFailed => "INSTALL_LINUX_PACKAGE_FAILED",
            Self::BlockingOperationAlreadyActive => "BLOCKING_OPERATION_ALREADY_ACTIVE",
            Self::UninstallPackageFailed => "UNINSTALL_PACKAGE_FAILED",
            Self::SshfsMountError => "SSHFS_MOUNT_ERROR",
            Self::OfflineWhenUpgradeRequired => "OFFLINE_WHEN_UPGRADE_REQUIRED",
            Self::LoadComponentFailed => "LOAD_COMPONENT_FAILED",
            Self::CrostiniUninstallerRunning => "CROSTINI_UNINSTALLER_RUNNING",
            Self::UnknownError => "UNKNOWN_ERROR",
            Self::ContainerExportImportFailed => "CONTAINER_EXPORT_IMPORT_FAILED",
            Self::ContainerExportImportFailedVmStopped => {
                "CONTAINER_EXPORT_IMPORT_FAILED_VM_STOPPED"
            }
            Self::ContainerExportImportFailedVmStarted => {
                "CONTAINER_EXPORT_IMPORT_FAILED_VM_STARTED"
            }
            Self::ContainerExportImportFailedArchitecture => {
                "CONTAINER_EXPORT_IMPORT_FAILED_ARCHITECTURE"
            }
            Self::NotAllowed => "NOT_ALLOWED",
            Self::ContainerExportImportFailedSpace => "CONTAINER_EXPORT_IMPORT_FAILED_SPACE",
            Self::GetContainerSshKeysFailed => "GET_CONTAINER_SSH_KEYS_FAILED",
            Self::ContainerExportImportCancelled => "CONTAINER_EXPORT_IMPORT_CANCELLED",
            Self::RestartAborted => "RESTART_ABORTED",
            Self::RestartFailedVmStopped => "RESTART_FAILED_VM_STOPPED",
            Self::UpgradeContainerStarted => "UPGRADE_CONTAINER_STARTED",
            Self::UpgradeContainerAlreadyRunning => "UPGRADE_CONTAINER_ALREADY_RUNNING",
            Self::UpgradeContainerNotSupported => "UPGRADE_CONTAINER_NOT_SUPPORTED",
            Self::UpgradeContainerAlreadyUpgraded => "UPGRADE_CONTAINER_ALREADY_UPGRADED",
            Self::UpgradeContainerFailed => "UPGRADE_CONTAINER_FAILED",
            Self::CancelUpgradeContainerFailed => "CANCEL_UPGRADE_CONTAINER_FAILED",
            Self::ConciergeStartFailed => "CONCIERGE_START_FAILED",
            Self::ContainerConfigurationFailed => "CONTAINER_CONFIGURATION_FAILED",
            Self::LoadComponentUpdateInProgress => "LOAD_COMPONENT_UPDATE_IN_PROGRESS",
            Self::NeverFinished => "NEVER_FINISHED",
            Self::ContainerSetupFailed => "CONTAINER_SETUP_FAILED",
            Self::StartLxdFailed => "START_LXD_FAILED",
            Self::InstallImageLoaderTimedOut => "INSTALL_IMAGE_LOADER_TIMED_OUT",
            Self::CreateDiskImageTimedOut => "CREATE_DISK_IMAGE_TIMED_OUT",
            Self::StartTerminaVmTimedOut => "START_TERMINA_VM_TIMED_OUT",
            Self::StartLxdTimedOut => "START_LXD_TIMED_OUT",
            Self::CreateContainerTimedOut => "CREATE_CONTAINER_TIMED_OUT",
            Self::SetupContainerTimedOut => "SETUP_CONTAINER_TIMED_OUT",
            Self::StartContainerTimedOut => "START_CONTAINER_TIMED_OUT",
            Self::FetchSshKeysTimedOut => "FETCH_SSH_KEYS_TIMED_OUT",
            Self::MountContainerTimedOut => "MOUNT_CONTAINER_TIMED_OUT",
            Self::UnknownStateTimedOut => "UNKNOWN_STATE_TIMED_OUT",
            Self::NeedUpdate => "NEED_UPDATE",
            Self::SharePathsFailed => "SHARE_PATHS_FAILED",
            Self::UnregisteredApplication => "UNREGISTERED_APPLICATION",
            Self::VshConnectFailed => "VSH_CONNECT_FAILED",
            Self::ContainerStopFailed => "CONTAINER_STOP_FAILED",
            Self::ContainerStopCancelled => "CONTAINER_STOP_CANCELLED",
            Self::WaylandServerCreationFailed => "WAYLAND_SERVER_CREATION_FAILED",
            Self::ConfigureContainerTimedOut => "CONFIGURE_CONTAINER_TIMED_OUT",
            Self::RestartRequestCancelled => "RESTART_REQUEST_CANCELLED",
            Self::CreateDiskImageNoResponse => "CREATE_DISK_IMAGE_NO_RESPONSE",
            Self::CreateDiskImageAlreadyExists => "CREATE_DISK_IMAGE_ALREADY_EXISTS",
            Self::UninstallTerminaFailed => "UNINSTALL_TERMINA_FAILED",
            Self::StartLxdFailedSignal => "START_LXD_FAILED_SIGNAL",
            Self::ContainerCreateFailedSignal => "CONTAINER_CREATE_FAILED_SIGNAL",
            Self::StopVmNoResponse => "STOP_VM_NO_RESPONSE",
            Self::SignalNotConnected => "SIGNAL_NOT_CONNECTED",
            Self::InstallTerminaCancelled => "INSTALL_TERMINA_CANCELLED",
            Self::StartTimedOut => "START_TIMED_OUT",
            Self::DiskImageNoResponse => "DISK_IMAGE_NO_RESPONSE",
            Self::DiskImageInProgress => "DISK_IMAGE_IN_PROGRESS",
            Self::DiskImageFailed => "DISK_IMAGE_FAILED",
            Self::DiskImageFailedNoSpace => "DISK_IMAGE_FAILED_NO_SPACE",
            Self::DiskImageCancelled => "DISK_IMAGE_CANCELLED",
            Self::StartBaguetteVmTimedOut => "START_BAGUETTE_VM_TIMED_OUT",
            Self::UninstallBaguetteFailed => "UNINSTALL_BAGUETTE_FAILED",
            Self::InstallBaguetteCancelled => "INSTALL_BAGUETTE_CANCELLED",
            Self::DownloadBaguetteFailed => "DOWNLOAD_BAGUETTE_FAILED",
            Self::DiskImageBadImage => "DISK_IMAGE_BAD_IMAGE",
        }
    }
}

/// `CrostiniResultString()`.
pub fn crostini_result_string(res: CrostiniResult) -> &'static str {
    res.name()
}

/// `crostini::CrostiniSuccessCallback`: called with whether the operation
/// succeeded, and the reason for a failure.
pub type CrostiniSuccessCallback = Box<dyn FnOnce(bool, &str)>;

/// `crostini::StreamingExportStatus`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StreamingExportStatus {
    pub total_files: u32,
    pub total_bytes: u64,
    pub exported_files: u32,
    pub exported_bytes: u64,
}

/// `ContainerInfo`. The C++ `homedir` is a `base::FilePath`, taken here as a
/// `PathBuf`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContainerInfo {
    pub name: String,
    pub username: String,
    pub homedir: PathBuf,
    pub ipv4_address: String,
    pub sftp_vsock_port: u32,
}

impl ContainerInfo {
    /// Creates a `ContainerInfo` with `sftp_vsock_port` 0, the C++ default.
    pub fn new(name: String, username: String, homedir: PathBuf, ipv4_address: String) -> Self {
        Self::with_sftp_vsock_port(name, username, homedir, ipv4_address, 0)
    }

    pub fn with_sftp_vsock_port(
        name: String,
        username: String,
        homedir: PathBuf,
        ipv4_address: String,
        sftp_vsock_port: u32,
    ) -> Self {
        Self {
            name,
            username,
            homedir,
            ipv4_address,
            sftp_vsock_port,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn result_names_and_max_value() {
        assert_eq!(CrostiniResult::Success.name(), "SUCCESS");
        assert_eq!(
            CrostiniResult::DiskImageBadImage.name(),
            "DISK_IMAGE_BAD_IMAGE"
        );
        assert_eq!(CrostiniResult::MAX_VALUE, CrostiniResult::DiskImageBadImage);
        assert_eq!(CrostiniResult::Success as i32, 0);
        assert_eq!(CrostiniResult::CreateDiskImageFailed as i32, 4);
        assert_eq!(
            crostini_result_string(CrostiniResult::NotAllowed),
            "NOT_ALLOWED"
        );
    }

    #[test]
    fn container_info_defaults_port_to_zero() {
        let info = ContainerInfo::new(
            "penguin".to_string(),
            "user".to_string(),
            PathBuf::from("/home/user"),
            "100.115.92.2".to_string(),
        );
        assert_eq!(info.sftp_vsock_port, 0);
        assert_eq!(info.name, "penguin");
    }

    #[test]
    fn streaming_export_status_defaults_to_zero() {
        let status = StreamingExportStatus::default();
        assert_eq!(status.total_files, 0);
        assert_eq!(status.exported_bytes, 0);
    }
}
