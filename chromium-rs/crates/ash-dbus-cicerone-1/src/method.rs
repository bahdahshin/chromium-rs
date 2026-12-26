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
/// request and response protobufs come from the caller, through
/// [`crate::spec::CiceroneSpec`].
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

    /// The timeout of [`Method::timeout`] in milliseconds, as D-Bus takes it.
    /// Both timeouts are a few minutes, so they always fit in an `i32`.
    pub fn timeout_ms(self) -> i32 {
        i32::try_from(self.timeout().in_millis()).unwrap_or(i32::MAX)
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
    fn timeout_ms_matches_the_timeout() {
        assert_eq!(Method::StartLxd.timeout_ms(), 60_000);
        assert_eq!(Method::StopLxdContainer.timeout_ms(), 180_000);
        for m in Method::ALL {
            assert_eq!(i64::from(m.timeout_ms()), m.timeout().in_millis(), "{m:?}");
        }
    }

    #[test]
    fn all_lists_each_method_once() {
        for (i, m) in Method::ALL.iter().enumerate() {
            assert!(
                !Method::ALL.iter().skip(i + 1).any(|n| n == m),
                "{m:?} listed twice"
            );
        }
    }
}
