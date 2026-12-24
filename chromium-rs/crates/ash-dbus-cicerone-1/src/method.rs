// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The calls the client makes to Cicerone, and how long each one may take.

use chromium_base::time::TimeDelta;

/// How long to wait before timing out on regular calls.
pub const DEFAULT_TIMEOUT: TimeDelta = TimeDelta::from_minutes(1);

/// How long to wait for more complex operations, like starting or creating a
/// container.
pub const LONG_OPERATION_TIMEOUT: TimeDelta = TimeDelta::from_minutes(3);

/// One method that the client calls on Cicerone. The D-Bus method name and the
/// request and response protobufs belong to the transport adapter, not here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    LaunchContainerApplication,
    GetContainerAppIcons,
    CreateLxdContainer,
    DeleteLxdContainer,
    StartLxdContainer,
    StopLxdContainer,
    GetLxdContainerUsername,
    SetUpLxdContainerUser,
    ExportLxdContainer,
    ImportLxdContainer,
    CancelExportLxdContainer,
    CancelImportLxdContainer,
    ConfigureForArcSideload,
    StartLxd,
    AddFileWatch,
    RemoveFileWatch,
    GetVshSession,
    AttachUsbToContainer,
    DetachUsbFromContainer,
    FileSelected,
    ListRunningContainers,
    GetGarconSessionInfo,
    UpdateContainerDevices,
}

impl Method {
    /// Every method, in the order of the C++ client's definitions.
    pub const ALL: [Method; 23] = [
        Method::LaunchContainerApplication,
        Method::GetContainerAppIcons,
        Method::CreateLxdContainer,
        Method::DeleteLxdContainer,
        Method::StartLxdContainer,
        Method::StopLxdContainer,
        Method::GetLxdContainerUsername,
        Method::SetUpLxdContainerUser,
        Method::ExportLxdContainer,
        Method::ImportLxdContainer,
        Method::CancelExportLxdContainer,
        Method::CancelImportLxdContainer,
        Method::ConfigureForArcSideload,
        Method::StartLxd,
        Method::AddFileWatch,
        Method::RemoveFileWatch,
        Method::GetVshSession,
        Method::AttachUsbToContainer,
        Method::DetachUsbFromContainer,
        Method::FileSelected,
        Method::ListRunningContainers,
        Method::GetGarconSessionInfo,
        Method::UpdateContainerDevices,
    ];

    /// The reply timeout for this call. Creating, starting and stopping a
    /// container are the long operations; every other call uses the default.
    pub const fn timeout(self) -> TimeDelta {
        match self {
            Method::CreateLxdContainer | Method::StartLxdContainer | Method::StopLxdContainer => {
                LONG_OPERATION_TIMEOUT
            }
            _ => DEFAULT_TIMEOUT,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_container_create_start_and_stop_are_long_operations() {
        let long: Vec<Method> = Method::ALL
            .iter()
            .copied()
            .filter(|m| m.timeout() == LONG_OPERATION_TIMEOUT)
            .collect();
        assert_eq!(
            long,
            vec![
                Method::CreateLxdContainer,
                Method::StartLxdContainer,
                Method::StopLxdContainer,
            ]
        );
    }

    #[test]
    fn regular_calls_use_one_minute() {
        assert_eq!(DEFAULT_TIMEOUT.in_millis(), 60_000);
        assert_eq!(LONG_OPERATION_TIMEOUT.in_millis(), 180_000);
        assert_eq!(Method::StartLxd.timeout(), DEFAULT_TIMEOUT);
        assert_eq!(Method::FileSelected.timeout(), DEFAULT_TIMEOUT);
        assert_eq!(Method::GetVshSession.timeout(), DEFAULT_TIMEOUT);
    }

    #[test]
    fn all_lists_each_method_once() {
        for (i, m) in Method::ALL.iter().enumerate() {
            assert!(!Method::ALL[i + 1..].contains(m), "{m:?} listed twice");
        }
    }
}
