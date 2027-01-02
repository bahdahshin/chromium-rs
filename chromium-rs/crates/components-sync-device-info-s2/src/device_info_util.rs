// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync_device_info/device_info_util.h` and `.cc`: the pulse
//! interval, the active threshold and the client tag of a device.

use chromium_base::time::{Time, TimeDelta};
use chromium_proto::components::sync::protocol::device_info_specifics::DeviceInfoSpecifics;

/// `syncer::DeviceInfoUtil`.
pub struct DeviceInfoUtil;

/// `DeviceInfoUtil::kClientTagPrefix`: the prefix of the client tag. It is
/// needed for backwards compatibility, so that every client hashes the same
/// tag.
pub const CLIENT_TAG_PREFIX: &str = "DeviceInfo_";

/// `DeviceInfoUtil::kActiveThreshold`: how long a device can go without an
/// update before it is no longer counted as active.
pub const ACTIVE_THRESHOLD: TimeDelta = TimeDelta::from_days(14);

/// `kPulseInterval`.
const PULSE_INTERVAL: TimeDelta = TimeDelta::from_days(1);

/// `Age(last_update, now)`: never negative, so an update in the future is
/// the age zero.
fn age(last_update: Time, now: Time) -> TimeDelta {
    (now - last_update).max(TimeDelta::default())
}

impl DeviceInfoUtil {
    /// `GetPulseInterval()`: how often this device is updated to the sync
    /// servers while sync is running.
    pub fn get_pulse_interval() -> TimeDelta {
        PULSE_INTERVAL
    }

    /// `CalculatePulseDelay(last_update, now)`: the time to wait before
    /// pulsing, never negative.
    pub fn calculate_pulse_delay(last_update: Time, now: Time) -> TimeDelta {
        (Self::get_pulse_interval() - age(last_update, now)).max(TimeDelta::default())
    }

    /// `IsActive(last_update, now)`: whether the device was updated less than
    /// `kActiveThreshold` ago.
    pub fn is_active(last_update: Time, now: Time) -> bool {
        age(last_update, now) < ACTIVE_THRESHOLD
    }

    /// `SpecificsToTag(specifics)`: the prefix followed by the cache GUID.
    pub fn specifics_to_tag(specifics: &DeviceInfoSpecifics) -> String {
        format!("{CLIENT_TAG_PREFIX}{}", specifics.cache_guid())
    }

    /// `TagToCacheGuid(tag)`: the part of `tag` after the prefix.
    ///
    /// The C++ code DCHECKs that `tag` starts with the prefix, and then cuts
    /// off as many bytes as the prefix has. This does the same cut, and gives
    /// the empty string where the cut would split a character.
    pub fn tag_to_cache_guid(tag: &str) -> &str {
        tag.get(CLIENT_TAG_PREFIX.len()..).unwrap_or("")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The C++ test uses Time::Now(), which is not in chromium-base. These
    // fixed values give the same checks, since each test uses differences.
    fn now() -> Time {
        Time::UNIX_EPOCH + TimeDelta::from_days(20_000)
    }

    fn small() -> TimeDelta {
        TimeDelta::from_millis(1)
    }

    fn big() -> TimeDelta {
        TimeDelta::from_days(1000)
    }

    #[test]
    fn test_setup_assumptions() {
        // The tests assume `small` and `big` are smaller and bigger than both
        // constants.
        assert!(small() < ACTIVE_THRESHOLD);
        assert!(small() < DeviceInfoUtil::get_pulse_interval());
        assert!(big() > ACTIVE_THRESHOLD);
        assert!(big() > DeviceInfoUtil::get_pulse_interval());
    }

    #[test]
    fn calculate_pulse_delay_same() {
        let zero = Time::default();
        assert_eq!(
            DeviceInfoUtil::get_pulse_interval(),
            DeviceInfoUtil::calculate_pulse_delay(zero, zero)
        );
        assert_eq!(
            DeviceInfoUtil::get_pulse_interval(),
            DeviceInfoUtil::calculate_pulse_delay(now(), now())
        );
        assert_eq!(
            DeviceInfoUtil::get_pulse_interval(),
            DeviceInfoUtil::calculate_pulse_delay(now() + big(), now() + big())
        );
    }

    #[test]
    fn calculate_pulse_delay_middle() {
        let zero = Time::default();
        assert_eq!(
            DeviceInfoUtil::get_pulse_interval() - small(),
            DeviceInfoUtil::calculate_pulse_delay(zero, zero + small())
        );
        assert_eq!(
            small(),
            DeviceInfoUtil::calculate_pulse_delay(
                zero,
                zero + DeviceInfoUtil::get_pulse_interval() - small()
            )
        );
    }

    #[test]
    fn calculate_pulse_delay_stale() {
        let zero = Time::default();
        let interval = DeviceInfoUtil::get_pulse_interval();
        assert_eq!(
            TimeDelta::default(),
            DeviceInfoUtil::calculate_pulse_delay(zero, zero + interval)
        );
        assert_eq!(
            TimeDelta::default(),
            DeviceInfoUtil::calculate_pulse_delay(zero, zero + interval + small())
        );
        assert_eq!(
            TimeDelta::default(),
            DeviceInfoUtil::calculate_pulse_delay(zero, zero + interval + small())
        );
        assert_eq!(
            TimeDelta::default(),
            DeviceInfoUtil::calculate_pulse_delay(now(), now() + interval)
        );
    }

    #[test]
    fn calculate_pulse_delay_future() {
        let zero = Time::default();
        let interval = DeviceInfoUtil::get_pulse_interval();
        assert_eq!(
            interval,
            DeviceInfoUtil::calculate_pulse_delay(zero + small(), zero)
        );
        assert_eq!(
            interval,
            DeviceInfoUtil::calculate_pulse_delay(zero + interval, zero)
        );
        assert_eq!(
            interval,
            DeviceInfoUtil::calculate_pulse_delay(zero + big(), zero)
        );
        assert_eq!(
            interval,
            DeviceInfoUtil::calculate_pulse_delay(now() + big(), now())
        );
    }

    #[test]
    fn is_active() {
        let zero = Time::default();
        assert!(DeviceInfoUtil::is_active(zero, zero));
        assert!(DeviceInfoUtil::is_active(now(), now()));
        assert!(DeviceInfoUtil::is_active(now(), now() + small()));
        assert!(DeviceInfoUtil::is_active(
            now(),
            now() + ACTIVE_THRESHOLD - small()
        ));
        assert!(!DeviceInfoUtil::is_active(now(), now() + ACTIVE_THRESHOLD));
        assert!(!DeviceInfoUtil::is_active(
            now(),
            now() + ACTIVE_THRESHOLD + small()
        ));
        assert!(!DeviceInfoUtil::is_active(
            now(),
            now() + ACTIVE_THRESHOLD + big()
        ));
        assert!(DeviceInfoUtil::is_active(now() + small(), now()));
        assert!(DeviceInfoUtil::is_active(now() + big(), now()));
    }

    #[test]
    fn tag_round_trip() {
        let mut specifics = DeviceInfoSpecifics::default();
        assert_eq!(
            "",
            DeviceInfoUtil::tag_to_cache_guid(&DeviceInfoUtil::specifics_to_tag(&specifics))
        );

        specifics.cache_guid = Some("guid".to_string());
        assert_eq!(
            "guid",
            DeviceInfoUtil::tag_to_cache_guid(&DeviceInfoUtil::specifics_to_tag(&specifics))
        );

        specifics.cache_guid = Some(CLIENT_TAG_PREFIX.to_string());
        assert_eq!(
            CLIENT_TAG_PREFIX,
            DeviceInfoUtil::tag_to_cache_guid(&DeviceInfoUtil::specifics_to_tag(&specifics))
        );
    }

    #[test]
    fn specifics_to_tag_uses_prefix() {
        let specifics = DeviceInfoSpecifics {
            cache_guid: Some("abc".to_string()),
            ..DeviceInfoSpecifics::default()
        };
        assert_eq!(
            DeviceInfoUtil::specifics_to_tag(&specifics),
            "DeviceInfo_abc"
        );
    }
}
