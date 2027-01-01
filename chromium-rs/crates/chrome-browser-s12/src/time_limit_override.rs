// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/child_accounts/time_limit_override.{h,cc}`.
//!
//! `base::DictValue` and `base::ListValue` are [`Dict`] and [`List`] of
//! `chromium_base::value`. The C++ `GetDict()` and `GetInt()` CHECK the type of
//! the value. Here a value of another type makes the entry invalid, so the
//! entry is not used, and no panic happens on data from the policy.

use chromium_base::strings::string_to_int;
use chromium_base::time::{Time, TimeDelta};
use chromium_base::value::{Dict, List, Value};

/// `kOverridesDictKey`: the dictionary key for overrides used in
/// serialization. It matches the Time Limits policy specification.
pub const OVERRIDES_DICT_KEY: &str = "overrides";

const OVERRIDE_ACTION: &str = "action";
const OVERRIDE_ACTION_CREATED_AT: &str = "created_at_millis";
const OVERRIDE_ACTION_LOCK: &str = "LOCK";
const OVERRIDE_ACTION_UNLOCK: &str = "UNLOCK";
const OVERRIDE_ACTION_SPECIFIC_DATA: &str = "action_specific_data";
const OVERRIDE_ACTION_DURATION: &str = "duration_mins";

/// `TimeLimitOverride::Action`: the available override actions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Enforces that the user is blocked from accessing the session.
    Lock,
    /// Enforces that the blockade is removed from the user session.
    Unlock,
}

/// `TimeLimitOverride`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimeLimitOverride {
    action: Action,
    created_at: Time,
    duration: Option<TimeDelta>,
}

/// `ActionToString(action)`: the form of `action` that the Time Limits policy
/// uses.
pub fn action_to_string(action: Action) -> &'static str {
    match action {
        Action::Lock => OVERRIDE_ACTION_LOCK,
        Action::Unlock => OVERRIDE_ACTION_UNLOCK,
    }
}

/// `PolicyTimestamp(timestamp)`: the milliseconds since the Unix epoch, as
/// text. This is how a timestamp is sent in a policy.
fn policy_timestamp(timestamp: Time) -> String {
    (timestamp - Time::UNIX_EPOCH).in_millis().to_string()
}

/// `saturated_cast<int>`.
fn saturated_i32(value: i64) -> i32 {
    i32::try_from(value).unwrap_or(if value < 0 { i32::MIN } else { i32::MAX })
}

impl TimeLimitOverride {
    /// `TimeLimitOverride(action, created_at, duration)`.
    pub fn new(action: Action, created_at: Time, duration: Option<TimeDelta>) -> Self {
        TimeLimitOverride {
            action,
            created_at,
            duration,
        }
    }

    /// `FromDictionary(dict)`. Returns `None` if `dict` is missing, or could
    /// not be parsed. A duration that is not an int makes it `None`, as well.
    pub fn from_dictionary(dict: Option<&Dict>) -> Option<TimeLimitOverride> {
        let dict = dict?;
        let action_string = match dict.get(OVERRIDE_ACTION).and_then(Value::as_str) {
            Some(text) if !text.is_empty() => text,
            _ => return None,
        };
        let creation_time_string = dict
            .get(OVERRIDE_ACTION_CREATED_AT)
            .and_then(Value::as_str)
            .filter(|text| !text.is_empty())?;
        let creation_time_millis: i64 = string_to_int(creation_time_string)?;

        let action = if action_string == OVERRIDE_ACTION_LOCK {
            Action::Lock
        } else {
            Action::Unlock
        };
        let creation_time = Time::UNIX_EPOCH + TimeDelta::from_millis(creation_time_millis);

        let duration = match dict
            .get(OVERRIDE_ACTION_SPECIFIC_DATA)
            .and_then(Value::as_dict)
            .and_then(|action_dict| action_dict.get(OVERRIDE_ACTION_DURATION))
        {
            Some(value) => Some(TimeDelta::from_minutes(i64::from(value.as_int()?))),
            None => None,
        };
        Some(TimeLimitOverride::new(action, creation_time, duration))
    }

    /// `MostRecentFromList(list)`: the override that was created most recently.
    /// Entries that cannot be parsed are skipped. Returns `None` if `list` is
    /// missing or has no valid entry. On a tie, the first entry wins.
    pub fn most_recent_from_list(list: Option<&List>) -> Option<TimeLimitOverride> {
        let list = list?;
        let mut last_override: Option<TimeLimitOverride> = None;
        for override_value in list {
            let Some(current_override) =
                TimeLimitOverride::from_dictionary(override_value.as_dict())
            else {
                continue;
            };
            let replace = match last_override {
                None => true,
                Some(last) => current_override.created_at > last.created_at,
            };
            if replace {
                last_override = Some(current_override);
            }
        }
        last_override
    }

    /// `action()`.
    pub fn action(&self) -> Action {
        self.action
    }

    /// `created_at()`: the time the override was created.
    pub fn created_at(&self) -> Time {
        self.created_at
    }

    /// `duration()`: the override duration, if it is set.
    pub fn duration(&self) -> Option<TimeDelta> {
        self.duration
    }

    /// `IsLock()`: whether this is a locking override.
    pub fn is_lock(&self) -> bool {
        self.action == Action::Lock
    }

    /// `ToDictionary()`: serializes the override to a dictionary.
    pub fn to_dictionary(&self) -> Dict {
        let mut dict = Dict::new();
        dict.insert(
            OVERRIDE_ACTION.to_owned(),
            Value::from(action_to_string(self.action)),
        );
        dict.insert(
            OVERRIDE_ACTION_CREATED_AT.to_owned(),
            Value::from(policy_timestamp(self.created_at)),
        );
        if let Some(duration) = self.duration {
            let mut duration_dict = Dict::new();
            duration_dict.insert(
                OVERRIDE_ACTION_DURATION.to_owned(),
                Value::Int(saturated_i32(duration.in_minutes())),
            );
            dict.insert(
                OVERRIDE_ACTION_SPECIFIC_DATA.to_owned(),
                Value::Dict(duration_dict),
            );
        }
        dict
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lock_override() -> TimeLimitOverride {
        TimeLimitOverride::new(
            Action::Lock,
            Time::UNIX_EPOCH + TimeDelta::from_millis(1_000),
            Some(TimeDelta::from_minutes(30)),
        )
    }

    #[test]
    fn to_dictionary_and_back() {
        let dict = lock_override().to_dictionary();
        assert_eq!(dict.get("action"), Some(&Value::String("LOCK".to_owned())));
        assert_eq!(
            dict.get("created_at_millis"),
            Some(&Value::String("1000".to_owned()))
        );
        assert_eq!(
            TimeLimitOverride::from_dictionary(Some(&dict)),
            Some(lock_override())
        );
    }

    #[test]
    fn unlock_without_duration() {
        let original = TimeLimitOverride::new(
            Action::Unlock,
            Time::UNIX_EPOCH + TimeDelta::from_millis(5),
            None,
        );
        let dict = original.to_dictionary();
        assert!(!dict.contains_key("action_specific_data"));
        assert_eq!(
            TimeLimitOverride::from_dictionary(Some(&dict)),
            Some(original)
        );
    }

    #[test]
    fn invalid_dictionaries_are_rejected() {
        assert_eq!(TimeLimitOverride::from_dictionary(None), None);
        let mut dict = lock_override().to_dictionary();
        dict.insert("action".to_owned(), Value::String(String::new()));
        assert_eq!(TimeLimitOverride::from_dictionary(Some(&dict)), None);
        let mut dict = lock_override().to_dictionary();
        dict.insert("created_at_millis".to_owned(), Value::Int(5));
        assert_eq!(TimeLimitOverride::from_dictionary(Some(&dict)), None);
    }

    #[test]
    fn most_recent_from_list_takes_the_latest() {
        let older = TimeLimitOverride::new(
            Action::Unlock,
            Time::UNIX_EPOCH + TimeDelta::from_secs(1),
            None,
        );
        let newer = TimeLimitOverride::new(
            Action::Lock,
            Time::UNIX_EPOCH + TimeDelta::from_secs(2),
            Some(TimeDelta::from_minutes(30)),
        );
        let list: List = vec![
            Value::Dict(older.to_dictionary()),
            Value::Int(7),
            Value::Dict(newer.to_dictionary()),
        ];
        assert_eq!(
            TimeLimitOverride::most_recent_from_list(Some(&list)),
            Some(newer)
        );
        assert_eq!(TimeLimitOverride::most_recent_from_list(None), None);
        assert_eq!(
            TimeLimitOverride::most_recent_from_list(Some(&Vec::new())),
            None
        );
    }

    #[test]
    fn action_strings() {
        assert_eq!(action_to_string(Action::Lock), "LOCK");
        assert_eq!(action_to_string(Action::Unlock), "UNLOCK");
        assert!(lock_override().is_lock());
    }
}
