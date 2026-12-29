// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `geolocation_setting_delegate.{h,cc}`: the delegate of the
//! geolocation permission, whose setting has an approximate and a precise
//! option.
//!
//! This is a private module.

use std::collections::BTreeMap;

use chromium_base::value::Value;
use components_content_settings_s1::content_settings::{
    is_valid_permission_option, ContentSetting, GeolocationSetting, PermissionOption,
    PermissionSetting,
};
use components_content_settings_s1::content_settings_utils::to_permission_option;

use crate::permission_settings::{
    is_more_permissive_permission_option, PermissionSettingsDelegate,
};

/// The value of a permission option, as the C++ `static_cast<int>`.
fn option_to_i32(option: PermissionOption) -> i32 {
    option as i32
}

/// The option of a stored number, or `None` when the number is not one of
/// the options. The C++ reads an invalid number and then `IsValid` rejects it.
fn option_from_i32(number: i32) -> Option<PermissionOption> {
    [
        PermissionOption::Allowed,
        PermissionOption::Denied,
        PermissionOption::Ask,
    ]
    .into_iter()
    .find(|option| option_to_i32(*option) == number)
}

/// The setting of this delegate. Panics on a content setting, as the C++
/// `std::get` does.
fn geolocation(setting: &PermissionSetting) -> GeolocationSetting {
    match setting {
        PermissionSetting::Geolocation(geo) => *geo,
        PermissionSetting::Content(_) => {
            unreachable!("the geolocation delegate got a content setting")
        }
    }
}

/// `content_settings::GeolocationSettingDelegate`.
#[derive(Clone, Copy, Debug, Default)]
pub struct GeolocationSettingDelegate;

impl PermissionSettingsDelegate for GeolocationSettingDelegate {
    fn is_valid(&self, setting: &PermissionSetting) -> bool {
        let geo_setting = geolocation(setting);
        if !is_valid_permission_option(geo_setting.approximate) {
            return false;
        }
        if !is_valid_permission_option(geo_setting.precise) {
            return false;
        }
        if is_more_permissive_permission_option(geo_setting.precise, geo_setting.approximate) {
            return false;
        }
        true
    }

    fn is_default_setting_valid(&self, setting: &PermissionSetting) -> bool {
        let permission_setting = geolocation(setting);
        if permission_setting.approximate != permission_setting.precise {
            return false;
        }
        self.is_valid(setting)
    }

    fn inherit_in_incognito(&self, setting: &PermissionSetting) -> PermissionSetting {
        let geo_setting = geolocation(setting);
        PermissionSetting::Geolocation(GeolocationSetting {
            approximate: if geo_setting.approximate == PermissionOption::Denied {
                PermissionOption::Denied
            } else {
                PermissionOption::Ask
            },
            precise: if geo_setting.precise == PermissionOption::Denied {
                PermissionOption::Denied
            } else {
                PermissionOption::Ask
            },
        })
    }

    fn is_any_permission_allowed(&self, setting: &PermissionSetting) -> bool {
        geolocation(setting).approximate == PermissionOption::Allowed
    }

    fn is_undecided(&self, setting: &PermissionSetting) -> bool {
        let geo_setting = geolocation(setting);
        geo_setting.approximate == PermissionOption::Ask
            && geo_setting.precise == PermissionOption::Ask
    }

    fn can_track_last_visit(&self) -> bool {
        true
    }

    fn should_coalesce_ephemeral_state(&self) -> bool {
        true
    }

    fn coalesce_ephemeral_state(
        &self,
        persistent_permission_setting: &PermissionSetting,
        ephemeral_permission_setting: &PermissionSetting,
    ) -> PermissionSetting {
        let persistent = geolocation(persistent_permission_setting);
        let ephemeral = geolocation(ephemeral_permission_setting);
        let approximate = if ephemeral.approximate == PermissionOption::Ask {
            persistent.approximate
        } else {
            ephemeral.approximate
        };
        let precise = if ephemeral.precise == PermissionOption::Ask {
            persistent.precise
        } else {
            ephemeral.precise
        };
        PermissionSetting::Geolocation(GeolocationSetting {
            approximate,
            precise,
        })
    }

    fn apply_permission_embargo(&self, setting: &PermissionSetting) -> PermissionSetting {
        let mut geo_setting = geolocation(setting);
        if geo_setting.approximate == PermissionOption::Ask {
            geo_setting.approximate = PermissionOption::Denied;
        }
        if geo_setting.precise == PermissionOption::Ask {
            geo_setting.precise = PermissionOption::Denied;
        }
        PermissionSetting::Geolocation(geo_setting)
    }

    fn remove_blocked_permissions_for_ephemeral_grant(
        &self,
        setting: &PermissionSetting,
        new_ephemeral_setting: &PermissionSetting,
    ) -> PermissionSetting {
        let new_ephemeral_geo_setting = geolocation(new_ephemeral_setting);
        let mut geo_setting = geolocation(setting);
        if new_ephemeral_geo_setting.approximate == PermissionOption::Allowed
            && geo_setting.approximate == PermissionOption::Denied
        {
            geo_setting.approximate = PermissionOption::Ask;
        }
        if new_ephemeral_geo_setting.precise == PermissionOption::Allowed
            && geo_setting.precise == PermissionOption::Denied
        {
            geo_setting.precise = PermissionOption::Ask;
        }
        PermissionSetting::Geolocation(geo_setting)
    }

    fn to_permission_setting(&self, setting: ContentSetting) -> PermissionSetting {
        let option = to_permission_option(setting);
        PermissionSetting::Geolocation(GeolocationSetting {
            approximate: option,
            precise: option,
        })
    }

    fn to_value(&self, setting: &PermissionSetting) -> Value {
        let geo_setting = geolocation(setting);
        let mut dict = BTreeMap::new();
        dict.insert(
            "approximate".to_string(),
            Value::Int(option_to_i32(geo_setting.approximate)),
        );
        dict.insert(
            "precise".to_string(),
            Value::Int(option_to_i32(geo_setting.precise)),
        );
        Value::Dict(dict)
    }

    fn from_value(&self, value: &Value) -> Option<PermissionSetting> {
        let Value::Dict(dict) = value else {
            return None;
        };
        let Some(Value::Int(approximate)) = dict.get("approximate") else {
            return None;
        };
        let Some(Value::Int(precise)) = dict.get("precise") else {
            return None;
        };
        let approximate = option_from_i32(*approximate)?;
        let precise = option_from_i32(*precise)?;
        let setting = PermissionSetting::Geolocation(GeolocationSetting {
            approximate,
            precise,
        });
        if !self.is_valid(&setting) {
            return None;
        }
        Some(setting)
    }
}
