// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/stream_transport/internal/features.{h,cc}`.
//!
//! A `BASE_FEATURE_PARAM` takes the name of its object without the leading `k`,
//! as in `base::FeatureParam`.

use chromium_base::feature::{Feature, FeatureParam};
use chromium_base::time::TimeDelta;

/// `kBrowserActuatorChannelEnabled`.
pub const BROWSER_ACTUATOR_CHANNEL_ENABLED: Feature = Feature {
    name: "BrowserActuatorChannelEnabled",
    enabled_by_default: true,
};
/// `kBrowserActuatorProtoStreamTransport`.
pub const BROWSER_ACTUATOR_PROTO_STREAM_TRANSPORT: Feature = Feature {
    name: "BrowserActuatorProtoStreamTransport",
    enabled_by_default: true,
};
/// `kProtoStreamBaseReconnectionTime`.
pub const PROTO_STREAM_BASE_RECONNECTION_TIME: FeatureParam<TimeDelta> = FeatureParam {
    feature: &BROWSER_ACTUATOR_PROTO_STREAM_TRANSPORT,
    name: "ProtoStreamBaseReconnectionTime",
    default: TimeDelta::from_secs(3),
};
/// `kProtoStreamMaxReconnectionTime`.
pub const PROTO_STREAM_MAX_RECONNECTION_TIME: FeatureParam<TimeDelta> = FeatureParam {
    feature: &BROWSER_ACTUATOR_PROTO_STREAM_TRANSPORT,
    name: "ProtoStreamMaxReconnectionTime",
    default: TimeDelta::from_minutes(5),
};
/// `kProtoStreamStallTimeout`.
pub const PROTO_STREAM_STALL_TIMEOUT: FeatureParam<TimeDelta> = FeatureParam {
    feature: &BROWSER_ACTUATOR_PROTO_STREAM_TRANSPORT,
    name: "ProtoStreamStallTimeout",
    default: TimeDelta::from_minutes(2),
};
/// `kMaxTransportSessions`.
pub const MAX_TRANSPORT_SESSIONS: FeatureParam<i32> = FeatureParam {
    feature: &BROWSER_ACTUATOR_PROTO_STREAM_TRANSPORT,
    name: "MaxTransportSessions",
    default: 10,
};
/// `kTransportSessionIdleTimeout`.
pub const TRANSPORT_SESSION_IDLE_TIMEOUT: FeatureParam<TimeDelta> = FeatureParam {
    feature: &BROWSER_ACTUATOR_PROTO_STREAM_TRANSPORT,
    name: "TransportSessionIdleTimeout",
    default: TimeDelta::from_minutes(30),
};
/// `kBrowserActuatorUpstreamTimeout`.
pub const BROWSER_ACTUATOR_UPSTREAM_TIMEOUT: FeatureParam<TimeDelta> = FeatureParam {
    feature: &BROWSER_ACTUATOR_PROTO_STREAM_TRANSPORT,
    name: "BrowserActuatorUpstreamTimeout",
    default: TimeDelta::from_minutes(2),
};
/// `kMaxPendingUpstreamRequests`.
pub const MAX_PENDING_UPSTREAM_REQUESTS: FeatureParam<i32> = FeatureParam {
    feature: &BROWSER_ACTUATOR_PROTO_STREAM_TRANSPORT,
    name: "MaxPendingUpstreamRequests",
    default: 64,
};
/// `kBrowserActuatorUpstreamReplay`.
pub const BROWSER_ACTUATOR_UPSTREAM_REPLAY: Feature = Feature {
    name: "BrowserActuatorUpstreamReplay",
    enabled_by_default: true,
};
/// `kUpstreamReplayBufferMaxEntries`.
pub const UPSTREAM_REPLAY_BUFFER_MAX_ENTRIES: FeatureParam<i32> = FeatureParam {
    feature: &BROWSER_ACTUATOR_UPSTREAM_REPLAY,
    name: "UpstreamReplayBufferMaxEntries",
    default: 64,
};
/// `kUpstreamReplayBufferMaxBytes`.
pub const UPSTREAM_REPLAY_BUFFER_MAX_BYTES: FeatureParam<i32> = FeatureParam {
    feature: &BROWSER_ACTUATOR_UPSTREAM_REPLAY,
    name: "UpstreamReplayBufferMaxBytes",
    default: 1024 * 1024,
};
/// `kUpstreamReplayBufferMaxAge`.
pub const UPSTREAM_REPLAY_BUFFER_MAX_AGE: FeatureParam<TimeDelta> = FeatureParam {
    feature: &BROWSER_ACTUATOR_UPSTREAM_REPLAY,
    name: "UpstreamReplayBufferMaxAge",
    default: TimeDelta::from_hours(1),
};

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::feature::FeatureList;

    #[test]
    fn defaults_when_features_are_on_by_default() {
        let features = FeatureList::default();
        assert!(features.is_enabled(&BROWSER_ACTUATOR_CHANNEL_ENABLED));
        assert!(features.is_enabled(&BROWSER_ACTUATOR_PROTO_STREAM_TRANSPORT));
        assert_eq!(
            TimeDelta::from_secs(3),
            PROTO_STREAM_BASE_RECONNECTION_TIME.get(&features)
        );
        assert_eq!(
            TimeDelta::from_minutes(5),
            PROTO_STREAM_MAX_RECONNECTION_TIME.get(&features)
        );
        assert_eq!(
            TimeDelta::from_minutes(2),
            PROTO_STREAM_STALL_TIMEOUT.get(&features)
        );
        assert_eq!(10, MAX_TRANSPORT_SESSIONS.get(&features));
        assert_eq!(
            TimeDelta::from_minutes(30),
            TRANSPORT_SESSION_IDLE_TIMEOUT.get(&features)
        );
        assert_eq!(
            TimeDelta::from_minutes(2),
            BROWSER_ACTUATOR_UPSTREAM_TIMEOUT.get(&features)
        );
        assert_eq!(64, MAX_PENDING_UPSTREAM_REQUESTS.get(&features));
        assert!(features.is_enabled(&BROWSER_ACTUATOR_UPSTREAM_REPLAY));
        assert_eq!(64, UPSTREAM_REPLAY_BUFFER_MAX_ENTRIES.get(&features));
        assert_eq!(1024 * 1024, UPSTREAM_REPLAY_BUFFER_MAX_BYTES.get(&features));
        assert_eq!(
            TimeDelta::from_hours(1),
            UPSTREAM_REPLAY_BUFFER_MAX_AGE.get(&features)
        );
    }

    #[test]
    fn parameters_are_read_from_the_feature_and_fall_back_when_bad() {
        let mut features = FeatureList::default();
        features.set_param(
            &BROWSER_ACTUATOR_PROTO_STREAM_TRANSPORT,
            "MaxTransportSessions",
            "3",
        );
        assert_eq!(3, MAX_TRANSPORT_SESSIONS.get(&features));
        features.set_param(
            &BROWSER_ACTUATOR_PROTO_STREAM_TRANSPORT,
            "MaxPendingUpstreamRequests",
            "many",
        );
        assert_eq!(64, MAX_PENDING_UPSTREAM_REQUESTS.get(&features));
        features.set_enabled(&BROWSER_ACTUATOR_PROTO_STREAM_TRANSPORT, false);
        features.set_param(
            &BROWSER_ACTUATOR_PROTO_STREAM_TRANSPORT,
            "MaxTransportSessions",
            "3",
        );
        assert_eq!(10, MAX_TRANSPORT_SESSIONS.get(&features));
    }
}
