// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/stream_transport/public/payload_type_mapping.h`.
//!
//! `browser_actuator::ActuatorDownstreamPayloadType` is a generated proto enum
//! that is not in `chromium-proto`. It is represented by
//! [`ActuatorDownstreamPayloadType`], an open number with the values of the
//! `.proto` file, so that unknown values can still be passed in and rejected.

use components_page_content_annotations_s1::stream_transport_common::PayloadType;

/// `browser_actuator::ActuatorDownstreamPayloadType`: the wire enum, as an
/// open number. Values as in `actuator_downstream_message.proto`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActuatorDownstreamPayloadType(pub i32);

impl ActuatorDownstreamPayloadType {
    /// `ACTUATOR_DOWNSTREAM_PAYLOAD_TYPE_UNSPECIFIED`.
    pub const UNSPECIFIED: Self = Self(0);
    /// `ACTUATOR_DOWNSTREAM_PAYLOAD_TYPE_CONTROL_COMMAND`.
    pub const CONTROL_COMMAND: Self = Self(1);
    /// `ACTUATOR_DOWNSTREAM_PAYLOAD_TYPE_EXPERIMENTAL_TRIGGERING`.
    pub const EXPERIMENTAL_TRIGGERING: Self = Self(2);
    /// `ACTUATOR_DOWNSTREAM_PAYLOAD_TYPE_ACTUATION`.
    pub const ACTUATION: Self = Self(3);
    /// `ACTUATOR_DOWNSTREAM_PAYLOAD_TYPE_TASK_INGRESS`.
    pub const TASK_INGRESS: Self = Self(4);
    /// `ACTUATOR_DOWNSTREAM_PAYLOAD_TYPE_PROBE`.
    pub const PROBE: Self = Self(5);
}

/// `kRoutablePayloadTypes`: every payload type that can be routed to a
/// handler. `kUnspecified` is excluded.
pub const ROUTABLE_PAYLOAD_TYPES: [PayloadType; 5] = [
    PayloadType::Control,
    PayloadType::ExperimentalTriggering,
    PayloadType::Actuation,
    PayloadType::TaskIngress,
    PayloadType::Probe,
];

/// Returns the wire enum used to tag a downstream payload of `payload_type`.
///
/// # Panics
///
/// Panics for `PayloadType::Unspecified`, which C++ reaches `NOTREACHED()` for.
pub fn to_downstream_proto_payload_type(
    payload_type: PayloadType,
) -> ActuatorDownstreamPayloadType {
    match payload_type {
        PayloadType::Control => ActuatorDownstreamPayloadType::CONTROL_COMMAND,
        PayloadType::ExperimentalTriggering => {
            ActuatorDownstreamPayloadType::EXPERIMENTAL_TRIGGERING
        }
        PayloadType::Actuation => ActuatorDownstreamPayloadType::ACTUATION,
        PayloadType::TaskIngress => ActuatorDownstreamPayloadType::TASK_INGRESS,
        PayloadType::Probe => ActuatorDownstreamPayloadType::PROBE,
        PayloadType::Unspecified => panic!("NOTREACHED: unspecified payload type"),
    }
}

/// Returns the expected `Any.type_url` for a downstream payload.
///
/// # Panics
///
/// Panics for `PayloadType::Unspecified`, which C++ reaches `NOTREACHED()` for.
pub fn expected_type_url(payload_type: PayloadType) -> &'static str {
    match payload_type {
        PayloadType::Control => "type.googleapis.com/browser_actuator.ControlCommand",
        PayloadType::ExperimentalTriggering => {
            "type.googleapis.com/components_sharing_message.GlicExperimentalTriggering"
        }
        PayloadType::Actuation => "type.googleapis.com/actor.proto.ServerToBrowserPayload",
        PayloadType::TaskIngress => {
            "type.googleapis.com/browser_actuator.TaskIngressDownstreamPayload"
        }
        PayloadType::Probe => "type.googleapis.com/browser_actuator.TransportProbe",
        PayloadType::Unspecified => panic!("NOTREACHED: unspecified payload type"),
    }
}

/// Returns the payload type that `proto_type` routes to, or `None` if it is
/// unspecified or not a value this client knows how to route.
pub fn from_downstream_proto_payload_type(
    proto_type: ActuatorDownstreamPayloadType,
) -> Option<PayloadType> {
    if proto_type == ActuatorDownstreamPayloadType::UNSPECIFIED {
        return None;
    }
    ROUTABLE_PAYLOAD_TYPES
        .into_iter()
        .find(|&payload_type| to_downstream_proto_payload_type(payload_type) == proto_type)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use components_page_content_annotations_s1::stream_transport_common::TYPE_URL_PREFIX;

    use super::*;

    #[test]
    fn maps_payload_type_to_wire_enum() {
        assert_eq!(
            to_downstream_proto_payload_type(PayloadType::Control),
            ActuatorDownstreamPayloadType::CONTROL_COMMAND
        );
        assert_eq!(
            to_downstream_proto_payload_type(PayloadType::ExperimentalTriggering),
            ActuatorDownstreamPayloadType::EXPERIMENTAL_TRIGGERING
        );
        assert_eq!(
            to_downstream_proto_payload_type(PayloadType::Actuation),
            ActuatorDownstreamPayloadType::ACTUATION
        );
        assert_eq!(
            to_downstream_proto_payload_type(PayloadType::TaskIngress),
            ActuatorDownstreamPayloadType::TASK_INGRESS
        );
        assert_eq!(
            to_downstream_proto_payload_type(PayloadType::Probe),
            ActuatorDownstreamPayloadType::PROBE
        );
    }

    #[test]
    fn round_trips_every_routable_payload_type() {
        for payload_type in ROUTABLE_PAYLOAD_TYPES {
            assert_eq!(
                from_downstream_proto_payload_type(to_downstream_proto_payload_type(payload_type)),
                Some(payload_type)
            );
        }
    }

    #[test]
    fn maps_wire_enum_to_payload_type() {
        assert_eq!(
            from_downstream_proto_payload_type(ActuatorDownstreamPayloadType::CONTROL_COMMAND),
            Some(PayloadType::Control)
        );
        assert_eq!(
            from_downstream_proto_payload_type(
                ActuatorDownstreamPayloadType::EXPERIMENTAL_TRIGGERING
            ),
            Some(PayloadType::ExperimentalTriggering)
        );
        assert_eq!(
            from_downstream_proto_payload_type(ActuatorDownstreamPayloadType::ACTUATION),
            Some(PayloadType::Actuation)
        );
        assert_eq!(
            from_downstream_proto_payload_type(ActuatorDownstreamPayloadType::TASK_INGRESS),
            Some(PayloadType::TaskIngress)
        );
        assert_eq!(
            from_downstream_proto_payload_type(ActuatorDownstreamPayloadType::PROBE),
            Some(PayloadType::Probe)
        );
    }

    #[test]
    fn rejects_unspecified_wire_enum() {
        assert_eq!(
            from_downstream_proto_payload_type(ActuatorDownstreamPayloadType::UNSPECIFIED),
            None
        );
    }

    #[test]
    fn rejects_unknown_wire_enum() {
        assert_eq!(
            from_downstream_proto_payload_type(ActuatorDownstreamPayloadType(999)),
            None
        );
    }

    #[test]
    fn expected_type_url_is_well_formed_for_routable_types() {
        for payload_type in ROUTABLE_PAYLOAD_TYPES {
            let type_url = expected_type_url(payload_type);
            assert!(type_url.starts_with(TYPE_URL_PREFIX), "{type_url}");
            // A prefix with nothing after it would match no message at all.
            assert!(type_url.len() > TYPE_URL_PREFIX.len(), "{type_url}");
        }
    }

    #[test]
    fn expected_type_url_is_unique_per_payload_type() {
        let mut seen = BTreeSet::new();
        for payload_type in ROUTABLE_PAYLOAD_TYPES {
            assert!(
                seen.insert(expected_type_url(payload_type)),
                "Duplicate type_url: {}",
                expected_type_url(payload_type)
            );
        }
    }

    #[test]
    fn expected_type_url_for_actuation() {
        assert_eq!(
            expected_type_url(PayloadType::Actuation),
            "type.googleapis.com/actor.proto.ServerToBrowserPayload"
        );
    }

    #[test]
    fn expected_type_url_for_task_ingress() {
        assert_eq!(
            expected_type_url(PayloadType::TaskIngress),
            "type.googleapis.com/browser_actuator.TaskIngressDownstreamPayload"
        );
    }
}
