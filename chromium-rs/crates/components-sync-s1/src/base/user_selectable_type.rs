// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/base/user_selectable_type.h` and `.cc`.
//!
//! The C++ `base::EnumSet` is a `BTreeSet` here, which iterates in the order of
//! the enum, as the `EnumSet` does. The ChromeOS parts are ported as well, and
//! `is_chromeos` says which branch of the C++ `#if` applies. The Android and
//! iOS branch of the open tabs type is not ported.

use std::collections::BTreeSet;
use std::fmt;

use chromium_base::feature::FeatureList;
use chromium_base::value::Value;
use components_sync_base_2::{data_type_to_debug_string, DataType, DataTypeSet};

use super::features::SPELLCHECK_SEPARATE_LOCAL_AND_ACCOUNT_DICTIONARIES;

/// The types that the user can choose to sync.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum UserSelectableType {
    Bookmarks,
    Preferences,
    Passwords,
    Autofill,
    Themes,
    History,
    Extensions,
    Apps,
    ReadingList,
    Tabs,
    SavedTabGroups,
    Payments,
    ProductComparison,
    Cookies,
}

impl UserSelectableType {
    /// Every type, in enum order.
    pub const ALL: [UserSelectableType; 14] = [
        Self::Bookmarks,
        Self::Preferences,
        Self::Passwords,
        Self::Autofill,
        Self::Themes,
        Self::History,
        Self::Extensions,
        Self::Apps,
        Self::ReadingList,
        Self::Tabs,
        Self::SavedTabGroups,
        Self::Payments,
        Self::ProductComparison,
        Self::Cookies,
    ];
}

/// `UserSelectableTypeSet`, as a set in enum order.
pub type UserSelectableTypeSet = BTreeSet<UserSelectableType>;

/// `operator<<` for a type: its name.
impl fmt::Display for UserSelectableType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(get_user_selectable_type_name(*self))
    }
}

/// The ChromeOS-only types that are shown in the OS settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum UserSelectableOsType {
    OsApps,
    OsPreferences,
    OsWifiConfigurations,
}

impl UserSelectableOsType {
    /// Every OS type, in enum order.
    pub const ALL: [UserSelectableOsType; 3] = [
        Self::OsApps,
        Self::OsPreferences,
        Self::OsWifiConfigurations,
    ];
}

/// `UserSelectableOsTypeSet`, as a set in enum order.
pub type UserSelectableOsTypeSet = BTreeSet<UserSelectableOsType>;

// The names are used in JavaScript, and must not change without the JavaScript.
const BOOKMARKS_TYPE_NAME: &str = "bookmarks";
const PREFERENCES_TYPE_NAME: &str = "preferences";
const PASSWORDS_TYPE_NAME: &str = "passwords";
const AUTOFILL_TYPE_NAME: &str = "autofill";
const THEMES_TYPE_NAME: &str = "themes";
const HISTORY_TYPE_NAME: &str = "typedUrls";
const EXTENSIONS_TYPE_NAME: &str = "extensions";
const APPS_TYPE_NAME: &str = "apps";
const READING_LIST_TYPE_NAME: &str = "readingList";
const TABS_TYPE_NAME: &str = "tabs";
const SAVED_TAB_GROUPS_TYPE_NAME: &str = "savedTabGroups";
const PAYMENTS_TYPE_NAME: &str = "payments";
const PRODUCT_COMPARISON_TYPE_NAME: &str = "productComparison";
const COOKIES_TYPE_NAME: &str = "cookies";

const OS_APPS_TYPE_NAME: &str = "osApps";
const OS_PREFERENCES_TYPE_NAME: &str = "osPreferences";
const OS_WIFI_CONFIGURATIONS_TYPE_NAME: &str = "osWifiConfigurations";
const WIFI_CONFIGURATIONS_TYPE_NAME: &str = "wifiConfigurations";

/// The name, canonical type and data types of a user selectable type.
struct UserSelectableTypeInfo {
    type_name: &'static str,
    canonical_data_type: DataType,
    data_type_group: DataTypeSet,
}

/// `GetUserSelectableTypeInfo`. The feature checks read `features`.
fn get_user_selectable_type_info(
    user_selectable_type: UserSelectableType,
    features: &FeatureList,
    is_chromeos: bool,
) -> UserSelectableTypeInfo {
    // With `SpellcheckSeparateLocalAndAccountDictionaries`, `DICTIONARY` is
    // controlled by the History opt-in, and not by Preferences.
    let spellcheck_separate =
        features.is_enabled(&SPELLCHECK_SEPARATE_LOCAL_AND_ACCOUNT_DICTIONARIES);
    let info = |type_name, canonical_data_type, types: &[DataType]| UserSelectableTypeInfo {
        type_name,
        canonical_data_type,
        data_type_group: DataTypeSet::from_types(types),
    };
    match user_selectable_type {
        UserSelectableType::Bookmarks => info(
            BOOKMARKS_TYPE_NAME,
            DataType::Bookmarks,
            &[DataType::Bookmarks],
        ),
        UserSelectableType::Preferences => {
            let mut types = DataTypeSet::from_types(&[
                DataType::Preferences,
                DataType::Dictionary,
                DataType::SearchEngines,
            ]);
            if spellcheck_separate {
                types.remove(DataType::Dictionary);
            }
            UserSelectableTypeInfo {
                type_name: PREFERENCES_TYPE_NAME,
                canonical_data_type: DataType::Preferences,
                data_type_group: types,
            }
        }
        UserSelectableType::Passwords => info(
            PASSWORDS_TYPE_NAME,
            DataType::Passwords,
            &[
                DataType::Passwords,
                DataType::WebauthnCredential,
                DataType::IncomingPasswordSharingInvitation,
                DataType::OutgoingPasswordSharingInvitation,
            ],
        ),
        UserSelectableType::Autofill => info(
            AUTOFILL_TYPE_NAME,
            DataType::Autofill,
            &[
                DataType::Autofill,
                DataType::AutofillProfile,
                DataType::ContactInfo,
            ],
        ),
        UserSelectableType::Themes => info(
            THEMES_TYPE_NAME,
            DataType::Themes,
            &[
                DataType::Themes,
                DataType::ThemesIos,
                DataType::ThemesAndroid,
            ],
        ),
        UserSelectableType::History => {
            let mut types = DataTypeSet::from_types(&[
                DataType::History,
                DataType::HistoryDeleteDirectives,
                DataType::UserEvents,
                DataType::Journey,
            ]);
            if spellcheck_separate {
                types.put(DataType::Dictionary);
            }
            UserSelectableTypeInfo {
                type_name: HISTORY_TYPE_NAME,
                canonical_data_type: DataType::History,
                data_type_group: types,
            }
        }
        UserSelectableType::Extensions => info(
            EXTENSIONS_TYPE_NAME,
            DataType::Extensions,
            &[DataType::Extensions, DataType::ExtensionSettings],
        ),
        UserSelectableType::Apps => {
            if is_chromeos {
                // On ChromeOS, "Apps" is a sub-item of the OS settings.
                info(APPS_TYPE_NAME, DataType::Unspecified, &[])
            } else {
                info(
                    APPS_TYPE_NAME,
                    DataType::Apps,
                    &[DataType::Apps, DataType::AppSettings, DataType::WebApps],
                )
            }
        }
        UserSelectableType::ReadingList => info(
            READING_LIST_TYPE_NAME,
            DataType::ReadingList,
            &[DataType::ReadingList],
        ),
        UserSelectableType::Tabs => info(
            TABS_TYPE_NAME,
            DataType::Sessions,
            &[
                DataType::Sessions,
                DataType::WorkspaceDesk,
                DataType::Notebook,
            ],
        ),
        UserSelectableType::SavedTabGroups => info(
            SAVED_TAB_GROUPS_TYPE_NAME,
            DataType::SavedTabGroup,
            &[
                DataType::SavedTabGroup,
                DataType::SharedComment,
                DataType::SharedTabGroupData,
                DataType::CollaborationGroup,
                DataType::SharedTabGroupAccountData,
            ],
        ),
        UserSelectableType::Payments => info(
            PAYMENTS_TYPE_NAME,
            DataType::AutofillWalletData,
            &[
                DataType::AutofillWalletCredential,
                DataType::AutofillWalletData,
                DataType::AutofillWalletMetadata,
                DataType::AutofillWalletUsage,
                DataType::AutofillValuable,
                DataType::AutofillValuableMetadata,
            ],
        ),
        UserSelectableType::ProductComparison => info(
            PRODUCT_COMPARISON_TYPE_NAME,
            DataType::ProductComparison,
            &[DataType::ProductComparison],
        ),
        UserSelectableType::Cookies => {
            info(COOKIES_TYPE_NAME, DataType::Cookies, &[DataType::Cookies])
        }
    }
}

/// `GetUserSelectableOsTypeInfo`. These types exist only on ChromeOS.
fn get_user_selectable_os_type_info(os_type: UserSelectableOsType) -> UserSelectableTypeInfo {
    let info = |type_name, canonical_data_type, types: &[DataType]| UserSelectableTypeInfo {
        type_name,
        canonical_data_type,
        data_type_group: DataTypeSet::from_types(types),
    };
    match os_type {
        UserSelectableOsType::OsApps => info(
            OS_APPS_TYPE_NAME,
            DataType::Apps,
            &[
                DataType::AppList,
                DataType::Apps,
                DataType::AppSettings,
                DataType::ArcPackage,
                DataType::WebApps,
            ],
        ),
        UserSelectableOsType::OsPreferences => info(
            OS_PREFERENCES_TYPE_NAME,
            DataType::OsPreferences,
            &[
                DataType::OsPreferences,
                DataType::OsPriorityPreferences,
                DataType::Printers,
                DataType::PrintersAuthorizationServers,
            ],
        ),
        UserSelectableOsType::OsWifiConfigurations => info(
            OS_WIFI_CONFIGURATIONS_TYPE_NAME,
            DataType::WifiConfigurations,
            &[DataType::WifiConfigurations],
        ),
    }
}

/// `GetUserSelectableTypeName`: the name that JavaScript and policies use.
pub fn get_user_selectable_type_name(user_selectable_type: UserSelectableType) -> &'static str {
    match user_selectable_type {
        UserSelectableType::Bookmarks => BOOKMARKS_TYPE_NAME,
        UserSelectableType::Preferences => PREFERENCES_TYPE_NAME,
        UserSelectableType::Passwords => PASSWORDS_TYPE_NAME,
        UserSelectableType::Autofill => AUTOFILL_TYPE_NAME,
        UserSelectableType::Themes => THEMES_TYPE_NAME,
        UserSelectableType::History => HISTORY_TYPE_NAME,
        UserSelectableType::Extensions => EXTENSIONS_TYPE_NAME,
        UserSelectableType::Apps => APPS_TYPE_NAME,
        UserSelectableType::ReadingList => READING_LIST_TYPE_NAME,
        UserSelectableType::Tabs => TABS_TYPE_NAME,
        UserSelectableType::SavedTabGroups => SAVED_TAB_GROUPS_TYPE_NAME,
        UserSelectableType::Payments => PAYMENTS_TYPE_NAME,
        UserSelectableType::ProductComparison => PRODUCT_COMPARISON_TYPE_NAME,
        UserSelectableType::Cookies => COOKIES_TYPE_NAME,
    }
}

/// `GetUserSelectableTypeFromString`. `None` for an unknown name.
pub fn get_user_selectable_type_from_string(type_name: &str) -> Option<UserSelectableType> {
    match type_name {
        BOOKMARKS_TYPE_NAME => Some(UserSelectableType::Bookmarks),
        PREFERENCES_TYPE_NAME => Some(UserSelectableType::Preferences),
        PASSWORDS_TYPE_NAME => Some(UserSelectableType::Passwords),
        AUTOFILL_TYPE_NAME => Some(UserSelectableType::Autofill),
        THEMES_TYPE_NAME => Some(UserSelectableType::Themes),
        HISTORY_TYPE_NAME => Some(UserSelectableType::History),
        EXTENSIONS_TYPE_NAME => Some(UserSelectableType::Extensions),
        APPS_TYPE_NAME => Some(UserSelectableType::Apps),
        READING_LIST_TYPE_NAME => Some(UserSelectableType::ReadingList),
        TABS_TYPE_NAME => Some(UserSelectableType::Tabs),
        SAVED_TAB_GROUPS_TYPE_NAME => Some(UserSelectableType::SavedTabGroups),
        PRODUCT_COMPARISON_TYPE_NAME => Some(UserSelectableType::ProductComparison),
        COOKIES_TYPE_NAME => Some(UserSelectableType::Cookies),
        _ => None,
    }
}

/// `UserSelectableTypeSetToString`: the names, separated by ", ".
pub fn user_selectable_type_set_to_string(types: &UserSelectableTypeSet) -> String {
    types
        .iter()
        .map(|t| get_user_selectable_type_name(*t))
        .collect::<Vec<_>>()
        .join(", ")
}

/// `UserSelectableTypeToAllDataTypes`: every data type of the group.
pub fn user_selectable_type_to_all_data_types(
    user_selectable_type: UserSelectableType,
    features: &FeatureList,
    is_chromeos: bool,
) -> DataTypeSet {
    get_user_selectable_type_info(user_selectable_type, features, is_chromeos).data_type_group
}

/// `UserSelectableTypeSetToValueList`: the names, as a list of strings.
pub fn user_selectable_type_set_to_value_list(types: &UserSelectableTypeSet) -> Vec<Value> {
    types
        .iter()
        .map(|t| Value::String(get_user_selectable_type_name(*t).to_owned()))
        .collect()
}

/// `ValueListToUserSelectableTypeSet`. Values that are not strings, and unknown
/// names, are skipped.
pub fn value_list_to_user_selectable_type_set(value_list: &[Value]) -> UserSelectableTypeSet {
    value_list
        .iter()
        .filter_map(Value::as_str)
        .filter_map(get_user_selectable_type_from_string)
        .collect()
}

/// `UserSelectableTypeToCanonicalDataType`.
pub fn user_selectable_type_to_canonical_data_type(
    user_selectable_type: UserSelectableType,
    features: &FeatureList,
    is_chromeos: bool,
) -> DataType {
    get_user_selectable_type_info(user_selectable_type, features, is_chromeos).canonical_data_type
}

/// `GetUserSelectableTypeFromDataType`. `None` when no type covers the data
/// type.
///
/// # Panics
///
/// Panics when two types cover the data type, as the C++ `CHECK` does.
pub fn get_user_selectable_type_from_data_type(
    data_type: DataType,
    features: &FeatureList,
    is_chromeos: bool,
) -> Option<UserSelectableType> {
    let mut selectable_type = None;
    for candidate in UserSelectableType::ALL {
        if get_user_selectable_type_info(candidate, features, is_chromeos)
            .data_type_group
            .has(data_type)
        {
            assert!(
                selectable_type.is_none(),
                "Data type {} corresponds to multiple user selectable types.",
                data_type_to_debug_string(data_type)
            );
            selectable_type = Some(candidate);
        }
    }
    selectable_type
}

/// `GetUserSelectableOsTypeName`.
pub fn get_user_selectable_os_type_name(os_type: UserSelectableOsType) -> &'static str {
    get_user_selectable_os_type_info(os_type).type_name
}

/// `GetUserSelectableOsTypeFromString`. Some browser type names moved to the OS
/// settings, and they map to the OS type so that the enterprise policy
/// `SyncTypesListDisabled` still applies.
pub fn get_user_selectable_os_type_from_string(type_name: &str) -> Option<UserSelectableOsType> {
    match type_name {
        OS_APPS_TYPE_NAME => Some(UserSelectableOsType::OsApps),
        OS_PREFERENCES_TYPE_NAME => Some(UserSelectableOsType::OsPreferences),
        OS_WIFI_CONFIGURATIONS_TYPE_NAME => Some(UserSelectableOsType::OsWifiConfigurations),
        APPS_TYPE_NAME => Some(UserSelectableOsType::OsApps),
        WIFI_CONFIGURATIONS_TYPE_NAME => Some(UserSelectableOsType::OsWifiConfigurations),
        PREFERENCES_TYPE_NAME => Some(UserSelectableOsType::OsPreferences),
        _ => None,
    }
}

/// `UserSelectableOsTypeSetToString`.
pub fn user_selectable_os_type_set_to_string(types: &UserSelectableOsTypeSet) -> String {
    types
        .iter()
        .map(|t| get_user_selectable_os_type_name(*t))
        .collect::<Vec<_>>()
        .join(", ")
}

/// `UserSelectableOsTypeToAllDataTypes`.
pub fn user_selectable_os_type_to_all_data_types(os_type: UserSelectableOsType) -> DataTypeSet {
    get_user_selectable_os_type_info(os_type).data_type_group
}

/// `UserSelectableOsTypeToCanonicalDataType`.
pub fn user_selectable_os_type_to_canonical_data_type(os_type: UserSelectableOsType) -> DataType {
    get_user_selectable_os_type_info(os_type).canonical_data_type
}

/// `UserSelectableOsTypeSetToValueList`.
pub fn user_selectable_os_type_set_to_value_list(types: &UserSelectableOsTypeSet) -> Vec<Value> {
    types
        .iter()
        .map(|t| Value::String(get_user_selectable_os_type_name(*t).to_owned()))
        .collect()
}

/// `ValueListToUserSelectableOsTypeSet`.
pub fn value_list_to_user_selectable_os_type_set(value_list: &[Value]) -> UserSelectableOsTypeSet {
    value_list
        .iter()
        .filter_map(Value::as_str)
        .filter_map(get_user_selectable_os_type_from_string)
        .collect()
}

/// The union of the data type sets, for tests.
#[cfg(test)]
fn union_of(sets: &[DataTypeSet]) -> DataTypeSet {
    let mut result = DataTypeSet::default();
    for set in sets {
        for data_type in set.iter() {
            result.put(data_type);
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use components_sync_base_2::{always_preferred_user_types, control_types, get_num_data_types};

    use super::*;

    /// Data types which are only selectable on ChromeOS, where they are mapped
    /// to `UserSelectableOsType`.
    fn chromeos_only_types() -> DataTypeSet {
        DataTypeSet::from_types(&[
            DataType::AppList,
            DataType::ArcPackage,
            DataType::OsPreferences,
            DataType::OsPriorityPreferences,
            DataType::Printers,
            DataType::PrintersAuthorizationServers,
            DataType::WifiConfigurations,
        ])
    }

    /// Data types with a different `UserSelectableType` on each platform.
    fn ambiguous_types() -> DataTypeSet {
        DataTypeSet::from_types(&[
            DataType::SavedTabGroup,
            DataType::SharedTabGroupData,
            DataType::CollaborationGroup,
            DataType::SharedTabGroupAccountData,
            DataType::SharedComment,
            DataType::ContextualTask,
        ])
    }

    #[test]
    fn number_of_data_types_is_64() {
        assert_eq!(64, get_num_data_types());
    }

    #[test]
    fn get_user_selectable_type_from_data_type_on_linux() {
        let features = FeatureList::default();
        let non_convertible = union_of(&[
            always_preferred_user_types(),
            control_types(),
            chromeos_only_types(),
        ]);
        let ambiguous = ambiguous_types();
        for data_type in DataTypeSet::all().iter() {
            if ambiguous.has(data_type) {
                continue;
            }
            let selectable = get_user_selectable_type_from_data_type(data_type, &features, false);
            if non_convertible.has(data_type) {
                assert_eq!(None, selectable, "Failed for data type: {data_type:?}");
            } else {
                assert!(selectable.is_some(), "Failed for data type: {data_type:?}");
            }
        }
        // On ChromeOS these map to the OS types, and on Linux they map here.
        assert_eq!(
            Some(UserSelectableType::Apps),
            get_user_selectable_type_from_data_type(DataType::Apps, &features, false)
        );
        assert_eq!(
            None,
            get_user_selectable_type_from_data_type(DataType::Apps, &features, true)
        );
    }

    #[test]
    fn user_selectable_type_set_to_value_list_is_in_enum_order() {
        let types = UserSelectableTypeSet::from([
            UserSelectableType::Bookmarks,
            UserSelectableType::Passwords,
            UserSelectableType::Preferences,
        ]);
        assert_eq!(
            vec![
                Value::String("bookmarks".to_owned()),
                Value::String("preferences".to_owned()),
                Value::String("passwords".to_owned()),
            ],
            user_selectable_type_set_to_value_list(&types)
        );
    }

    #[test]
    fn value_list_to_user_selectable_type_set_skips_bad_values() {
        let value_list = vec![
            Value::String("bookmarks".to_owned()),
            Value::Int(3),
            Value::String("unknown".to_owned()),
            Value::String("passwords".to_owned()),
            Value::String("preferences".to_owned()),
        ];
        assert_eq!(
            UserSelectableTypeSet::from([
                UserSelectableType::Bookmarks,
                UserSelectableType::Preferences,
                UserSelectableType::Passwords,
            ]),
            value_list_to_user_selectable_type_set(&value_list)
        );
    }

    #[test]
    fn preferences_group_depends_on_spellcheck_feature() {
        // The feature is on by default, and then the dictionary belongs to History.
        let mut features = FeatureList::default();
        assert!(!user_selectable_type_to_all_data_types(
            UserSelectableType::Preferences,
            &features,
            false
        )
        .has(DataType::Dictionary));
        assert!(user_selectable_type_to_all_data_types(
            UserSelectableType::History,
            &features,
            false
        )
        .has(DataType::Dictionary));
        features.set_enabled(&SPELLCHECK_SEPARATE_LOCAL_AND_ACCOUNT_DICTIONARIES, false);
        assert!(user_selectable_type_to_all_data_types(
            UserSelectableType::Preferences,
            &features,
            false
        )
        .has(DataType::Dictionary));
    }

    #[test]
    fn names_round_trip() {
        for user_selectable_type in UserSelectableType::ALL {
            let name = get_user_selectable_type_name(user_selectable_type);
            // "payments" is named but not accepted from a string, as in the C++.
            if user_selectable_type == UserSelectableType::Payments {
                assert_eq!(None, get_user_selectable_type_from_string(name));
                continue;
            }
            assert_eq!(
                Some(user_selectable_type),
                get_user_selectable_type_from_string(name)
            );
        }
        assert_eq!(
            "typedUrls",
            get_user_selectable_type_name(UserSelectableType::History)
        );
    }

    #[test]
    fn os_type_names_and_legacy_aliases() {
        assert_eq!(
            Some(UserSelectableOsType::OsWifiConfigurations),
            get_user_selectable_os_type_from_string("wifiConfigurations")
        );
        assert_eq!(
            Some(UserSelectableOsType::OsApps),
            get_user_selectable_os_type_from_string("apps")
        );
        assert_eq!(
            "osPreferences",
            get_user_selectable_os_type_name(UserSelectableOsType::OsPreferences)
        );
    }

    #[test]
    fn set_to_string_joins_names() {
        let types = UserSelectableTypeSet::from([
            UserSelectableType::Passwords,
            UserSelectableType::Bookmarks,
        ]);
        assert_eq!(
            "bookmarks, passwords",
            user_selectable_type_set_to_string(&types)
        );
    }
}
