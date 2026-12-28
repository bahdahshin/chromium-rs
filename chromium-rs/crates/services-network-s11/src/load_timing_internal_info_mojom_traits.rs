// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/load_timing_internal_info_mojom_traits.{h,cc}`.
//!
//! In C++ the `net::` types are separate from the `network::mojom::` types, and
//! the traits convert between them. Here most `net::` types are the mojom types
//! themselves: `net-base-s4` re-exports them from `chromium-mojom`. For those
//! types the conversions are the identity, and [`EnumTraits`] and
//! [`StructTraits`] give them the C++ names with default bodies.
//!
//! The `net::` enums `NextProto` (in `net-ssl-s1`) are different Rust types from
//! their mojom counterparts. For them the conversion is a real mapping,
//! [`next_proto_to_mojom`] and [`next_proto_from_mojom`].
//!
//! The C++ `Read` functions return false when a nested read fails. A Rust mojom
//! value is already typed, so no enum read can fail here, and each `read`
//! returns the value. Decoding and validation of the wire form are outside this
//! crate.
//!
//! The C++ getters of `StructTraits` are functions here, one per getter, which
//! return the field of the struct.

use chromium_base::time::TimeDelta;
use chromium_mojom::services::network::public::mojom::load_timing_internal_info as wire;
use net_base_s4::load_timing_internal_info::{
    AdvertisedAltSvcState, DohResolutionDetails, LoadTimingInternalInfo,
    MultiplexedSessionCreationInitiator, QuicConnectionReuseDetails,
    QuicSessionEstablishmentReason, QuicSessionNonReuseReason, ResolutionDetails, ResolutionSource,
    SessionSource,
};
use net_ssl_s1::next_proto::NextProto;

/// C++ `EnumTraits<network::mojom::X, net::X>`, for an enum whose `net::` type is
/// the mojom enum. Both directions are the identity.
pub trait EnumTraits: Copy + Sized {
    /// C++ `ToMojom`.
    fn to_mojom(self) -> Self {
        self
    }

    /// C++ `FromMojom`.
    fn from_mojom(input: Self) -> Self {
        input
    }
}

/// C++ `StructTraits<network::mojom::XDataView, net::X>::Read`, for a struct
/// whose `net::` type is the mojom struct. The value is returned as it is.
pub trait StructTraits: Sized {
    /// C++ `Read`: the mojom value is already a typed Rust value.
    fn read(data: Self) -> Self {
        data
    }
}

impl EnumTraits for SessionSource {}
impl EnumTraits for AdvertisedAltSvcState {}
impl EnumTraits for ResolutionSource {}
impl EnumTraits for QuicSessionEstablishmentReason {}
impl EnumTraits for QuicSessionNonReuseReason {}
impl EnumTraits for wire::HttpConnectionInfoCoarse {}
impl EnumTraits for MultiplexedSessionCreationInitiator {}

impl StructTraits for QuicConnectionReuseDetails {}
impl StructTraits for DohResolutionDetails {}
impl StructTraits for ResolutionDetails {}
impl StructTraits for LoadTimingInternalInfo {}

/// C++ `EnumTraits<network::mojom::NextProto, net::NextProto>::ToMojom`.
pub fn next_proto_to_mojom(next_proto: NextProto) -> wire::NextProto {
    match next_proto {
        NextProto::ProtoUnknown => wire::NextProto::kProtoUnknown,
        NextProto::ProtoHTTP11 => wire::NextProto::kProtoHTTP11,
        NextProto::ProtoHTTP2 => wire::NextProto::kProtoHTTP2,
        NextProto::ProtoQUIC => wire::NextProto::kProtoQUIC,
    }
}

/// C++ `EnumTraits<network::mojom::NextProto, net::NextProto>::FromMojom`.
pub fn next_proto_from_mojom(input: wire::NextProto) -> NextProto {
    match input {
        wire::NextProto::kProtoUnknown => NextProto::ProtoUnknown,
        wire::NextProto::kProtoHTTP11 => NextProto::ProtoHTTP11,
        wire::NextProto::kProtoHTTP2 => NextProto::ProtoHTTP2,
        wire::NextProto::kProtoQUIC => NextProto::ProtoQUIC,
    }
}

/// C++ `StructTraits<QuicConnectionReuseDetailsDataView, ...>::establishment_reason`.
pub fn establishment_reason(
    details: &QuicConnectionReuseDetails,
) -> Option<QuicSessionEstablishmentReason> {
    details.establishment_reason
}

/// C++ `StructTraits<QuicConnectionReuseDetailsDataView, ...>::non_reuse_reason`.
pub fn non_reuse_reason(details: &QuicConnectionReuseDetails) -> Option<QuicSessionNonReuseReason> {
    details.non_reuse_reason
}

/// C++ `StructTraits<DohResolutionDetailsDataView, ...>::session_source`.
pub fn session_source_of_doh(details: &DohResolutionDetails) -> SessionSource {
    details.session_source
}

/// C++ `StructTraits<DohResolutionDetailsDataView, ...>::connection_info`.
pub fn connection_info(details: &DohResolutionDetails) -> wire::HttpConnectionInfoCoarse {
    details.connection_info
}

/// C++ `StructTraits<ResolutionDetailsDataView, ...>::source`.
pub fn source(details: &ResolutionDetails) -> ResolutionSource {
    details.source
}

/// C++ `StructTraits<ResolutionDetailsDataView, ...>::task_completion_delay`.
pub fn task_completion_delay(details: &ResolutionDetails) -> Option<TimeDelta> {
    details.task_completion_delay
}

/// C++ `StructTraits<ResolutionDetailsDataView, ...>::secure_dns_attempted`.
pub fn secure_dns_attempted(details: &ResolutionDetails) -> bool {
    details.secure_dns_attempted
}

/// C++ `StructTraits<ResolutionDetailsDataView, ...>::doh_details`.
pub fn doh_details(details: &ResolutionDetails) -> &Option<DohResolutionDetails> {
    &details.doh_details
}

/// C++ `StructTraits<LoadTimingInternalInfoDataView, ...>::max_stream_limit_pending_delay`.
pub fn max_stream_limit_pending_delay(info: &LoadTimingInternalInfo) -> Option<TimeDelta> {
    info.max_stream_limit_pending_delay
}

/// C++ `StructTraits<LoadTimingInternalInfoDataView, ...>::create_stream_delay`.
pub fn create_stream_delay(info: &LoadTimingInternalInfo) -> TimeDelta {
    info.create_stream_delay
}

/// C++ `StructTraits<LoadTimingInternalInfoDataView, ...>::connected_callback_delay`.
pub fn connected_callback_delay(info: &LoadTimingInternalInfo) -> TimeDelta {
    info.connected_callback_delay
}

/// C++ `StructTraits<LoadTimingInternalInfoDataView, ...>::accept_ch_frame_received`.
pub fn accept_ch_frame_received(info: &LoadTimingInternalInfo) -> bool {
    info.accept_ch_frame_received
}

/// C++ `StructTraits<LoadTimingInternalInfoDataView, ...>::initialize_stream_delay`.
pub fn initialize_stream_delay(info: &LoadTimingInternalInfo) -> TimeDelta {
    info.initialize_stream_delay
}

/// C++ `StructTraits<LoadTimingInternalInfoDataView, ...>::session_source`.
pub fn session_source(info: &LoadTimingInternalInfo) -> Option<SessionSource> {
    info.session_source
}

/// C++ `StructTraits<LoadTimingInternalInfoDataView, ...>::advertised_alt_svc_state`.
pub fn advertised_alt_svc_state(info: &LoadTimingInternalInfo) -> AdvertisedAltSvcState {
    info.advertised_alt_svc_state
}

/// C++ `StructTraits<LoadTimingInternalInfoDataView, ...>::http_network_session_quic_enabled`.
pub fn http_network_session_quic_enabled(info: &LoadTimingInternalInfo) -> bool {
    info.http_network_session_quic_enabled
}

/// C++ `StructTraits<LoadTimingInternalInfoDataView, ...>::resolution_details`.
pub fn resolution_details(info: &LoadTimingInternalInfo) -> &Option<ResolutionDetails> {
    &info.resolution_details
}

/// C++ `StructTraits<LoadTimingInternalInfoDataView, ...>::quic_connection_reuse_details`.
pub fn quic_connection_reuse_details(
    info: &LoadTimingInternalInfo,
) -> &Option<QuicConnectionReuseDetails> {
    &info.quic_connection_reuse_details
}

/// C++ `StructTraits<LoadTimingInternalInfoDataView, ...>::session_creation_initiator`.
pub fn session_creation_initiator(
    info: &LoadTimingInternalInfo,
) -> Option<MultiplexedSessionCreationInitiator> {
    info.session_creation_initiator
}

#[cfg(test)]
mod tests;
