// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/multidevice/beacon_seed.h` and `.cc`.

use chromium_base::strings::base64_encode;
use chromium_base::time::{Time, TimeDelta};
use chromium_proto::chromeos::ash::services::device_sync::proto::{
    cryptauth_api, cryptauth_better_together_device_metadata as cryptauthv2,
};

/// Formats a time as `base::TimeFormatShortDateAndTimeWithTimeZone` does. The
/// output depends on the locale, which is not in the base crate, so the caller
/// supplies it.
pub trait TimeFormatter {
    /// The short date and time of `time`, with the time zone.
    fn format_short_date_and_time_with_time_zone(&self, time: Time) -> String;
}

/// `Time::FromMillisecondsSinceUnixEpoch()`.
fn time_from_millis(millis: i64) -> Time {
    Time::UNIX_EPOCH + TimeDelta::from_millis(millis)
}

/// `Time::InMillisecondsSinceUnixEpoch()`.
fn time_to_millis(time: Time) -> i64 {
    (time - Time::UNIX_EPOCH).in_millis()
}

/// Salt value used to generate ephemeral IDs for bootstrapping connections. A
/// `BeaconSeed` value is valid only between its start and end times.
///
/// This type should always be preferred over the `cryptauth::BeaconSeed`
/// proto, except when communicating with the CryptAuth server.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BeaconSeed {
    data: Vec<u8>,
    start_time: Time,
    end_time: Time,
}

impl BeaconSeed {
    /// The constructor with the data and the times.
    pub fn new(data: Vec<u8>, start_time: Time, end_time: Time) -> Self {
        Self {
            data,
            start_time,
            end_time,
        }
    }

    /// `data()`. The bytes of the seed, which are not text.
    pub fn data(&self) -> &[u8] {
        &self.data
    }

    /// `start_time()`.
    pub fn start_time(&self) -> Time {
        self.start_time
    }

    /// `end_time()`.
    pub fn end_time(&self) -> Time {
        self.end_time
    }

    /// The text of `operator<<`:
    /// `{base_64_data: "...", start_time: "...", end_time: "..."}`. The times
    /// are formatted by `time_formatter`.
    pub fn log_string(&self, time_formatter: &dyn TimeFormatter) -> String {
        format!(
            "{{base_64_data: \"{}\", start_time: \"{}\", end_time: \"{}\"}}",
            base64_encode(&self.data),
            time_formatter.format_short_date_and_time_with_time_zone(self.start_time),
            time_formatter.format_short_date_and_time_with_time_zone(self.end_time),
        )
    }
}

/// `FromCryptAuthSeed()`.
pub fn from_cryptauth_seed(cryptauth_seed: &cryptauth_api::BeaconSeed) -> BeaconSeed {
    BeaconSeed::new(
        cryptauth_seed.data().to_vec(),
        time_from_millis(cryptauth_seed.start_time_millis()),
        time_from_millis(cryptauth_seed.end_time_millis()),
    )
}

/// `ToCryptAuthSeed()`.
pub fn to_cryptauth_seed(multidevice_seed: &BeaconSeed) -> cryptauth_api::BeaconSeed {
    cryptauth_api::BeaconSeed {
        data: Some(multidevice_seed.data.clone()),
        start_time_millis: Some(time_to_millis(multidevice_seed.start_time)),
        end_time_millis: Some(time_to_millis(multidevice_seed.end_time)),
        unknown_fields: Vec::new(),
    }
}

/// `FromCryptAuthV2Seed()`.
pub fn from_cryptauth_v2_seed(cryptauth_seed: &cryptauthv2::BeaconSeed) -> BeaconSeed {
    BeaconSeed::new(
        cryptauth_seed.data.clone(),
        time_from_millis(cryptauth_seed.start_time_millis),
        time_from_millis(cryptauth_seed.end_time_millis),
    )
}

/// `ToCryptAuthV2Seed()`.
pub fn to_cryptauth_v2_seed(multidevice_seed: &BeaconSeed) -> cryptauthv2::BeaconSeed {
    cryptauthv2::BeaconSeed {
        data: multidevice_seed.data.clone(),
        start_time_millis: time_to_millis(multidevice_seed.start_time),
        end_time_millis: time_to_millis(multidevice_seed.end_time),
        unknown_fields: Vec::new(),
    }
}

/// `ToCryptAuthSeedList()`.
pub fn to_cryptauth_seed_list(
    multidevice_seed_list: &[BeaconSeed],
) -> Vec<cryptauth_api::BeaconSeed> {
    multidevice_seed_list
        .iter()
        .map(to_cryptauth_seed)
        .collect()
}

/// `FromCryptAuthSeedList()`.
pub fn from_cryptauth_seed_list(
    cryptauth_seed_list: &[cryptauth_api::BeaconSeed],
) -> Vec<BeaconSeed> {
    cryptauth_seed_list
        .iter()
        .map(from_cryptauth_seed)
        .collect()
}

/// `FromCryptAuthV2SeedRepeatedPtrField()`. The repeated field is a slice here.
pub fn from_cryptauth_v2_seed_repeated_ptr_field(
    cryptauth_seed_list: &[cryptauthv2::BeaconSeed],
) -> Vec<BeaconSeed> {
    cryptauth_seed_list
        .iter()
        .map(from_cryptauth_v2_seed)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FixedFormatter;

    impl TimeFormatter for FixedFormatter {
        fn format_short_date_and_time_with_time_zone(&self, time: Time) -> String {
            format!("t{}", time_to_millis(time))
        }
    }

    #[test]
    fn default_seed_is_empty() {
        let seed = BeaconSeed::default();
        assert!(seed.data().is_empty());
        assert_eq!(seed.start_time(), Time::default());
    }

    #[test]
    fn cryptauth_seed_round_trip_keeps_millis() {
        let seed = BeaconSeed::new(
            b"seed".to_vec(),
            time_from_millis(1_000),
            time_from_millis(2_000),
        );
        let proto = to_cryptauth_seed(&seed);
        assert_eq!(proto.start_time_millis(), 1_000);
        assert_eq!(from_cryptauth_seed(&proto), seed);
        let v2 = to_cryptauth_v2_seed(&seed);
        assert_eq!(from_cryptauth_v2_seed(&v2), seed);
    }

    #[test]
    fn log_string_uses_the_formatter() {
        let seed = BeaconSeed::new(b"ab".to_vec(), time_from_millis(5), time_from_millis(6));
        assert_eq!(
            seed.log_string(&FixedFormatter),
            "{base_64_data: \"YWI=\", start_time: \"t5\", end_time: \"t6\"}"
        );
    }
}
