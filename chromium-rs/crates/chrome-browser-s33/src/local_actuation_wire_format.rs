// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/browser_actuator/local_actuation/local_actuation_wire_format.{h,cc}`.
//!
//! A local actuation message is a Mach message: a `mach_msg_header_t`, then a
//! 12-byte wire header of native-endian `u32` fields (protocol version, length of
//! the Info.plist, length of the payload), the Info.plist and the payload. The
//! sender rounds the message up to a multiple of `sizeof(natural_t)`.
//!
//! The Mach header is six 32-bit fields: `msgh_bits`, `msgh_size`,
//! `msgh_remote_port`, `msgh_local_port`, `msgh_voucher_port` and `msgh_id`.
//! Its size (24 bytes) and `round_msg` (rounding to a multiple of the 4-byte
//! `natural_t`) are written out here. They are not compared with the Mach
//! headers, which are not in the source tree.
//!
//! The C++ `base::BufferIterator` and `base::HeapArray` are plain slices and
//! `Vec<u8>` here. The C++ `LOG(ERROR)` messages are not ported.

/// `kLocalActuationRequestMsgId`: "lact".
pub const LOCAL_ACTUATION_REQUEST_MSG_ID: i32 = 0x6C61_6374;
/// `kLocalActuationReplyMsgId`: "LACT".
pub const LOCAL_ACTUATION_REPLY_MSG_ID: i32 = 0x4C41_4354;
/// `kLocalActuationProtocolVersion`.
pub const LOCAL_ACTUATION_PROTOCOL_VERSION: u32 = 1;
/// `sizeof(LocalActuationWireHeader)`.
pub const LOCAL_ACTUATION_WIRE_HEADER_SIZE: usize = 12;
/// `sizeof(mach_msg_header_t)`: six 32-bit fields.
pub const MACH_MSG_HEADER_SIZE: usize = 24;
/// `sizeof(natural_t)`.
pub const NATURAL_T_SIZE: usize = 4;
/// `kLocalActuationMinMessageSize`.
pub const LOCAL_ACTUATION_MIN_MESSAGE_SIZE: usize =
    MACH_MSG_HEADER_SIZE + LOCAL_ACTUATION_WIRE_HEADER_SIZE;
/// `kLocalActuationMaxMessageSize`.
pub const LOCAL_ACTUATION_MAX_MESSAGE_SIZE: usize = 64 * 1024;
/// `kLocalActuationMaxInfoPlistSize`.
pub const LOCAL_ACTUATION_MAX_INFO_PLIST_SIZE: usize = 32 * 1024;

/// `round_msg`: rounds `size` up to a multiple of `sizeof(natural_t)`.
pub fn round_msg(size: usize) -> usize {
    size.div_ceil(NATURAL_T_SIZE) * NATURAL_T_SIZE
}

/// `LocalActuationWireHeader`. The fields are stored in native byte order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocalActuationWireHeader {
    pub protocol_version: u32,
    pub info_plist_len: u32,
    pub payload_len: u32,
}

impl LocalActuationWireHeader {
    fn to_bytes(self) -> [u8; LOCAL_ACTUATION_WIRE_HEADER_SIZE] {
        let mut bytes = [0_u8; LOCAL_ACTUATION_WIRE_HEADER_SIZE];
        bytes[0..4].copy_from_slice(&self.protocol_version.to_ne_bytes());
        bytes[4..8].copy_from_slice(&self.info_plist_len.to_ne_bytes());
        bytes[8..12].copy_from_slice(&self.payload_len.to_ne_bytes());
        bytes
    }

    /// Copies the header from the start of `bytes`, if there are enough bytes.
    fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let bytes = bytes.get(..LOCAL_ACTUATION_WIRE_HEADER_SIZE)?;
        let field =
            |offset: usize| -> Option<[u8; 4]> { bytes.get(offset..offset + 4)?.try_into().ok() };
        Some(Self {
            protocol_version: u32::from_ne_bytes(field(0)?),
            info_plist_len: u32::from_ne_bytes(field(4)?),
            payload_len: u32::from_ne_bytes(field(8)?),
        })
    }
}

/// The Info.plist and the payload of a message, which borrow the body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParsedLocalActuationMessage<'a> {
    pub info_plist: &'a [u8],
    pub payload: &'a [u8],
}

/// `ParseLocalActuationWireBody`: parses the body of a message, which is the
/// message after its Mach header. `None` if it is not valid.
pub fn parse_local_actuation_wire_body(body: &[u8]) -> Option<ParsedLocalActuationMessage<'_>> {
    let header = LocalActuationWireHeader::from_bytes(body)?;
    if header.protocol_version != LOCAL_ACTUATION_PROTOCOL_VERSION {
        return None;
    }
    let info_plist_len = header.info_plist_len as usize;
    let payload_len = header.payload_len as usize;
    if header.info_plist_len == 0 || info_plist_len > LOCAL_ACTUATION_MAX_INFO_PLIST_SIZE {
        return None;
    }
    // The lengths come from the message. Their sum must not overflow.
    let content_size = info_plist_len.checked_add(payload_len)?;
    // The sender rounds the size up, so up to `sizeof(natural_t)` - 1 pad bytes
    // may follow the payload.
    let remaining = body.len() - LOCAL_ACTUATION_WIRE_HEADER_SIZE;
    if content_size > remaining || remaining - content_size >= NATURAL_T_SIZE {
        return None;
    }
    let content = &body[LOCAL_ACTUATION_WIRE_HEADER_SIZE..];
    Some(ParsedLocalActuationMessage {
        info_plist: content.get(..info_plist_len)?,
        payload: content.get(info_plist_len..content_size)?,
    })
}

/// `BuildLocalActuationWireMessage`. Returns the whole Mach message, or an empty
/// vector if the inputs are not valid.
pub fn build_local_actuation_wire_message(
    msgh_id: i32,
    info_plist: &[u8],
    payload: &[u8],
) -> Vec<u8> {
    if info_plist.is_empty() || info_plist.len() > LOCAL_ACTUATION_MAX_INFO_PLIST_SIZE {
        return Vec::new();
    }
    let Some(unpadded_size) = LOCAL_ACTUATION_MIN_MESSAGE_SIZE
        .checked_add(info_plist.len())
        .and_then(|size| size.checked_add(payload.len()))
    else {
        return Vec::new();
    };
    if unpadded_size > LOCAL_ACTUATION_MAX_MESSAGE_SIZE {
        return Vec::new();
    }
    // Rounding up cannot pass the limit, since the limit is a multiple of 4.
    let message_size = round_msg(unpadded_size);
    let mut buffer = vec![0_u8; message_size];
    // The Mach header: msgh_bits (0), msgh_size (4), the two ports and the voucher
    // (8 to 20, all null), and msgh_id (20).
    buffer[4..8].copy_from_slice(&(message_size as u32).to_ne_bytes());
    buffer[20..24].copy_from_slice(&msgh_id.to_ne_bytes());
    let header = LocalActuationWireHeader {
        protocol_version: LOCAL_ACTUATION_PROTOCOL_VERSION,
        info_plist_len: info_plist.len() as u32,
        payload_len: payload.len() as u32,
    };
    let body_start = MACH_MSG_HEADER_SIZE;
    buffer[body_start..body_start + LOCAL_ACTUATION_WIRE_HEADER_SIZE]
        .copy_from_slice(&header.to_bytes());
    let info_start = body_start + LOCAL_ACTUATION_WIRE_HEADER_SIZE;
    let payload_start = info_start + info_plist.len();
    buffer[info_start..payload_start].copy_from_slice(info_plist);
    buffer[payload_start..payload_start + payload.len()].copy_from_slice(payload);
    buffer
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_PLIST: &[u8] = b"<plist>caller</plist>";

    /// The body of a message: the bytes after the Mach header.
    fn body(message: &[u8]) -> &[u8] {
        &message[MACH_MSG_HEADER_SIZE..]
    }

    fn msgh_id(message: &[u8]) -> i32 {
        i32::from_ne_bytes(message[20..24].try_into().unwrap())
    }

    fn msgh_size(message: &[u8]) -> u32 {
        u32::from_ne_bytes(message[4..8].try_into().unwrap())
    }

    #[test]
    fn round_trips_message_with_payload() {
        let payload = [0x0a, 0x03, b'a', b'b', b'c'];
        let message = build_local_actuation_wire_message(
            LOCAL_ACTUATION_REQUEST_MSG_ID,
            SAMPLE_PLIST,
            &payload,
        );
        assert!(!message.is_empty());
        assert_eq!(LOCAL_ACTUATION_REQUEST_MSG_ID, msgh_id(&message));
        assert_eq!(message.len() as u32, msgh_size(&message));
        // msgh_bits and the ports are null.
        assert!(message[0..4].iter().all(|&b| b == 0));
        assert!(message[8..20].iter().all(|&b| b == 0));
        let parsed = parse_local_actuation_wire_body(body(&message)).unwrap();
        assert_eq!(SAMPLE_PLIST, parsed.info_plist);
        assert_eq!(&payload[..], parsed.payload);
    }

    #[test]
    fn round_trips_empty_payload() {
        let message =
            build_local_actuation_wire_message(LOCAL_ACTUATION_REPLY_MSG_ID, SAMPLE_PLIST, &[]);
        assert!(!message.is_empty());
        assert_eq!(LOCAL_ACTUATION_REPLY_MSG_ID, msgh_id(&message));
        let parsed = parse_local_actuation_wire_body(body(&message)).unwrap();
        assert_eq!(SAMPLE_PLIST, parsed.info_plist);
        assert!(parsed.payload.is_empty());
    }

    #[test]
    fn accepts_zero_to_three_trailing_round_msg_pad_bytes() {
        for payload_len in 0..NATURAL_T_SIZE {
            let payload = vec![0x42_u8; payload_len];
            let message = build_local_actuation_wire_message(
                LOCAL_ACTUATION_REQUEST_MSG_ID,
                SAMPLE_PLIST,
                &payload,
            );
            assert!(!message.is_empty());
            assert_eq!(0, message.len() % NATURAL_T_SIZE);
            let parsed = parse_local_actuation_wire_body(body(&message)).unwrap();
            assert_eq!(SAMPLE_PLIST, parsed.info_plist);
            assert_eq!(&payload[..], parsed.payload);
        }
    }

    #[test]
    fn rejects_truncated_wire_header() {
        for len in [0, 4, 8, 11] {
            assert!(parse_local_actuation_wire_body(&vec![0_u8; len]).is_none());
        }
    }

    #[test]
    fn rejects_unsupported_protocol_version() {
        for version in [0_u32, 2] {
            let message = build_local_actuation_wire_message(
                LOCAL_ACTUATION_REQUEST_MSG_ID,
                SAMPLE_PLIST,
                &[],
            );
            let mut body = body(&message).to_vec();
            body[0..4].copy_from_slice(&version.to_ne_bytes());
            assert!(parse_local_actuation_wire_body(&body).is_none());
        }
    }

    #[test]
    fn rejects_empty_or_oversized_info_plist_in_body() {
        // info_plist_len == 0.
        let message =
            build_local_actuation_wire_message(LOCAL_ACTUATION_REQUEST_MSG_ID, SAMPLE_PLIST, &[]);
        let mut body = body(&message).to_vec();
        body[4..8].copy_from_slice(&0_u32.to_ne_bytes());
        assert!(parse_local_actuation_wire_body(&body).is_none());

        // info_plist_len > LOCAL_ACTUATION_MAX_INFO_PLIST_SIZE.
        let mut body =
            vec![b'x'; LOCAL_ACTUATION_WIRE_HEADER_SIZE + LOCAL_ACTUATION_MAX_INFO_PLIST_SIZE + 4];
        body[0..4].copy_from_slice(&LOCAL_ACTUATION_PROTOCOL_VERSION.to_ne_bytes());
        body[4..8]
            .copy_from_slice(&((LOCAL_ACTUATION_MAX_INFO_PLIST_SIZE + 1) as u32).to_ne_bytes());
        body[8..12].copy_from_slice(&0_u32.to_ne_bytes());
        assert!(parse_local_actuation_wire_body(&body).is_none());
    }

    #[test]
    fn rejects_out_of_bounds_payload_or_excess_trailing_bytes() {
        let payload = [1_u8, 2, 3, 4];
        let message = build_local_actuation_wire_message(
            LOCAL_ACTUATION_REQUEST_MSG_ID,
            SAMPLE_PLIST,
            &payload,
        );

        // payload_len claims more bytes than the message carries.
        let mut body_copy = body(&message).to_vec();
        body_copy[8..12].copy_from_slice(&32_u32.to_ne_bytes());
        assert!(parse_local_actuation_wire_body(&body_copy).is_none());

        // payload_len == u32::MAX does not overflow the size arithmetic.
        let mut body_copy = body(&message).to_vec();
        body_copy[8..12].copy_from_slice(&u32::MAX.to_ne_bytes());
        assert!(parse_local_actuation_wire_body(&body_copy).is_none());

        // NATURAL_T_SIZE or more trailing bytes are rejected.
        let mut padded = body(&message).to_vec();
        padded.resize(padded.len() + NATURAL_T_SIZE, 0);
        assert!(parse_local_actuation_wire_body(&padded).is_none());
    }

    #[test]
    fn build_rejects_out_of_bounds_inputs() {
        // Empty Info.plist.
        assert!(
            build_local_actuation_wire_message(LOCAL_ACTUATION_REQUEST_MSG_ID, &[], &[]).is_empty()
        );
        // Info.plist larger than the limit.
        let oversized_plist = vec![b'p'; LOCAL_ACTUATION_MAX_INFO_PLIST_SIZE + 1];
        assert!(build_local_actuation_wire_message(
            LOCAL_ACTUATION_REQUEST_MSG_ID,
            &oversized_plist,
            &[]
        )
        .is_empty());
        // The exact maximum succeeds; one byte over fails.
        let max_payload_len = LOCAL_ACTUATION_MAX_MESSAGE_SIZE
            - LOCAL_ACTUATION_MIN_MESSAGE_SIZE
            - SAMPLE_PLIST.len();
        let max_payload = vec![b'a'; max_payload_len];
        let at_limit = build_local_actuation_wire_message(
            LOCAL_ACTUATION_REQUEST_MSG_ID,
            SAMPLE_PLIST,
            &max_payload,
        );
        assert_eq!(LOCAL_ACTUATION_MAX_MESSAGE_SIZE, at_limit.len());
        let over_limit = vec![b'a'; max_payload_len + 1];
        assert!(build_local_actuation_wire_message(
            LOCAL_ACTUATION_REQUEST_MSG_ID,
            SAMPLE_PLIST,
            &over_limit
        )
        .is_empty());
    }
}
