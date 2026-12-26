// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `tracing::PrivacyFilteringCheck`: removes the trace fields that are not on the
//! allow list, and counts what a trace contains.
//!
//! The C++ code reads the protobuf with perfetto's `ProtoDecoder`. No crate has
//! that decoder, so [`ProtoDecoder`] here reads the same wire format: it returns
//! the fields in order and stops at the first field it cannot read.
//!
//! Known differences from the C++:
//! - A field with a wire type that carries no bytes (varint, fixed32, fixed64)
//!   has an empty payload. A field that the allow list says is a message is then
//!   written with no payload.
//! - Group fields (wire types 3 and 4) and field number 0 end the reading, as an
//!   unreadable field does.
//! - A top-level field of the trace other than field 1 is a C++ `CHECK`, which
//!   stops the process. Here the functions return
//!   [`PrivacyFilterError::UnexpectedTraceField`]. [`remove_blocked_fields`] then
//!   clears the buffer, so that nothing unfiltered is kept.
//!
//! [`remove_blocked_fields`]: PrivacyFilteringCheck::remove_blocked_fields

use crate::privacy_filtered_fields::{MessageInfo, TRACE_PACKET};

/// The field of `Trace` that holds each `TracePacket`.
const TRACE_PACKET_FIELD_ID: u32 = 1;

/// Fields of `TracePacket`, `TrackEvent`, `TrackDescriptor` and the other messages
/// that the checks read.
const TRACK_EVENT_FIELD_ID: u32 = 11;
const TRACK_DESCRIPTOR_FIELD_ID: u32 = 60;
const INTERNED_DATA_FIELD_ID: u32 = 12;
const TRACK_DESCRIPTOR_PROCESS_FIELD_ID: u32 = 3;
const TRACK_DESCRIPTOR_THREAD_FIELD_ID: u32 = 4;
const INTERNED_DATA_EVENT_CATEGORIES_FIELD_ID: u32 = 1;
const INTERNED_DATA_EVENT_NAMES_FIELD_ID: u32 = 2;
const INTERNED_DATA_SOURCE_LOCATIONS_FIELD_ID: u32 = 4;
const INTERNED_DATA_LOG_MESSAGE_BODY_FIELD_ID: u32 = 20;

/// Wire types of protobuf.
const WIRE_VARINT: u8 = 0;
const WIRE_FIXED64: u8 = 1;
const WIRE_LENGTH_DELIMITED: u8 = 2;
const WIRE_FIXED32: u8 = 5;

/// Errors of [`PrivacyFilteringCheck`]. The C++ code stops the process instead.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrivacyFilterError {
    /// A top-level field of the trace is not the packet field (C++ `CHECK_EQ`).
    UnexpectedTraceField(u32),
}

/// `PrivacyFilteringCheck::TraceStats`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TraceStats {
    pub track_event: usize,
    pub process_desc: usize,
    pub thread_desc: usize,

    pub has_interned_names: bool,
    pub has_interned_categories: bool,
    pub has_interned_source_locations: bool,
    pub has_interned_log_messages: bool,
}

/// `tracing::PrivacyFilteringCheck`.
#[derive(Debug, Default)]
pub struct PrivacyFilteringCheck {
    stats: TraceStats,
}

impl PrivacyFilteringCheck {
    /// `PrivacyFilteringCheck::PrivacyFilteringCheck`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `PrivacyFilteringCheck::RemoveBlockedFields`: replaces the serialized trace
    /// with the same trace, without the fields that are not allowed. If the trace
    /// cannot be filtered, the buffer is cleared and the error is returned.
    pub fn remove_blocked_fields(
        serialized_trace_proto: &mut Vec<u8>,
    ) -> Result<(), PrivacyFilterError> {
        let mut output = Vec::new();
        match filter_proto(serialized_trace_proto, &mut output) {
            Ok(_) => {
                *serialized_trace_proto = output;
                Ok(())
            }
            Err(error) => {
                serialized_trace_proto.clear();
                Err(error)
            }
        }
    }

    /// `PrivacyFilteringCheck::CheckProtoForUnexpectedFields`. Counts the tracks,
    /// descriptors and interned data of the trace, and checks that no field is
    /// blocked (a `DCHECK` in C++).
    pub fn check_proto_for_unexpected_fields(
        &mut self,
        serialized_trace_proto: &[u8],
    ) -> Result<(), PrivacyFilterError> {
        let mut output = Vec::new();
        let has_blocked_fields = filter_proto(serialized_trace_proto, &mut output)?;
        debug_assert!(!has_blocked_fields);

        for packet in trace_packets(serialized_trace_proto) {
            if has_field(packet, TRACK_EVENT_FIELD_ID) {
                self.stats.track_event += 1;
            } else if has_field(packet, TRACK_DESCRIPTOR_FIELD_ID) {
                let descriptor = last_field(packet, TRACK_DESCRIPTOR_FIELD_ID).unwrap_or_default();
                if has_field(descriptor, TRACK_DESCRIPTOR_PROCESS_FIELD_ID) {
                    self.stats.process_desc += 1;
                } else if has_field(descriptor, TRACK_DESCRIPTOR_THREAD_FIELD_ID) {
                    self.stats.thread_desc += 1;
                }
            }
            if has_field(packet, INTERNED_DATA_FIELD_ID) {
                let interned = last_field(packet, INTERNED_DATA_FIELD_ID).unwrap_or_default();
                self.stats.has_interned_names |=
                    has_field(interned, INTERNED_DATA_EVENT_NAMES_FIELD_ID);
                self.stats.has_interned_categories |=
                    has_field(interned, INTERNED_DATA_EVENT_CATEGORIES_FIELD_ID);
                self.stats.has_interned_source_locations |=
                    has_field(interned, INTERNED_DATA_SOURCE_LOCATIONS_FIELD_ID);
                self.stats.has_interned_log_messages |=
                    has_field(interned, INTERNED_DATA_LOG_MESSAGE_BODY_FIELD_ID);
            }
        }
        Ok(())
    }

    /// `PrivacyFilteringCheck::stats`.
    pub fn stats(&self) -> &TraceStats {
        &self.stats
    }
}

/// `FindIndexOfValue`: the position of `value` in the list of accepted IDs.
fn find_index_of_value(accepted_field_ids: &[i32], value: u32) -> Option<usize> {
    // `static_cast<int>(value)` wraps, as `as` does.
    accepted_field_ids
        .iter()
        .position(|&accepted| accepted == value as i32)
}

/// `LogDisallowedField`, which is only compiled with DCHECKs on. The C++ code
/// writes the message to the log at VLOG(1). Logging is left out here, so this
/// only builds the message.
#[cfg(debug_assertions)]
fn log_disallowed_field(parent_ids: &[u32], field_id: u32) -> String {
    let mut message = String::from("Skipping field in Trace proto. IDs from root to child");
    for id in parent_ids {
        message.push_str(&format!(" : {id}"));
    }
    message.push_str(&format!(" : {field_id}"));
    message
}

/// `FilterProtoRecursively`: appends the allowed fields of one message to
/// `output`, each nested message filtered in turn. The message gets its own
/// tag and length in front. Returns whether a field was blocked.
fn filter_proto_recursively(
    root: &MessageInfo,
    proto: &[u8],
    parent_ids: &mut Vec<u32>,
    output: &mut Vec<u8>,
) -> bool {
    let mut has_blocked_fields = false;
    let out_msg_start_offset = output.len();

    let mut decoder = ProtoDecoder::new(proto);
    while let Some(field) = decoder.read_field() {
        // If the field is not in the accepted list, it is skipped.
        let Some(index) = find_index_of_value(root.accepted_field_ids, field.id) else {
            #[cfg(debug_assertions)]
            let _message = log_disallowed_field(parent_ids, field.id);
            has_blocked_fields = true;
            continue;
        };

        // An accepted field is either a plain value, which is copied with its
        // tag, or a message that is filtered in turn. Packed fields are plain values.
        match root
            .sub_messages
            .and_then(|subs| subs.get(index))
            .copied()
            .flatten()
        {
            None => output.extend_from_slice(field.span),
            Some(sub_message) => {
                parent_ids.push(field.id);
                has_blocked_fields |=
                    filter_proto_recursively(sub_message, field.data, parent_ids, output);
                parent_ids.pop();
            }
        }
    }

    let payload_size = (output.len() - out_msg_start_offset) as u32;
    // The format is <field id><payload size><message data>. The payload was
    // written at the end of `output`, so the preamble goes in front of it.
    let parent_id = parent_ids.last().copied().unwrap_or_default();
    let field_id = (parent_id << 3) | u32::from(WIRE_LENGTH_DELIMITED);
    let mut preamble = Vec::new();
    write_varint(u64::from(field_id), &mut preamble);
    write_varint(u64::from(payload_size), &mut preamble);
    let payload = output.split_off(out_msg_start_offset);
    output.extend_from_slice(&preamble);
    output.extend_from_slice(&payload);

    has_blocked_fields
}

/// `FilterProto`: filters every packet of the trace. Returns whether a field was
/// blocked.
fn filter_proto(
    serialized_trace_proto: &[u8],
    output: &mut Vec<u8>,
) -> Result<bool, PrivacyFilterError> {
    // Trace::Decoder and TracePacket::Decoder are not used here, because they
    // zero a table for every field ID, and TracePacket has IDs in the thousands.
    let mut trace = ProtoDecoder::new(serialized_trace_proto);
    output.reserve(serialized_trace_proto.len());
    let mut parent_ids = Vec::with_capacity(20);
    parent_ids.push(TRACE_PACKET_FIELD_ID);

    let mut has_blocked_fields = false;
    while let Some(field) = trace.read_field() {
        if field.id != TRACE_PACKET_FIELD_ID {
            return Err(PrivacyFilterError::UnexpectedTraceField(field.id));
        }
        has_blocked_fields |=
            filter_proto_recursively(&TRACE_PACKET, field.data, &mut parent_ids, output);
    }
    Ok(has_blocked_fields)
}

/// The payloads of the packets of a trace, in order.
fn trace_packets(serialized_trace_proto: &[u8]) -> Vec<&[u8]> {
    ProtoDecoder::new(serialized_trace_proto)
        .filter(|field| field.id == TRACE_PACKET_FIELD_ID)
        .map(|field| field.data)
        .collect()
}

/// Whether a message has the field, the last occurrence counting.
fn has_field(message: &[u8], id: u32) -> bool {
    ProtoDecoder::new(message).any(|field| field.id == id)
}

/// The payload of the last occurrence of a field, as protozero keeps it.
fn last_field(message: &[u8], id: u32) -> Option<&[u8]> {
    ProtoDecoder::new(message)
        .filter(|field| field.id == id)
        .last()
        .map(|field| field.data)
}

/// One field read by [`ProtoDecoder`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Field<'a> {
    id: u32,
    /// The payload. Empty for fields with a wire type that has no bytes.
    data: &'a [u8],
    /// The whole field: the tag, the length if any, and the payload.
    span: &'a [u8],
}

/// Reads the fields of a serialized message, in order, until one cannot be read.
#[derive(Debug, Clone)]
struct ProtoDecoder<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> ProtoDecoder<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    /// Returns the next field, or `None` at the end or at a field that cannot be
    /// read. Then nothing more is read.
    fn read_field(&mut self) -> Option<Field<'a>> {
        let start = self.pos;
        let rest = self.data.get(start..)?;
        let (tag, len) = read_varint(rest)?;
        let id = u32::try_from(tag >> 3).ok()?;
        if id == 0 {
            return None;
        }
        let wire_type = (tag & 7) as u8;
        let (data, consumed) = match wire_type {
            WIRE_VARINT => {
                let (_, varint_len) = read_varint(rest.get(len..)?)?;
                (&rest[..0], len.checked_add(varint_len)?)
            }
            WIRE_FIXED64 => (&rest[..0], take_end(rest, len, 8)?),
            WIRE_LENGTH_DELIMITED => {
                let (payload_len, varint_len) = read_varint(rest.get(len..)?)?;
                let payload_start = len.checked_add(varint_len)?;
                let payload_end =
                    take_end(rest, payload_start, usize::try_from(payload_len).ok()?)?;
                (rest.get(payload_start..payload_end)?, payload_end)
            }
            WIRE_FIXED32 => (&rest[..0], take_end(rest, len, 4)?),
            _ => return None,
        };
        self.pos = start.checked_add(consumed)?;
        let span = self.data.get(start..self.pos)?;
        Some(Field { id, data, span })
    }
}

impl<'a> Iterator for ProtoDecoder<'a> {
    type Item = Field<'a>;

    fn next(&mut self) -> Option<Field<'a>> {
        self.read_field()
    }
}

/// The end of `count` bytes that start at `start`, if they are all there.
fn take_end(data: &[u8], start: usize, count: usize) -> Option<usize> {
    let end = start.checked_add(count)?;
    (end <= data.len()).then_some(end)
}

/// Reads a varint of at most 10 bytes. Returns the value and the bytes used.
fn read_varint(data: &[u8]) -> Option<(u64, usize)> {
    let mut value: u64 = 0;
    for (index, byte) in data.iter().take(10).enumerate() {
        value |= u64::from(byte & 0x7f) << (7 * index);
        if byte & 0x80 == 0 {
            return Some((value, index + 1));
        }
    }
    None
}

/// Appends a varint.
fn write_varint(mut value: u64, out: &mut Vec<u8>) {
    loop {
        let byte = (value & 0x7f) as u8;
        value >>= 7;
        if value == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Field numbers of the trace proto, as in the allow list.
    const PACKET_TIMESTAMP: u32 = 8;
    const PACKET_TRACK_EVENT: u32 = 11;
    const PACKET_TRACE_PACKET_DEFAULTS: u32 = 59;
    /// `TracePacketDefaults.timestamp_clock_id`, which the allow list keeps.
    const DEFAULTS_TIMESTAMP_CLOCK_ID: u32 = 58;
    /// A field that is not on the allow list of `TracePacket`.
    const PACKET_FOR_TESTING: u32 = 1000;
    const EVENT_NAME_IID: u32 = 10;
    const EVENT_CATEGORY_IIDS: u32 = 3;
    const EVENT_DEBUG_ANNOTATIONS: u32 = 4;
    const EVENT_TRACK_UUID: u32 = 11;
    const EVENT_FLOW_IDS: u32 = 36;
    const EVENT_LOG_MESSAGE: u32 = 21;
    const EVENT_CHROME_HISTOGRAM_SAMPLE: u32 = 28;
    const EVENT_LEGACY_EVENT: u32 = 6;
    const HISTOGRAM_NAME_HASH: u32 = 1;
    const HISTOGRAM_NAME: u32 = 2;
    const HISTOGRAM_SAMPLE: u32 = 3;
    const TRACE_PACKET: u32 = 1;

    fn varint_field(id: u32, value: u64) -> Vec<u8> {
        let mut out = Vec::new();
        write_varint(u64::from((id << 3) | u32::from(WIRE_VARINT)), &mut out);
        write_varint(value, &mut out);
        out
    }

    fn bytes_field(id: u32, payload: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        write_varint(u64::from((id << 3) | 2), &mut out);
        write_varint(payload.len() as u64, &mut out);
        out.extend_from_slice(payload);
        out
    }

    fn concat(parts: &[Vec<u8>]) -> Vec<u8> {
        parts.concat()
    }

    /// Builds a trace with the given packets.
    fn trace(packets: &[Vec<u8>]) -> Vec<u8> {
        let fields: Vec<Vec<u8>> = packets
            .iter()
            .map(|packet| bytes_field(TRACE_PACKET, packet))
            .collect();
        concat(&fields)
    }

    fn filtered(serialized: Vec<u8>) -> Vec<u8> {
        let mut serialized = serialized;
        assert_eq!(
            PrivacyFilteringCheck::remove_blocked_fields(&mut serialized),
            Ok(())
        );
        serialized
    }

    /// The payloads of the packets of a trace.
    fn packets_of(serialized: &[u8]) -> Vec<&[u8]> {
        trace_packets(serialized)
    }

    fn packet_count(serialized: &[u8]) -> usize {
        packets_of(serialized).len()
    }

    fn first_packet_field(serialized: &[u8], id: u32) -> Option<&[u8]> {
        packets_of(serialized)
            .first()
            .and_then(|packet| last_field(packet, id))
    }

    fn varint_value(data: &[u8]) -> u64 {
        read_varint(data)
            .map(|(value, _)| value)
            .unwrap_or_default()
    }

    fn fill_disallowed_test_field(packet: &mut Vec<u8>) {
        packet.extend(varint_field(PACKET_FOR_TESTING, 10));
    }

    #[test]
    fn empty_trace() {
        let filtered = filtered(Vec::new());
        assert_eq!(packet_count(&filtered), 0);
    }

    #[test]
    fn safe_toplevel_field() {
        let serialized = filtered(trace(&[varint_field(PACKET_TIMESTAMP, 10)]));
        assert_eq!(packet_count(&serialized), 1);
        let packet = packets_of(&serialized).first().copied().unwrap_or_default();
        assert_eq!(first_field_value(packet, PACKET_TIMESTAMP), Some(10));
    }

    /// The varint at the start of a field span, skipping its tag.
    fn varint_value_of_span(span: &[u8]) -> u64 {
        let (_, tag_len) = read_varint(span).unwrap_or_default();
        varint_value(span.get(tag_len..).unwrap_or_default())
    }

    #[test]
    fn safe_toplevel_message_field() {
        let track_event = varint_field(EVENT_TRACK_UUID, 11);
        let serialized = filtered(trace(&[bytes_field(PACKET_TRACK_EVENT, &track_event)]));
        assert_eq!(packet_count(&serialized), 1);
        let event = first_packet_field(&serialized, PACKET_TRACK_EVENT).unwrap_or_default();
        assert_eq!(first_field_value(event, EVENT_TRACK_UUID), Some(11));
    }

    /// The value of the first varint field with this id.
    fn first_field_value(message: &[u8], id: u32) -> Option<u64> {
        ProtoDecoder::new(message)
            .find(|field| field.id == id)
            .map(|field| varint_value_of_span(field.span))
    }

    #[test]
    fn repeated_fields() {
        let mut event = Vec::new();
        event.extend(bytes_field(
            EVENT_DEBUG_ANNOTATIONS,
            &varint_field(HISTOGRAM_SAMPLE, 5),
        ));
        event.extend(bytes_field(
            EVENT_DEBUG_ANNOTATIONS,
            &varint_field(HISTOGRAM_SAMPLE, 2),
        ));
        event.extend(bytes_field(
            EVENT_DEBUG_ANNOTATIONS,
            &varint_field(HISTOGRAM_SAMPLE, 8),
        ));
        event.extend(varint_field(EVENT_FLOW_IDS, 3));
        event.extend(varint_field(EVENT_FLOW_IDS, 6));
        event.extend(varint_field(EVENT_FLOW_IDS, 9));
        let serialized = filtered(trace(&[bytes_field(PACKET_TRACK_EVENT, &event)]));

        assert_eq!(packet_count(&serialized), 1);
        let event = first_packet_field(&serialized, PACKET_TRACK_EVENT).unwrap_or_default();
        let flow_ids: Vec<u64> = ProtoDecoder::new(event)
            .filter(|field| field.id == EVENT_FLOW_IDS)
            .map(|field| varint_value_of_span(field.span))
            .collect();
        assert_eq!(flow_ids, vec![3, 6, 9]);
        assert!(!has_field(event, EVENT_DEBUG_ANNOTATIONS));
    }

    #[test]
    fn unsafe_toplevel_field() {
        let mut packet = Vec::new();
        fill_disallowed_test_field(&mut packet);
        let serialized = filtered(trace(&[packet]));
        assert_eq!(packet_count(&serialized), 1);
    }

    #[test]
    fn safe_message_with_only_unsafe_fields() {
        let mut event = Vec::new();
        event.extend(bytes_field(EVENT_LEGACY_EVENT, &[]));
        event.extend(bytes_field(EVENT_DEBUG_ANNOTATIONS, &varint_field(2, 10)));
        event.extend(bytes_field(EVENT_LOG_MESSAGE, &varint_field(1, 1)));
        let serialized = filtered(trace(&[bytes_field(PACKET_TRACK_EVENT, &event)]));
        assert_eq!(packet_count(&serialized), 1);
    }

    #[test]
    fn safe_and_unsafe_fields() {
        let mut packet = Vec::new();
        fill_disallowed_test_field(&mut packet);
        packet.extend(bytes_field(
            PACKET_TRACE_PACKET_DEFAULTS,
            &varint_field(DEFAULTS_TIMESTAMP_CLOCK_ID, 11),
        ));
        let serialized = filtered(trace(&[packet]));
        assert_eq!(packet_count(&serialized), 1);
        let packet = packets_of(&serialized).first().copied().unwrap_or_default();
        assert!(!has_field(packet, PACKET_FOR_TESTING));
        let defaults = last_field(packet, PACKET_TRACE_PACKET_DEFAULTS).unwrap_or_default();
        assert_eq!(first_field_value(defaults, 58), Some(11));
    }

    #[test]
    fn safe_and_unsafe_packets() {
        let mut first = Vec::new();
        fill_disallowed_test_field(&mut first);
        let second = bytes_field(
            PACKET_TRACE_PACKET_DEFAULTS,
            &varint_field(DEFAULTS_TIMESTAMP_CLOCK_ID, 11),
        );
        let serialized = filtered(trace(&[first, second]));
        assert_eq!(packet_count(&serialized), 2);
        let packets = packets_of(&serialized);
        let second = packets.get(1).copied().unwrap_or_default();
        assert!(!has_field(second, PACKET_FOR_TESTING));
        let defaults = last_field(second, PACKET_TRACE_PACKET_DEFAULTS).unwrap_or_default();
        assert_eq!(first_field_value(defaults, 58), Some(11));
    }

    #[test]
    fn nested_safe_and_unsafe_fields() {
        let mut packet = Vec::new();
        fill_disallowed_test_field(&mut packet);
        packet.extend(varint_field(PACKET_TIMESTAMP, 50));

        let mut histogram = Vec::new();
        histogram.extend(varint_field(HISTOGRAM_NAME_HASH, 4));
        histogram.extend(bytes_field(HISTOGRAM_NAME, b"hist"));
        histogram.extend(varint_field(HISTOGRAM_SAMPLE, 5));

        let mut event = Vec::new();
        event.extend(varint_field(EVENT_TRACK_UUID, 11));
        event.extend(bytes_field(EVENT_LOG_MESSAGE, &varint_field(10, 10)));
        event.extend(varint_field(EVENT_NAME_IID, 1));
        event.extend(varint_field(EVENT_CATEGORY_IIDS, 2));
        event.extend(bytes_field(EVENT_CHROME_HISTOGRAM_SAMPLE, &histogram));
        event.extend(varint_field(EVENT_FLOW_IDS, 3));
        event.extend(bytes_field(EVENT_DEBUG_ANNOTATIONS, &varint_field(2, 2)));
        event.extend(varint_field(EVENT_FLOW_IDS, 6));
        event.extend(bytes_field(EVENT_DEBUG_ANNOTATIONS, &varint_field(2, 5)));
        event.extend(varint_field(EVENT_FLOW_IDS, 9));
        event.extend(bytes_field(EVENT_DEBUG_ANNOTATIONS, &varint_field(2, 8)));
        packet.extend(bytes_field(PACKET_TRACK_EVENT, &event));

        let serialized = filtered(trace(&[packet]));
        assert_eq!(packet_count(&serialized), 1);
        let packet = packets_of(&serialized).first().copied().unwrap_or_default();
        assert!(!has_field(packet, PACKET_FOR_TESTING));
        assert_eq!(first_field_value(packet, PACKET_TIMESTAMP), Some(50));

        let event = last_field(packet, PACKET_TRACK_EVENT).unwrap_or_default();
        assert_eq!(first_field_value(event, EVENT_TRACK_UUID), Some(11));
        assert!(!has_field(event, EVENT_LOG_MESSAGE));
        assert_eq!(first_field_value(event, EVENT_NAME_IID), Some(1));
        let categories: Vec<u64> = ProtoDecoder::new(event)
            .filter(|field| field.id == EVENT_CATEGORY_IIDS)
            .map(|field| varint_value_of_span(field.span))
            .collect();
        assert_eq!(categories, vec![2]);
        assert!(!has_field(event, EVENT_DEBUG_ANNOTATIONS));
        let flow_ids: Vec<u64> = ProtoDecoder::new(event)
            .filter(|field| field.id == EVENT_FLOW_IDS)
            .map(|field| varint_value_of_span(field.span))
            .collect();
        assert_eq!(flow_ids, vec![3, 6, 9]);

        let histogram = last_field(event, EVENT_CHROME_HISTOGRAM_SAMPLE).unwrap_or_default();
        assert_eq!(first_field_value(histogram, HISTOGRAM_NAME_HASH), Some(4));
        assert!(!has_field(histogram, HISTOGRAM_NAME));
        assert_eq!(first_field_value(histogram, HISTOGRAM_SAMPLE), Some(5));
    }

    #[test]
    fn unexpected_trace_field_is_an_error() {
        let mut serialized = varint_field(2, 1);
        assert_eq!(
            PrivacyFilteringCheck::remove_blocked_fields(&mut serialized),
            Err(PrivacyFilterError::UnexpectedTraceField(2))
        );
        assert!(serialized.is_empty());
    }

    #[test]
    fn check_counts_tracks_and_descriptors() {
        let mut check = PrivacyFilteringCheck::new();
        let process = bytes_field(TRACK_DESCRIPTOR_PROCESS_FIELD_ID, &[]);
        let thread = bytes_field(TRACK_DESCRIPTOR_THREAD_FIELD_ID, &[]);
        let interned = concat(&[bytes_field(INTERNED_DATA_EVENT_NAMES_FIELD_ID, &[])]);
        let serialized = trace(&[
            bytes_field(PACKET_TRACK_EVENT, &[]),
            bytes_field(TRACK_DESCRIPTOR_FIELD_ID, &process),
            bytes_field(TRACK_DESCRIPTOR_FIELD_ID, &thread),
            bytes_field(INTERNED_DATA_FIELD_ID, &interned),
        ]);
        assert_eq!(check.check_proto_for_unexpected_fields(&serialized), Ok(()));
        assert_eq!(check.stats().track_event, 1);
        assert_eq!(check.stats().process_desc, 1);
        assert_eq!(check.stats().thread_desc, 1);
        assert!(check.stats().has_interned_names);
        assert!(!check.stats().has_interned_categories);
    }

    #[test]
    fn proto_decoder_stops_at_unreadable_field() {
        // A length that runs past the end ends the reading.
        let data = [0x0a, 0x05, 0x01];
        assert_eq!(ProtoDecoder::new(&data).count(), 0);
        // Field 0 and the group wire types are not read.
        assert_eq!(ProtoDecoder::new(&[0x00]).count(), 0);
        assert_eq!(ProtoDecoder::new(&[0x0b]).count(), 0);
    }
}
