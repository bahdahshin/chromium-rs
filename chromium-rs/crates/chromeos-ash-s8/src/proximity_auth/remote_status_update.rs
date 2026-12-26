// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/proximity_auth/remote_status_update.h` and
//! `.cc`.

use chromeos_ash_s1::pa_log;
use chromium_base::value::{Dict, Value};

/// The value of the `type` field of a status update.
const STATUS_UPDATE_TYPE: &str = "status_update";

// Keys of the serialized RemoteStatusUpdate object.
const TYPE: &str = "type";
const USER_PRESENCE: &str = "user_presence";
const SECURE_SCREEN_LOCK: &str = "secure_screen_lock";
const TRUST_AGENT: &str = "trust_agent";

/// Corresponds to the values of the `user_presence` field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UserPresence {
    UserPresent,
    UserAbsent,
    UserPresenceUnknown,
    UserPresenceSecondary,
    UserPresenceBackground,
}

/// Corresponds to the values of the `secure_screen_lock` field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SecureScreenLockState {
    SecureScreenLockEnabled,
    SecureScreenLockDisabled,
    SecureScreenLockStateUnknown,
}

/// Corresponds to the values of the `trust_agent` field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrustAgentState {
    TrustAgentEnabled,
    TrustAgentDisabled,
    TrustAgentUnsupported,
}

/// A `status_update` message received from the remote device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RemoteStatusUpdate {
    pub user_presence: UserPresence,
    pub secure_screen_lock_state: SecureScreenLockState,
    pub trust_agent_state: TrustAgentState,
}

/// The string value of `key` in `dict`, if it is a string.
fn find_string<'a>(dict: &'a Dict, key: &str) -> Option<&'a str> {
    dict.get(key).and_then(Value::as_str)
}

impl RemoteStatusUpdate {
    /// Parses a dictionary into a status update. Returns `None` if the type is not
    /// `status_update`, if a field is missing, or if a value is not known. Extra
    /// fields are ignored.
    pub fn deserialize(serialized_value: &Dict) -> Option<Self> {
        let update_type = find_string(serialized_value, TYPE);
        if update_type != Some(STATUS_UPDATE_TYPE) {
            pa_log!(
                Error,
                "Unable to parse remote status update: unexpected type. Expected: '{}', Saw: '{}'.",
                STATUS_UPDATE_TYPE,
                update_type.unwrap_or_default()
            );
            return None;
        }

        let (Some(user_presence), Some(secure_screen_lock), Some(trust_agent)) = (
            find_string(serialized_value, USER_PRESENCE),
            find_string(serialized_value, SECURE_SCREEN_LOCK),
            find_string(serialized_value, TRUST_AGENT),
        ) else {
            pa_log!(
                Error,
                "Unable to parse remote status update: missing data value. Status update:\n{}",
                Value::Dict(serialized_value.clone()).to_json()
            );
            return None;
        };

        let user_presence = match user_presence {
            "present" => UserPresence::UserPresent,
            "absent" => UserPresence::UserAbsent,
            "unknown" => UserPresence::UserPresenceUnknown,
            "secondary" => UserPresence::UserPresenceSecondary,
            "background" => UserPresence::UserPresenceBackground,
            other => {
                pa_log!(
                    Error,
                    "Unable to parse remote status update: invalid user presence: '{other}'."
                );
                return None;
            }
        };

        let secure_screen_lock_state = match secure_screen_lock {
            "enabled" => SecureScreenLockState::SecureScreenLockEnabled,
            "disabled" => SecureScreenLockState::SecureScreenLockDisabled,
            "unknown" => SecureScreenLockState::SecureScreenLockStateUnknown,
            other => {
                pa_log!(
                    Error,
                    "Unable to parse remote status update: invalid secure screen lock state: '{other}'."
                );
                return None;
            }
        };

        let trust_agent_state = match trust_agent {
            "enabled" => TrustAgentState::TrustAgentEnabled,
            "disabled" => TrustAgentState::TrustAgentDisabled,
            "unsupported" => TrustAgentState::TrustAgentUnsupported,
            other => {
                pa_log!(
                    Error,
                    "Unable to parse remote status update: invalid trust agent state: '{other}'."
                );
                return None;
            }
        };

        Some(Self {
            user_presence,
            secure_screen_lock_state,
            trust_agent_state,
        })
    }
}

#[cfg(test)]
mod tests {
    use chromium_base::value::JsonOptions;

    use super::*;

    /// Parses `json` into a status update.
    fn parse_json(json: &str) -> Option<RemoteStatusUpdate> {
        let value = Value::from_json_with(json, JsonOptions::CHROMIUM_EXTENSIONS)
            .expect("the test JSON is valid");
        RemoteStatusUpdate::deserialize(value.as_dict().expect("the test JSON is a dictionary"))
    }

    #[test]
    fn deserialize_valid_user_present() {
        let parsed_update = parse_json(
            r#"{
                "type": "status_update",
                "user_presence": "present",
                "secure_screen_lock": "enabled",
                "trust_agent": "enabled"
            }"#,
        );
        let parsed_update = parsed_update.expect("parsed");
        assert_eq!(UserPresence::UserPresent, parsed_update.user_presence);
        assert_eq!(
            SecureScreenLockState::SecureScreenLockEnabled,
            parsed_update.secure_screen_lock_state
        );
        assert_eq!(
            TrustAgentState::TrustAgentEnabled,
            parsed_update.trust_agent_state
        );
    }

    #[test]
    fn deserialize_valid_user_absent() {
        let parsed_update = parse_json(
            r#"{
                "type": "status_update",
                "user_presence": "absent",
                "secure_screen_lock": "disabled",
                "trust_agent": "disabled"
            }"#,
        );
        let parsed_update = parsed_update.expect("parsed");
        assert_eq!(UserPresence::UserAbsent, parsed_update.user_presence);
        assert_eq!(
            SecureScreenLockState::SecureScreenLockDisabled,
            parsed_update.secure_screen_lock_state
        );
        assert_eq!(
            TrustAgentState::TrustAgentDisabled,
            parsed_update.trust_agent_state
        );
    }

    #[test]
    fn deserialize_valid_user_secondary() {
        let parsed_update = parse_json(
            r#"{
                "type": "status_update",
                "user_presence": "secondary",
                "secure_screen_lock": "disabled",
                "trust_agent": "disabled"
            }"#,
        );
        let parsed_update = parsed_update.expect("parsed");
        assert_eq!(
            UserPresence::UserPresenceSecondary,
            parsed_update.user_presence
        );
        assert_eq!(
            SecureScreenLockState::SecureScreenLockDisabled,
            parsed_update.secure_screen_lock_state
        );
        assert_eq!(
            TrustAgentState::TrustAgentDisabled,
            parsed_update.trust_agent_state
        );
    }

    #[test]
    fn deserialize_valid_user_background() {
        let parsed_update = parse_json(
            r#"{
                "type": "status_update",
                "user_presence": "background",
                "secure_screen_lock": "disabled",
                "trust_agent": "disabled"
            }"#,
        );
        let parsed_update = parsed_update.expect("parsed");
        assert_eq!(
            UserPresence::UserPresenceBackground,
            parsed_update.user_presence
        );
        assert_eq!(
            SecureScreenLockState::SecureScreenLockDisabled,
            parsed_update.secure_screen_lock_state
        );
        assert_eq!(
            TrustAgentState::TrustAgentDisabled,
            parsed_update.trust_agent_state
        );
    }

    #[test]
    fn deserialize_valid_unknown() {
        let parsed_update = parse_json(
            r#"{
                "type": "status_update",
                "user_presence": "unknown",
                "secure_screen_lock": "unknown",
                "trust_agent": "unsupported"
            }"#,
        );
        let parsed_update = parsed_update.expect("parsed");
        assert_eq!(
            UserPresence::UserPresenceUnknown,
            parsed_update.user_presence
        );
        assert_eq!(
            SecureScreenLockState::SecureScreenLockStateUnknown,
            parsed_update.secure_screen_lock_state
        );
        assert_eq!(
            TrustAgentState::TrustAgentUnsupported,
            parsed_update.trust_agent_state
        );
    }

    #[test]
    fn deserialize_missing_user_presence() {
        assert!(parse_json(
            r#"{
                "type": "status_update",
                "secure_screen_lock": "enabled",
                "trust_agent": "enabled"
            }"#
        )
        .is_none());
    }

    #[test]
    fn deserialize_missing_secure_screen_lock() {
        assert!(parse_json(
            r#"{
                "type": "status_update",
                "user_presence": "present",
                "trust_agent": "enabled"
            }"#
        )
        .is_none());
    }

    #[test]
    fn deserialize_missing_trust_agent() {
        assert!(parse_json(
            r#"{
                "type": "status_update",
                "user_presence": "present",
                "secure_screen_lock": "enabled"
            }"#
        )
        .is_none());
    }

    #[test]
    fn deserialize_invalid_type() {
        assert!(parse_json(
            r#"{
                "type": "garbage",
                "user_presence": "present",
                "secure_screen_lock": "enabled",
                "trust_agent": "enabled"
            }"#
        )
        .is_none());
    }

    #[test]
    fn deserialize_invalid_presence() {
        assert!(parse_json(
            r#"{
                "type": "status_update",
                "user_presence": "garbage",
                "secure_screen_lock": "enabled",
                "trust_agent": "enabled"
            }"#
        )
        .is_none());
    }

    #[test]
    fn deserialize_invalid_lock() {
        assert!(parse_json(
            r#"{
                "type": "status_update",
                "user_presence": "present",
                "secure_screen_lock": "garbage",
                "trust_agent": "enabled"
            }"#
        )
        .is_none());
    }

    #[test]
    fn deserialize_invalid_agent() {
        assert!(parse_json(
            r#"{
                "type": "status_update",
                "user_presence": "present",
                "secure_screen_lock": "enabled",
                "trust_agent": "garbage"
            }"#
        )
        .is_none());
    }

    /// Extra fields do not stop the parsing. This keeps it forward compatible.
    #[test]
    fn deserialize_valid_status_with_extra_fields() {
        let parsed_update = parse_json(
            r#"{
                "type": "status_update",
                "user_presence": "present",
                "secure_screen_lock": "enabled",
                "trust_agent": "enabled",
                "secret_sauce": "chipotle"
            }"#,
        );
        let parsed_update = parsed_update.expect("parsed");
        assert_eq!(UserPresence::UserPresent, parsed_update.user_presence);
        assert_eq!(
            SecureScreenLockState::SecureScreenLockEnabled,
            parsed_update.secure_screen_lock_state
        );
        assert_eq!(
            TrustAgentState::TrustAgentEnabled,
            parsed_update.trust_agent_state
        );
    }
}
