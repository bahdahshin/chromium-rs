// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/trust_tokens/trust_token_client_data_canonicalization.{h,cc}`.

use chromium_base::time::{Time, TimeDelta};
use components_cbor_s1::values::{MapValue, Value};
use components_cbor_s1::writer::{Config, Writer};
use url_s3::origin::Origin;

const REDEMPTION_TIMESTAMP_KEY: &str = "redemption-timestamp";
const REDEEMING_ORIGIN_KEY: &str = "redeeming-origin";

/// `base::Time::UnixEpoch()`. `Time::from_time_t(0)` is the null time in the
/// C++ too, so it is not used here.
pub fn unix_epoch() -> Time {
    Time::from_origin(TimeDelta::from_secs(11_644_473_600))
}

/// `CanonicalizeTrustTokenClientDataForRedemption`: the CBOR map of the
/// redemption time (whole seconds since the Unix epoch) and the serialized
/// top-frame origin. Returns `None` when the time is before the Unix epoch.
pub fn canonicalize_trust_token_client_data_for_redemption(
    redemption_timestamp: Time,
    top_frame_origin: &Origin,
) -> Option<Vec<u8>> {
    debug_assert!(!top_frame_origin.opaque());
    let mut map = MapValue::new();
    let redemption_timestamp_minus_unix_epoch = redemption_timestamp - unix_epoch();
    if redemption_timestamp_minus_unix_epoch.in_micros() < 0 {
        return None;
    }
    map.insert(
        Value::String(REDEMPTION_TIMESTAMP_KEY.to_string()),
        Value::Integer(redemption_timestamp_minus_unix_epoch.in_secs()),
    );
    // The serialized origin is kept as bytes, as the C++ `std::string` is.
    let origin = top_frame_origin.serialize();
    let origin_value = match String::from_utf8(origin) {
        Ok(text) => Value::String(text),
        Err(error) => Value::InvalidUtf8(error.into_bytes()),
    };
    map.insert(
        Value::String(REDEEMING_ORIGIN_KEY.to_string()),
        origin_value,
    );
    Writer::write_with_config(
        components_cbor_s1::values::ValueView::from(&Value::Map(map)),
        &Config::default(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use components_cbor_s1::reader::Reader;
    use url_parse_s1::{gurl, Url};

    fn top_frame_origin() -> Origin {
        Origin::create(&Url::default(), &gurl("https://topframe.example"))
    }

    #[test]
    fn time_before_unix_epoch() {
        let before_epoch = unix_epoch() - TimeDelta::from_secs(1);
        assert_eq!(
            canonicalize_trust_token_client_data_for_redemption(before_epoch, &top_frame_origin()),
            None
        );
    }

    #[test]
    fn serialize_then_deserialize() {
        let now = unix_epoch() + TimeDelta::from_secs(1_700_000_000);
        let serialization =
            canonicalize_trust_token_client_data_for_redemption(now, &top_frame_origin())
                .expect("serialized");
        let decoded = Reader::read(
            &serialization,
            None,
            components_cbor_s1::writer::DEFAULT_MAX_NESTING_DEPTH as i32,
        )
        .expect("valid CBOR");
        assert!(decoded.is_map());
        let map = decoded.get_map();
        assert_eq!(
            map.get(&Value::String("redemption-timestamp".to_string()))
                .map(|v| v.get_unsigned()),
            Some(1_700_000_000)
        );
        assert_eq!(
            map.get(&Value::String("redeeming-origin".to_string()))
                .map(|v| v.get_string()),
            Some("https://topframe.example")
        );
    }
}
