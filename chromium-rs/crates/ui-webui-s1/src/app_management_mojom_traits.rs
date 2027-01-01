// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/webui/resources/cr_components/app_management/app_management_mojom_traits.{h,cc}`.
//!
//! C++ `EnumTraits`, `StructTraits` and `UnionTraits` specialisations become
//! free functions: `ToMojom` is `*_to_mojom`, `FromMojom` is `*_from_mojom`,
//! and `Read` is `*_read`. The getters of the `.h` file are the
//! `*_permission_*`, `permission_value_*` and `run_on_os_login_*` functions
//! below; the serializer is the `*_to_mojom` function that calls them.
//!
//! The wire types are in [`crate::app_management_mojom`]. Their enumerators
//! are the values the mojom gives them, and every wire value has a Rust type,
//! so none of the reads can fail: the C++ `Read` functions return false only
//! for a value that the mojom deserializer has not accepted.

use components_services_s2::app_types::{AppType, InstallReason, InstallSource, WindowMode};
use components_services_s3::permission::{
    Permission, PermissionPtr, PermissionType, PermissionValue, TriState,
};
use components_services_s3::run_on_os_login_types::{
    RunOnOsLogin, RunOnOsLoginMode, RunOnOsLoginPtr,
};

use crate::app_management_mojom as wire;

/// `EnumTraits<AppType, apps::AppType>::ToMojom`.
pub fn app_type_to_mojom(input: AppType) -> wire::AppType {
    match input {
        AppType::Unknown => wire::AppType::Unknown,
        AppType::Arc => wire::AppType::Arc,
        AppType::Crostini => wire::AppType::Crostini,
        AppType::ChromeApp => wire::AppType::ChromeApp,
        AppType::Web => wire::AppType::Web,
        AppType::PluginVm => wire::AppType::PluginVm,
        AppType::Remote => wire::AppType::Remote,
        AppType::Borealis => wire::AppType::Borealis,
        AppType::SystemWeb => wire::AppType::SystemWeb,
        AppType::Extension => wire::AppType::Extension,
        AppType::Bruschetta => wire::AppType::Bruschetta,
    }
}

/// `EnumTraits<AppType, apps::AppType>::FromMojom`.
pub fn app_type_from_mojom(input: wire::AppType) -> AppType {
    match input {
        wire::AppType::Unknown => AppType::Unknown,
        wire::AppType::Arc => AppType::Arc,
        wire::AppType::Crostini => AppType::Crostini,
        wire::AppType::ChromeApp => AppType::ChromeApp,
        wire::AppType::Web => AppType::Web,
        wire::AppType::PluginVm => AppType::PluginVm,
        wire::AppType::Remote => AppType::Remote,
        wire::AppType::Borealis => AppType::Borealis,
        wire::AppType::SystemWeb => AppType::SystemWeb,
        wire::AppType::Extension => AppType::Extension,
        wire::AppType::Bruschetta => AppType::Bruschetta,
    }
}

/// `StructTraits<PermissionDataView, apps::PermissionPtr>::Read`.
pub fn permission_read(data: wire::Permission) -> PermissionPtr {
    Box::new(Permission::new(
        permission_type_from_mojom(data.permission_type),
        permission_value_read(data.value),
        data.is_managed,
        data.details,
    ))
}

/// `EnumTraits<PermissionType, apps::PermissionType>::ToMojom`.
pub fn permission_type_to_mojom(input: PermissionType) -> wire::PermissionType {
    match input {
        PermissionType::Unknown => wire::PermissionType::Unknown,
        PermissionType::Camera => wire::PermissionType::Camera,
        PermissionType::Location => wire::PermissionType::Location,
        PermissionType::Microphone => wire::PermissionType::Microphone,
        PermissionType::Notifications => wire::PermissionType::Notifications,
        PermissionType::Contacts => wire::PermissionType::Contacts,
        PermissionType::Storage => wire::PermissionType::Storage,
        PermissionType::Printing => wire::PermissionType::Printing,
        PermissionType::FileHandling => wire::PermissionType::FileHandling,
    }
}

/// `EnumTraits<PermissionType, apps::PermissionType>::FromMojom`.
pub fn permission_type_from_mojom(input: wire::PermissionType) -> PermissionType {
    match input {
        wire::PermissionType::Unknown => PermissionType::Unknown,
        wire::PermissionType::Camera => PermissionType::Camera,
        wire::PermissionType::Location => PermissionType::Location,
        wire::PermissionType::Microphone => PermissionType::Microphone,
        wire::PermissionType::Notifications => PermissionType::Notifications,
        wire::PermissionType::Contacts => PermissionType::Contacts,
        wire::PermissionType::Storage => PermissionType::Storage,
        wire::PermissionType::Printing => PermissionType::Printing,
        wire::PermissionType::FileHandling => PermissionType::FileHandling,
    }
}

/// `EnumTraits<TriState, apps::TriState>::ToMojom`.
pub fn tri_state_to_mojom(input: TriState) -> wire::TriState {
    match input {
        TriState::Allow => wire::TriState::Allow,
        TriState::Block => wire::TriState::Block,
        TriState::Ask => wire::TriState::Ask,
    }
}

/// `EnumTraits<TriState, apps::TriState>::FromMojom`.
pub fn tri_state_from_mojom(input: wire::TriState) -> TriState {
    match input {
        wire::TriState::Allow => TriState::Allow,
        wire::TriState::Block => TriState::Block,
        wire::TriState::Ask => TriState::Ask,
    }
}

/// `UnionTraits<PermissionValueDataView, apps::Permission::PermissionValue>::GetTag`.
pub fn permission_value_get_tag(r: &PermissionValue) -> wire::PermissionValueTag {
    match r {
        PermissionValue::Bool(_) => wire::PermissionValueTag::BoolValue,
        PermissionValue::TriState(_) => wire::PermissionValueTag::TristateValue,
    }
}

/// `UnionTraits<PermissionValueDataView, apps::Permission::PermissionValue>::Read`.
pub fn permission_value_read(data: wire::PermissionValue) -> PermissionValue {
    match data {
        wire::PermissionValue::BoolValue(value) => PermissionValue::Bool(value),
        wire::PermissionValue::TristateValue(value) => {
            PermissionValue::TriState(tri_state_from_mojom(value))
        }
    }
}

/// `EnumTraits<InstallReason, apps::InstallReason>::ToMojom`.
pub fn install_reason_to_mojom(input: InstallReason) -> wire::InstallReason {
    match input {
        InstallReason::Unknown => wire::InstallReason::Unknown,
        InstallReason::System => wire::InstallReason::System,
        InstallReason::Policy => wire::InstallReason::Policy,
        InstallReason::Oem => wire::InstallReason::Oem,
        InstallReason::Default => wire::InstallReason::Default,
        InstallReason::Sync => wire::InstallReason::Sync,
        InstallReason::User => wire::InstallReason::User,
        InstallReason::SubApp => wire::InstallReason::SubApp,
        InstallReason::Kiosk => wire::InstallReason::Kiosk,
        InstallReason::CommandLine => wire::InstallReason::CommandLine,
    }
}

/// `EnumTraits<InstallReason, apps::InstallReason>::FromMojom`.
pub fn install_reason_from_mojom(input: wire::InstallReason) -> InstallReason {
    match input {
        wire::InstallReason::Unknown => InstallReason::Unknown,
        wire::InstallReason::System => InstallReason::System,
        wire::InstallReason::Policy => InstallReason::Policy,
        wire::InstallReason::Oem => InstallReason::Oem,
        wire::InstallReason::Default => InstallReason::Default,
        wire::InstallReason::Sync => InstallReason::Sync,
        wire::InstallReason::User => InstallReason::User,
        wire::InstallReason::SubApp => InstallReason::SubApp,
        wire::InstallReason::Kiosk => InstallReason::Kiosk,
        wire::InstallReason::CommandLine => InstallReason::CommandLine,
    }
}

/// `EnumTraits<InstallSource, apps::InstallSource>::ToMojom`.
pub fn install_source_to_mojom(input: InstallSource) -> wire::InstallSource {
    match input {
        InstallSource::Unknown => wire::InstallSource::Unknown,
        InstallSource::System => wire::InstallSource::System,
        InstallSource::Sync => wire::InstallSource::Sync,
        InstallSource::PlayStore => wire::InstallSource::PlayStore,
        InstallSource::ChromeWebStore => wire::InstallSource::ChromeWebStore,
        InstallSource::Browser => wire::InstallSource::Browser,
    }
}

/// `EnumTraits<InstallSource, apps::InstallSource>::FromMojom`.
pub fn install_source_from_mojom(input: wire::InstallSource) -> InstallSource {
    match input {
        wire::InstallSource::Unknown => InstallSource::Unknown,
        wire::InstallSource::System => InstallSource::System,
        wire::InstallSource::Sync => InstallSource::Sync,
        wire::InstallSource::PlayStore => InstallSource::PlayStore,
        wire::InstallSource::ChromeWebStore => InstallSource::ChromeWebStore,
        wire::InstallSource::Browser => InstallSource::Browser,
    }
}

/// `EnumTraits<WindowMode, apps::WindowMode>::ToMojom`.
pub fn window_mode_to_mojom(input: WindowMode) -> wire::WindowMode {
    match input {
        WindowMode::Unknown => wire::WindowMode::Unknown,
        WindowMode::Window => wire::WindowMode::Window,
        WindowMode::Browser => wire::WindowMode::Browser,
        WindowMode::TabbedWindow => wire::WindowMode::TabbedWindow,
    }
}

/// `EnumTraits<WindowMode, apps::WindowMode>::FromMojom`.
pub fn window_mode_from_mojom(input: wire::WindowMode) -> WindowMode {
    match input {
        wire::WindowMode::Unknown => WindowMode::Unknown,
        wire::WindowMode::Window => WindowMode::Window,
        wire::WindowMode::Browser => WindowMode::Browser,
        wire::WindowMode::TabbedWindow => WindowMode::TabbedWindow,
    }
}

/// `EnumTraits<RunOnOsLoginMode, apps::RunOnOsLoginMode>::ToMojom`.
pub fn run_on_os_login_mode_to_mojom(input: RunOnOsLoginMode) -> wire::RunOnOsLoginMode {
    match input {
        RunOnOsLoginMode::Unknown => wire::RunOnOsLoginMode::Unknown,
        RunOnOsLoginMode::NotRun => wire::RunOnOsLoginMode::NotRun,
        RunOnOsLoginMode::Windowed => wire::RunOnOsLoginMode::Windowed,
    }
}

/// `EnumTraits<RunOnOsLoginMode, apps::RunOnOsLoginMode>::FromMojom`.
pub fn run_on_os_login_mode_from_mojom(input: wire::RunOnOsLoginMode) -> RunOnOsLoginMode {
    match input {
        wire::RunOnOsLoginMode::Unknown => RunOnOsLoginMode::Unknown,
        wire::RunOnOsLoginMode::NotRun => RunOnOsLoginMode::NotRun,
        wire::RunOnOsLoginMode::Windowed => RunOnOsLoginMode::Windowed,
    }
}

/// `StructTraits<RunOnOsLoginDataView, apps::RunOnOsLoginPtr>::Read`.
pub fn run_on_os_login_read(data: wire::RunOnOsLogin) -> RunOnOsLoginPtr {
    Box::new(RunOnOsLogin::new(
        run_on_os_login_mode_from_mojom(data.login_mode),
        data.is_managed,
    ))
}

/// `StructTraits<PermissionDataView, apps::PermissionPtr>::permission_type`.
pub fn permission_permission_type(r: &Permission) -> PermissionType {
    r.permission_type
}

/// `StructTraits<PermissionDataView, apps::PermissionPtr>::value`.
pub fn permission_value(r: &Permission) -> PermissionValue {
    r.value
}

/// `StructTraits<PermissionDataView, apps::PermissionPtr>::is_managed`.
pub fn permission_is_managed(r: &Permission) -> bool {
    r.is_managed
}

/// `StructTraits<PermissionDataView, apps::PermissionPtr>::details`: the
/// optional text, with `None` for an unset value.
pub fn permission_details(r: &Permission) -> Option<&str> {
    r.details.as_deref()
}

/// The `PermissionDataView` of `permission`: the serialization of its getters.
pub fn permission_to_mojom(r: &Permission) -> wire::Permission {
    wire::Permission {
        permission_type: permission_type_to_mojom(permission_permission_type(r)),
        value: permission_value_to_mojom(&permission_value(r)),
        is_managed: permission_is_managed(r),
        details: permission_details(r).map(str::to_owned),
    }
}

/// The `PermissionValueDataView` of `r`: its tag, then the member of that tag.
pub fn permission_value_to_mojom(r: &PermissionValue) -> wire::PermissionValue {
    match permission_value_get_tag(r) {
        wire::PermissionValueTag::BoolValue => {
            wire::PermissionValue::BoolValue(permission_value_bool_value(r))
        }
        wire::PermissionValueTag::TristateValue => wire::PermissionValue::TristateValue(
            tri_state_to_mojom(permission_value_tristate_value(r)),
        ),
    }
}

/// `UnionTraits<PermissionValueDataView, apps::Permission::PermissionValue>::IsNull`.
/// The union is not nullable in the mojom, so this is always false.
pub fn permission_value_is_null(_r: &PermissionValue) -> bool {
    false
}

/// `UnionTraits<PermissionValueDataView, apps::Permission::PermissionValue>::SetToNull`.
/// The union is not nullable, so there is nothing to set.
pub fn permission_value_set_to_null(_out: &mut PermissionValue) {}

/// `UnionTraits<...>::bool_value`: the bool, or false when the value is a `TriState`.
pub fn permission_value_bool_value(r: &PermissionValue) -> bool {
    match r {
        PermissionValue::Bool(value) => *value,
        PermissionValue::TriState(_) => false,
    }
}

/// `UnionTraits<...>::tristate_value`: the `TriState`, or `Block` when the
/// value is a bool.
pub fn permission_value_tristate_value(r: &PermissionValue) -> TriState {
    match r {
        PermissionValue::TriState(value) => *value,
        PermissionValue::Bool(_) => TriState::Block,
    }
}

/// `StructTraits<RunOnOsLoginDataView, apps::RunOnOsLoginPtr>::login_mode`.
pub fn run_on_os_login_login_mode(r: &RunOnOsLogin) -> RunOnOsLoginMode {
    r.login_mode
}

/// `StructTraits<RunOnOsLoginDataView, apps::RunOnOsLoginPtr>::is_managed`.
pub fn run_on_os_login_is_managed(r: &RunOnOsLogin) -> bool {
    r.is_managed
}

/// The `RunOnOsLoginDataView` of `r`: the serialization of its getters.
pub fn run_on_os_login_to_mojom(r: &RunOnOsLogin) -> wire::RunOnOsLogin {
    wire::RunOnOsLogin {
        login_mode: run_on_os_login_mode_to_mojom(run_on_os_login_login_mode(r)),
        is_managed: run_on_os_login_is_managed(r),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `TEST(AppManagementMojomTraitsTest, RoundTripAppType)`.
    #[test]
    fn round_trip_app_type() {
        let test_app_type = [
            AppType::Unknown,
            AppType::Arc,
            AppType::Crostini,
            AppType::ChromeApp,
            AppType::Web,
            AppType::PluginVm,
            AppType::Remote,
            AppType::Borealis,
            AppType::SystemWeb,
            AppType::Extension,
        ];

        for app_type_in in test_app_type {
            let serialized_app_type = app_type_to_mojom(app_type_in);
            let app_type_out = app_type_from_mojom(serialized_app_type);
            assert_eq!(app_type_in, app_type_out);
        }
    }

    /// `TEST(AppManagementMojomTraitsTest, RoundTripPermissions)`.
    #[test]
    fn round_trip_permissions() {
        let permissions = [
            Permission::new(
                PermissionType::Unknown,
                PermissionValue::Bool(true),
                false,
                None,
            ),
            Permission::new(
                PermissionType::Camera,
                PermissionValue::Bool(true),
                true,
                None,
            ),
            Permission::new(
                PermissionType::Location,
                PermissionValue::TriState(TriState::Allow),
                false,
                None,
            ),
            Permission::new(
                PermissionType::Microphone,
                PermissionValue::TriState(TriState::Block),
                true,
                None,
            ),
            Permission::new(
                PermissionType::Notifications,
                PermissionValue::TriState(TriState::Ask),
                false,
                None,
            ),
            Permission::new(
                PermissionType::Contacts,
                PermissionValue::TriState(TriState::Allow),
                true,
                None,
            ),
            Permission::new(
                PermissionType::Storage,
                PermissionValue::TriState(TriState::Block),
                false,
                None,
            ),
            Permission::new(
                PermissionType::Printing,
                PermissionValue::TriState(TriState::Block),
                false,
                None,
            ),
            Permission::new(
                PermissionType::Location,
                PermissionValue::Bool(true),
                false,
                Some("While in use".to_string()),
            ),
        ];

        for permission in permissions {
            let output = permission_read(permission_to_mojom(&permission));
            assert_eq!(permission, *output);
        }
    }

    /// `TEST(AppManagementMojomTraitsTest, RoundTripInstallReason)`.
    #[test]
    fn round_trip_install_reason() {
        let test_install_reason = [
            InstallReason::Unknown,
            InstallReason::System,
            InstallReason::Policy,
            InstallReason::Oem,
            InstallReason::Default,
            InstallReason::Sync,
            InstallReason::User,
            InstallReason::SubApp,
            InstallReason::Kiosk,
            InstallReason::CommandLine,
        ];

        for install_reason_in in test_install_reason {
            let serialized_install_reason = install_reason_to_mojom(install_reason_in);
            let install_reason_out = install_reason_from_mojom(serialized_install_reason);
            assert_eq!(install_reason_in, install_reason_out);
        }
    }

    /// `TEST(AppManagementMojomTraitsTest, RoundTripInstallSource)`.
    #[test]
    fn round_trip_install_source() {
        let test_install_source = [
            InstallSource::Unknown,
            InstallSource::System,
            InstallSource::Sync,
            InstallSource::PlayStore,
            InstallSource::ChromeWebStore,
            InstallSource::Browser,
        ];

        for install_source_in in test_install_source {
            let serialized_install_source = install_source_to_mojom(install_source_in);
            let install_source_out = install_source_from_mojom(serialized_install_source);
            assert_eq!(install_source_in, install_source_out);
        }
    }

    /// `TEST(AppManagementMojomTraitsTest, RoundTripWindowMode)`.
    #[test]
    fn round_trip_window_mode() {
        let test_window_mode = [
            WindowMode::Unknown,
            WindowMode::Window,
            WindowMode::Browser,
            WindowMode::TabbedWindow,
        ];

        for window_mode_in in test_window_mode {
            let serialized_window_mode = window_mode_to_mojom(window_mode_in);
            let window_mode_out = window_mode_from_mojom(serialized_window_mode);
            assert_eq!(window_mode_in, window_mode_out);
        }
    }

    /// `TEST(AppManagementMojomTraitsTest, RoundTripRunOnOsLogin)`.
    #[test]
    fn round_trip_run_on_os_login() {
        let run_on_os_logins = [
            RunOnOsLogin::new(RunOnOsLoginMode::Unknown, false),
            RunOnOsLogin::new(RunOnOsLoginMode::NotRun, true),
            RunOnOsLogin::new(RunOnOsLoginMode::Windowed, false),
        ];

        for run_on_os_login in run_on_os_logins {
            let output = run_on_os_login_read(run_on_os_login_to_mojom(&run_on_os_login));
            assert_eq!(run_on_os_login, *output);
        }
    }
}
