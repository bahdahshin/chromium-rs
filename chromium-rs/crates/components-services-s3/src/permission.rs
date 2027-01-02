// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/services/app_service/public/cpp/permission.h` and
//! `permission.cc`.

use chromium_base::value::{Dict, List, Value};
use components_services_s2::app_enum_to_string;

const PERMISSION_TYPE_KEY: &str = "permission_type";
const VALUE_KEY: &str = "value";
const IS_MANAGED_KEY: &str = "is_managed";
const DETAILS_KEY: &str = "details";

/// `PermissionType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PermissionType {
    Unknown = 0,
    Camera = 1,
    Location = 2,
    Microphone = 3,
    Notifications = 4,
    Contacts = 5,
    Storage = 6,
    Printing = 7,
    FileHandling = 8,
}

impl PermissionType {
    /// `PermissionType::kMaxValue`.
    pub const MAX_VALUE: PermissionType = PermissionType::FileHandling;
}

app_enum_to_string!(
    PermissionType,
    Unknown,
    Camera,
    Location,
    Microphone,
    Notifications,
    Contacts,
    Storage,
    Printing,
    FileHandling
);

/// `TriState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TriState {
    /// Access to the permission is allowed.
    Allow = 0,
    /// Access to the permission is blocked.
    Block = 1,
    /// The app can ask the user. Some publishers allow temporary access in
    /// this state.
    Ask = 2,
}

impl TriState {
    /// `TriState::kMaxValue`.
    pub const MAX_VALUE: TriState = TriState::Ask;
}

app_enum_to_string!(TriState, Allow, Block, Ask);

/// The value of a permission: a bool, or a `TriState`, depending on the
/// publisher.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PermissionValue {
    Bool(bool),
    TriState(TriState),
}

/// A permission of an app.
#[derive(Debug, PartialEq)]
pub struct Permission {
    pub permission_type: PermissionType,
    pub value: PermissionValue,
    /// Whether an enterprise policy manages the permission.
    pub is_managed: bool,
    /// Text that describes the state, for example "While in use". Optional.
    pub details: Option<String>,
}

/// `PermissionPtr`.
pub type PermissionPtr = Box<Permission>;

/// `Permissions`.
pub type Permissions = Vec<PermissionPtr>;

impl Permission {
    /// `Permission(PermissionType, PermissionValue, bool is_managed,
    /// std::optional<std::string> details)`.
    pub fn new(
        permission_type: PermissionType,
        value: PermissionValue,
        is_managed: bool,
        details: Option<String>,
    ) -> Self {
        Self {
            permission_type,
            value,
            is_managed,
            details,
        }
    }

    /// `Permission::Clone()`: a deep copy.
    pub fn clone_permission(&self) -> PermissionPtr {
        Box::new(Self::new(
            self.permission_type,
            self.value,
            self.is_managed,
            self.details.clone(),
        ))
    }

    /// `Permission::IsPermissionEnabled()`: a bool is its value, and a
    /// `TriState` is enabled only when it is `Allow`.
    pub fn is_permission_enabled(&self) -> bool {
        match self.value {
            PermissionValue::Bool(enabled) => enabled,
            PermissionValue::TriState(state) => state == TriState::Allow,
        }
    }

    /// `Permission::ToString()`: one item per line, with a trailing newline.
    pub fn to_string_debug(&self) -> String {
        let mut out = String::new();
        out.push_str(" permission type: ");
        out.push_str(&self.permission_type.enum_to_string());
        out.push('\n');
        match self.value {
            PermissionValue::Bool(value) => {
                out.push_str(" bool_value: ");
                out.push_str(bool_to_string(value));
            }
            PermissionValue::TriState(state) => {
                out.push_str(" tristate_value: ");
                out.push_str(&state.enum_to_string());
            }
        }
        out.push('\n');
        if let Some(details) = &self.details {
            out.push_str(" details: ");
            out.push_str(details);
            out.push('\n');
        }
        out.push_str(" is_managed: ");
        out.push_str(bool_to_string(self.is_managed));
        out.push('\n');
        out
    }
}

/// `base::ToString(bool)`.
fn bool_to_string(value: bool) -> &'static str {
    if value {
        "true"
    } else {
        "false"
    }
}

/// `ClonePermissions`: a deep copy.
pub fn clone_permissions(source_permissions: &Permissions) -> Permissions {
    source_permissions
        .iter()
        .map(|permission| permission.clone_permission())
        .collect()
}

/// `IsEqual(const Permissions&, const Permissions&)`.
pub fn is_equal(source: &Permissions, target: &Permissions) -> bool {
    source.len() == target.len()
        && source
            .iter()
            .zip(target.iter())
            .all(|(source, target)| source == target)
}

/// `ConvertPermissionToDict`. A missing permission gives an empty dictionary.
/// Otherwise the dictionary has `permission_type` (an int), `value` (a bool
/// or an int), `is_managed`, and `details` when it is set.
pub fn convert_permission_to_dict(permission: Option<&Permission>) -> Dict {
    let mut dict = Dict::new();
    let Some(permission) = permission else {
        return dict;
    };
    dict.insert(
        PERMISSION_TYPE_KEY.to_owned(),
        Value::Int(permission.permission_type as i32),
    );
    match permission.value {
        PermissionValue::Bool(value) => {
            dict.insert(VALUE_KEY.to_owned(), Value::Bool(value));
        }
        PermissionValue::TriState(state) => {
            dict.insert(VALUE_KEY.to_owned(), Value::Int(state as i32));
        }
    }
    dict.insert(
        IS_MANAGED_KEY.to_owned(),
        Value::Bool(permission.is_managed),
    );
    if let Some(details) = &permission.details {
        dict.insert(DETAILS_KEY.to_owned(), Value::String(details.clone()));
    }
    dict
}

/// `ConvertDictToPermission`. Returns `None` for a permission type out of
/// range, a value that is neither a bool nor a `TriState` in range, or a
/// missing `is_managed`.
pub fn convert_dict_to_permission(dict: &Dict) -> Option<PermissionPtr> {
    let permission_type = match dict.get(PERMISSION_TYPE_KEY) {
        Some(Value::Int(permission_type)) => *permission_type,
        _ => return None,
    };
    if permission_type < PermissionType::Unknown as i32
        || permission_type > PermissionType::MAX_VALUE as i32
    {
        return None;
    }

    let permission_value = match dict.get(VALUE_KEY) {
        Some(Value::Bool(value)) => PermissionValue::Bool(*value),
        _ => match dict.get(VALUE_KEY) {
            Some(Value::Int(state))
                if *state >= TriState::Allow as i32 && *state <= TriState::MAX_VALUE as i32 =>
            {
                PermissionValue::TriState(tri_state_from_int(*state))
            }
            _ => return None,
        },
    };

    let is_managed = match dict.get(IS_MANAGED_KEY) {
        Some(Value::Bool(is_managed)) => *is_managed,
        _ => return None,
    };

    let details = match dict.get(DETAILS_KEY) {
        Some(Value::String(details)) => Some(details.clone()),
        _ => None,
    };

    Some(Box::new(Permission::new(
        permission_type_from_int(permission_type),
        permission_value,
        is_managed,
        details,
    )))
}

/// The `PermissionType` of a value in range.
fn permission_type_from_int(value: i32) -> PermissionType {
    match value {
        0 => PermissionType::Unknown,
        1 => PermissionType::Camera,
        2 => PermissionType::Location,
        3 => PermissionType::Microphone,
        4 => PermissionType::Notifications,
        5 => PermissionType::Contacts,
        6 => PermissionType::Storage,
        7 => PermissionType::Printing,
        _ => PermissionType::FileHandling,
    }
}

/// The `TriState` of a value in range.
fn tri_state_from_int(value: i32) -> TriState {
    match value {
        0 => TriState::Allow,
        1 => TriState::Block,
        _ => TriState::Ask,
    }
}

/// `ConvertPermissionsToList`: a list of the dictionaries of `permissions`.
pub fn convert_permissions_to_list(permissions: &Permissions) -> List {
    permissions
        .iter()
        .map(|permission| Value::Dict(convert_permission_to_dict(Some(permission))))
        .collect()
}

/// `ConvertListToPermissions`. A missing list gives no permissions. Each
/// entry must be a dictionary, and an entry that does not convert is skipped.
///
/// # Panics
///
/// Panics if an entry is not a dictionary (the C++ `GetDict()` `CHECK`s).
pub fn convert_list_to_permissions(list: Option<&List>) -> Permissions {
    let mut permissions = Permissions::new();
    let Some(list) = list else {
        return permissions;
    };
    for permission in list {
        let dict = permission.as_dict();
        assert!(dict.is_some(), "permission entry is not a dictionary");
        if let Some(parsed) = dict.and_then(convert_dict_to_permission) {
            permissions.push(parsed);
        }
    }
    permissions
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verify_permission_convert() {
        // The convert functions work for a missing permission.
        let dict = convert_permission_to_dict(None);
        assert!(convert_dict_to_permission(&dict).is_none());

        let permission = Permission::new(
            PermissionType::Camera,
            PermissionValue::Bool(true),
            true,
            Some("details".to_owned()),
        );
        let dict = convert_permission_to_dict(Some(&permission));
        assert_eq!(
            convert_dict_to_permission(&dict).as_deref(),
            Some(&permission)
        );

        let permission = Permission::new(
            PermissionType::Microphone,
            PermissionValue::TriState(TriState::Allow),
            false,
            None,
        );
        let dict = convert_permission_to_dict(Some(&permission));
        assert_eq!(
            convert_dict_to_permission(&dict).as_deref(),
            Some(&permission)
        );
    }

    #[test]
    fn verify_permissions_convert() {
        // The convert functions work for the empty permissions.
        let permissions = Permissions::new();
        let list = convert_permissions_to_list(&permissions);
        assert!(is_equal(
            &permissions,
            &convert_list_to_permissions(Some(&list))
        ));

        let permissions: Permissions = vec![
            Box::new(Permission::new(
                PermissionType::Location,
                PermissionValue::Bool(false),
                true,
                Some("details".to_owned()),
            )),
            Box::new(Permission::new(
                PermissionType::Printing,
                PermissionValue::TriState(TriState::Block),
                false,
                None,
            )),
        ];
        let list = convert_permissions_to_list(&permissions);
        assert!(is_equal(
            &permissions,
            &convert_list_to_permissions(Some(&list))
        ));
    }

    #[test]
    fn rejects_out_of_range_values() {
        let mut dict = Dict::new();
        dict.insert(PERMISSION_TYPE_KEY.to_owned(), Value::Int(9));
        dict.insert(VALUE_KEY.to_owned(), Value::Bool(true));
        dict.insert(IS_MANAGED_KEY.to_owned(), Value::Bool(false));
        assert!(convert_dict_to_permission(&dict).is_none());

        dict.insert(PERMISSION_TYPE_KEY.to_owned(), Value::Int(1));
        dict.insert(VALUE_KEY.to_owned(), Value::Int(3));
        assert!(convert_dict_to_permission(&dict).is_none());

        dict.insert(VALUE_KEY.to_owned(), Value::Int(2));
        assert_eq!(
            convert_dict_to_permission(&dict).map(|p| p.value),
            Some(PermissionValue::TriState(TriState::Ask))
        );

        dict.remove(IS_MANAGED_KEY);
        assert!(convert_dict_to_permission(&dict).is_none());
    }

    #[test]
    fn is_permission_enabled_and_to_string() {
        let allow = Permission::new(
            PermissionType::Camera,
            PermissionValue::TriState(TriState::Allow),
            false,
            None,
        );
        assert!(allow.is_permission_enabled());
        let ask = Permission::new(
            PermissionType::Camera,
            PermissionValue::TriState(TriState::Ask),
            false,
            None,
        );
        assert!(!ask.is_permission_enabled());
        assert_eq!(
            allow.to_string_debug(),
            " permission type: PermissionType::kCamera\n tristate_value: TriState::kAllow\n is_managed: false\n"
        );
    }

    #[test]
    fn clone_permission_copies_content() {
        let permission = Permission::new(
            PermissionType::Storage,
            PermissionValue::Bool(true),
            true,
            Some("x".to_owned()),
        );
        assert_eq!(*permission.clone_permission(), permission);
    }
}
