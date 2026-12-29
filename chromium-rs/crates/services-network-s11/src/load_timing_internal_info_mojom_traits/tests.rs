// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/load_timing_internal_info_mojom_traits_unittest.cc`.
//!
//! The C++ tests serialize with `mojo::test::SerializeAndDeserialize`. Here the
//! round trip is the trait functions, without the wire form.

use chromium_base::time::TimeDelta;
use net_base_s4::load_timing_internal_info::{
    AdvertisedAltSvcState, DohResolutionDetails, LoadTimingInternalInfo,
    MultiplexedSessionCreationInitiator, QuicConnectionReuseDetails,
    QuicSessionEstablishmentReason, QuicSessionNonReuseReason, ResolutionDetails, ResolutionSource,
    SessionSource,
};

use super::*;

/// The C++ `SerializeAndDeserialize` round trip of a `net::` enum: to the
/// mojom type and back.
fn enum_round_trip<T: EnumTraits + PartialEq + std::fmt::Debug>(original: T) -> T {
    T::from_mojom(original.to_mojom())
}

#[test]
fn multiplexed_session_creation_initiator_round_trip() {
    for &original in MultiplexedSessionCreationInitiator::ALL {
        assert_eq!(original, enum_round_trip(original));
    }
    assert_eq!(
        MultiplexedSessionCreationInitiator::kPreconnect,
        MultiplexedSessionCreationInitiator::kMaxValue
    );
}

#[test]
fn quic_session_establishment_reason_round_trip() {
    for &original in QuicSessionEstablishmentReason::ALL {
        assert_eq!(original, enum_round_trip(original));
    }
}

#[test]
fn quic_session_non_reuse_reason_round_trip() {
    for &original in QuicSessionNonReuseReason::ALL {
        assert_eq!(original, enum_round_trip(original));
    }
}

#[test]
fn next_proto_round_trip_maps_every_value() {
    use net_ssl_s1::next_proto::NextProto;
    for original in [
        NextProto::ProtoUnknown,
        NextProto::ProtoHTTP11,
        NextProto::ProtoHTTP2,
        NextProto::ProtoQUIC,
    ] {
        assert_eq!(
            original,
            next_proto_from_mojom(next_proto_to_mojom(original))
        );
    }
    // The mojom enum has the same four values, in the same order.
    assert_eq!(
        wire::NextProto::ALL,
        &[
            next_proto_to_mojom(NextProto::ProtoUnknown),
            next_proto_to_mojom(NextProto::ProtoHTTP11),
            next_proto_to_mojom(NextProto::ProtoHTTP2),
            next_proto_to_mojom(NextProto::ProtoQUIC),
        ]
    );
}

#[test]
fn http_connection_info_coarse_round_trip() {
    for &original in wire::HttpConnectionInfoCoarse::ALL {
        assert_eq!(
            original,
            wire::HttpConnectionInfoCoarse::from_mojom(original.to_mojom())
        );
    }
}

#[test]
fn quic_connection_reuse_details_nullopt_and_values() {
    // Nullopt fields.
    let original_empty = QuicConnectionReuseDetails::default();
    assert_eq!(
        original_empty,
        QuicConnectionReuseDetails::read(original_empty.clone())
    );

    // Populated fields.
    let original_populated = QuicConnectionReuseDetails {
        establishment_reason: Some(QuicSessionEstablishmentReason::kSessionExistedButNotPreconnect),
        non_reuse_reason: Some(QuicSessionNonReuseReason::kSessionExisted_MultipleReasons),
    };
    assert_eq!(
        original_populated,
        QuicConnectionReuseDetails::read(original_populated.clone())
    );
}

#[test]
fn default_load_timing_internal_info() {
    let default_info = LoadTimingInternalInfo::default();
    let deserialized = LoadTimingInternalInfo::read(default_info.clone());
    assert_eq!(deserialized, default_info);
    assert!(deserialized.quic_connection_reuse_details.is_none());
    assert!(deserialized.session_creation_initiator.is_none());
}

#[test]
fn serialize_and_deserialize() {
    let mut original = LoadTimingInternalInfo {
        max_stream_limit_pending_delay: Some(TimeDelta::from_secs(1)),
        create_stream_delay: TimeDelta::from_secs(1),
        connected_callback_delay: TimeDelta::from_secs(1),
        initialize_stream_delay: TimeDelta::from_secs(1),
        session_source: Some(SessionSource::kNew),
        advertised_alt_svc_state: AdvertisedAltSvcState::kQuicNotBroken,
        http_network_session_quic_enabled: true,
        resolution_details: Some(ResolutionDetails {
            source: ResolutionSource::kSecure,
            task_completion_delay: Some(TimeDelta::from_millis(123)),
            secure_dns_attempted: true,
            doh_details: Some(DohResolutionDetails {
                session_source: SessionSource::kNew,
                connection_info: wire::HttpConnectionInfoCoarse::kQUIC,
            }),
        }),
        ..LoadTimingInternalInfo::default()
    };
    let quic_details = QuicConnectionReuseDetails {
        establishment_reason: Some(QuicSessionEstablishmentReason::kSessionExistedButNotPreconnect),
        non_reuse_reason: Some(QuicSessionNonReuseReason::kNoSessionExisted_KeyMismatch_SocketTag),
    };
    original.quic_connection_reuse_details = Some(quic_details);
    original.session_creation_initiator = Some(MultiplexedSessionCreationInitiator::kPreconnect);

    let deserialized = LoadTimingInternalInfo::default();
    assert_ne!(deserialized, original);
    assert_eq!(LoadTimingInternalInfo::read(original.clone()), original);

    // kNoSessionExisted_KeyMismatch_MultipleFields.
    if let Some(details) = original.quic_connection_reuse_details.as_mut() {
        details.non_reuse_reason =
            Some(QuicSessionNonReuseReason::kNoSessionExisted_KeyMismatch_MultipleFields);
    }
    assert_eq!(LoadTimingInternalInfo::read(original.clone()), original);

    // kSessionExisted_MultipleReasons.
    if let Some(details) = original.quic_connection_reuse_details.as_mut() {
        details.non_reuse_reason = Some(QuicSessionNonReuseReason::kSessionExisted_MultipleReasons);
    }
    assert_eq!(LoadTimingInternalInfo::read(original.clone()), original);

    // In-flight establishment reasons.
    if let Some(details) = original.quic_connection_reuse_details.as_mut() {
        details.establishment_reason =
            Some(QuicSessionEstablishmentReason::kInflightSessionAndWasPreconnect);
    }
    assert_eq!(LoadTimingInternalInfo::read(original.clone()), original);

    if let Some(details) = original.quic_connection_reuse_details.as_mut() {
        details.establishment_reason =
            Some(QuicSessionEstablishmentReason::kInflightSessionButNotPreconnect);
    }
    assert_eq!(LoadTimingInternalInfo::read(original.clone()), original);
}
