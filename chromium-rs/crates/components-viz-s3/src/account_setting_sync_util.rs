// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/account_settings/account_setting_sync_util.{h,cc}`.

use chromium_base::value::Value;
use chromium_proto::components::sync::protocol::account_setting_specifics::{
    AccountSettingSpecifics, AccountSettingSpecifics_ValueOneof,
};

/// The value of a setting that `std::variant<bool, std::string_view, int64_t>`
/// takes in the C++ API.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccountSettingValue<'a> {
    Bool(bool),
    String(&'a str),
    Int(i64),
}

/// `account_settings::SettingSpecificsToValue(specifics)`: the value of the
/// setting as a `base::Value`. An unset value is the null value. An integer is
/// narrowed to `int`, as the C++ `static_cast<int>` does.
pub fn setting_specifics_to_value(specifics: &AccountSettingSpecifics) -> Value {
    match &specifics.Value {
        Some(AccountSettingSpecifics_ValueOneof::BoolValue(value)) => Value::Bool(*value),
        Some(AccountSettingSpecifics_ValueOneof::StringValue(value)) => {
            Value::String(value.clone())
        }
        Some(AccountSettingSpecifics_ValueOneof::IntValue(value)) => Value::Int(*value as i32),
        None => Value::Null,
    }
}

/// `account_settings::CreateSettingSpecifics(name, value)`.
pub fn create_setting_specifics(
    name: &str,
    value: AccountSettingValue<'_>,
) -> AccountSettingSpecifics {
    let value = match value {
        AccountSettingValue::Bool(value) => AccountSettingSpecifics_ValueOneof::BoolValue(value),
        AccountSettingValue::String(value) => {
            AccountSettingSpecifics_ValueOneof::StringValue(value.to_string())
        }
        AccountSettingValue::Int(value) => AccountSettingSpecifics_ValueOneof::IntValue(value),
    };
    AccountSettingSpecifics {
        name: Some(name.to_string()),
        Value: Some(value),
        unknown_fields: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bool_string_and_int_values_round_trip() {
        for value in [
            AccountSettingValue::Bool(true),
            AccountSettingValue::String("dark"),
            AccountSettingValue::Int(-7),
        ] {
            let specifics = create_setting_specifics("theme", value);
            assert_eq!(specifics.name(), "theme");
            assert!(specifics.has_name());
            let expected = match value {
                AccountSettingValue::Bool(b) => Value::Bool(b),
                AccountSettingValue::String(s) => Value::String(s.to_string()),
                AccountSettingValue::Int(i) => Value::Int(i as i32),
            };
            assert_eq!(setting_specifics_to_value(&specifics), expected);
        }
    }

    #[test]
    fn unset_value_is_null() {
        let specifics = AccountSettingSpecifics {
            name: Some("unset".to_string()),
            Value: None,
            unknown_fields: Vec::new(),
        };
        assert_eq!(setting_specifics_to_value(&specifics), Value::Null);
    }

    #[test]
    fn large_integer_is_narrowed_to_int() {
        let specifics =
            create_setting_specifics("big", AccountSettingValue::Int((1_i64 << 32) | 5));
        assert_eq!(setting_specifics_to_value(&specifics), Value::Int(5));
    }

    #[test]
    fn created_specifics_set_only_the_given_value() {
        let specifics = create_setting_specifics("flag", AccountSettingValue::Bool(false));
        assert!(specifics.has_bool_value());
        assert!(!specifics.has_string_value());
        assert!(!specifics.bool_value());
    }
}
