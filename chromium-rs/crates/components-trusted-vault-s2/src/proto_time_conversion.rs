// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/trusted_vault/proto_time_conversion.h` and `.cc`.
//!
//! Converts between `base::Time` and the milliseconds since the Unix epoch
//! that the protocol buffers store.

use chromium_base::time::{Time, TimeDelta};

/// `TimeToProtoTime`: the milliseconds since the Unix epoch, rounded towards
/// zero.
pub fn time_to_proto_time(time: Time) -> i64 {
    (time - Time::UNIX_EPOCH).in_millis()
}

/// `ProtoTimeToTime`: the time that is `proto_time` milliseconds after the
/// Unix epoch. The C++ `base::Milliseconds` saturates, and so does this.
pub fn proto_time_to_time(proto_time: i64) -> Time {
    Time::UNIX_EPOCH + TimeDelta::from_millis(proto_time)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_convert_proto_time_to_time_and_back() {
        let proto_time_ms_since_unix_epoch: i64 = 100;
        let time = Time::UNIX_EPOCH + TimeDelta::from_millis(proto_time_ms_since_unix_epoch);

        assert_eq!(proto_time_to_time(proto_time_ms_since_unix_epoch), time);
        assert_eq!(time_to_proto_time(time), proto_time_ms_since_unix_epoch);
    }
}
