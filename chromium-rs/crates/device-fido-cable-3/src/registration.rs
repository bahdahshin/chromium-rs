// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Registration events from the tunnel service, from `v2_registration.cc`.
//!
//! The FCM subscription (`FCMHandler`, `Register`) is Android-only, and needs
//! the GCM driver and Instance ID, so it is not ported. The event format and
//! the decoding of an FCM message are ported.

use std::collections::BTreeMap;

use chromium_base::strings::hex_decode;

use crate::constants::{
    FidoRequestType, CLIENT_NONCE_SIZE, PAIRING_ID_SIZE, ROUTING_ID_SIZE, TUNNEL_ID_SIZE,
};
use crate::traits::{CborCodec, CborValue};

/// `Registration::Type`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegistrationType {
    /// Link information from a scanned QR code.
    Linking = 0,
    /// Information shared through the Sync service.
    Sync = 1,
}

/// `Registration::Event`: the information the tunnel service sends when a
/// paired peer wants a tunnel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    pub source: RegistrationType,
    pub request_type: FidoRequestType,
    pub tunnel_id: [u8; TUNNEL_ID_SIZE],
    pub routing_id: [u8; ROUTING_ID_SIZE],
    pub pairing_id: [u8; PAIRING_ID_SIZE],
    pub client_nonce: [u8; CLIENT_NONCE_SIZE],
    /// The contact ID, for linking events. `None` for sync events.
    pub contact_id: Option<Vec<u8>>,
}

impl Event {
    /// `Event::Serialize`: a format for transient storage. It is not stable.
    ///
    /// The layout is source, request type, tunnel ID, routing ID, pairing ID,
    /// client nonce, and then the contact ID if there is one. The C++ returns
    /// an `optional`, but nothing here can fail, so this returns the bytes.
    pub fn serialize(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(
            2 + TUNNEL_ID_SIZE
                + ROUTING_ID_SIZE
                + PAIRING_ID_SIZE
                + CLIENT_NONCE_SIZE
                + self.contact_id.as_ref().map_or(0, Vec::len),
        );
        out.push(self.source as u8);
        out.push(self.request_type as u8);
        out.extend_from_slice(&self.tunnel_id);
        out.extend_from_slice(&self.routing_id);
        out.extend_from_slice(&self.pairing_id);
        out.extend_from_slice(&self.client_nonce);
        if let Some(contact_id) = &self.contact_id {
            out.extend_from_slice(contact_id);
        }
        out
    }

    /// `Event::FromSerialized`. Returns `None` for input that is short, has an
    /// unknown source or request type, or has a contact ID on a sync event.
    pub fn from_serialized(input: &[u8]) -> Option<Event> {
        let (&source, rest) = input.split_first()?;
        let (&request_type, rest) = rest.split_first()?;
        let (tunnel_id, rest) = rest.split_first_chunk::<TUNNEL_ID_SIZE>()?;
        let (routing_id, rest) = rest.split_first_chunk::<ROUTING_ID_SIZE>()?;
        let (pairing_id, rest) = rest.split_first_chunk::<PAIRING_ID_SIZE>()?;
        let (client_nonce, rest) = rest.split_first_chunk::<CLIENT_NONCE_SIZE>()?;

        let source = match source {
            0 => RegistrationType::Linking,
            1 => RegistrationType::Sync,
            _ => return None,
        };
        let request_type = match request_type {
            0 => FidoRequestType::MakeCredential,
            1 => FidoRequestType::GetAssertion,
            _ => return None,
        };

        let contact_id = if rest.is_empty() {
            None
        } else {
            // A sync event never carries a contact ID.
            if source == RegistrationType::Sync {
                return None;
            }
            Some(rest.to_vec())
        };

        Some(Event {
            source,
            request_type,
            tunnel_id: *tunnel_id,
            routing_id: *routing_id,
            pairing_id: *pairing_id,
            client_nonce: *client_nonce,
            contact_id,
        })
    }
}

/// The FCM message fields, as `gcm::MessageData` holds them.
pub type MessageData = BTreeMap<String, String>;

/// `MessageToEvent`: decodes an FCM message into an event. Returns `None` if a
/// field is missing or malformed.
///
/// `contact_id` is left as `None`. The FCM handler sets it for linking events.
pub fn message_to_event<B: CborCodec>(
    codec: &B,
    data: &MessageData,
    source: RegistrationType,
) -> Option<Event> {
    let tunnel_id: [u8; TUNNEL_ID_SIZE] = hex_field(data, "caBLE.tunnelID")?;
    let routing_id: [u8; ROUTING_ID_SIZE] = hex_field(data, "caBLE.routingID")?;
    let payload_hex = data.get("caBLE.clientPayload")?;
    let payload_bytes = hex_decode(payload_hex)?;

    let CborValue::Map(map) = codec.read(&payload_bytes)? else {
        return None;
    };
    let pairing_id: [u8; PAIRING_ID_SIZE] = map
        .get(&CborValue::Integer(1))?
        .as_byte_string()?
        .try_into()
        .ok()?;
    let client_nonce: [u8; CLIENT_NONCE_SIZE] = map
        .get(&CborValue::Integer(2))?
        .as_byte_string()?
        .try_into()
        .ok()?;
    let request_type = match map.get(&CborValue::Integer(3))?.as_text()? {
        "mc" => FidoRequestType::MakeCredential,
        "ga" => FidoRequestType::GetAssertion,
        _ => return None,
    };

    Some(Event {
        source,
        request_type,
        tunnel_id,
        routing_id,
        pairing_id,
        client_nonce,
        contact_id: None,
    })
}

/// Reads a hex field of exactly `N` bytes, as `base::HexStringToSpan` does.
fn hex_field<const N: usize>(data: &MessageData, key: &str) -> Option<[u8; N]> {
    let bytes = hex_decode(data.get(key)?)?;
    bytes.try_into().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(source: RegistrationType, contact_id: Option<Vec<u8>>) -> Event {
        Event {
            source,
            request_type: FidoRequestType::GetAssertion,
            tunnel_id: [1; TUNNEL_ID_SIZE],
            routing_id: [2; ROUTING_ID_SIZE],
            pairing_id: [3; PAIRING_ID_SIZE],
            client_nonce: [4; CLIENT_NONCE_SIZE],
            contact_id,
        }
    }

    fn set_byte(bytes: &mut [u8], index: usize, value: u8) {
        if let Some(b) = bytes.get_mut(index) {
            *b = value;
        }
    }

    #[test]
    fn serialize_round_trips_a_linking_event_with_contact_id() {
        let event = sample(RegistrationType::Linking, Some(vec![9, 8, 7]));
        let bytes = event.serialize();
        assert_eq!(bytes.len(), 2 + 16 + 3 + 8 + 16 + 3);
        assert_eq!(Event::from_serialized(&bytes), Some(event));
    }

    #[test]
    fn serialize_round_trips_a_sync_event_without_contact_id() {
        let event = sample(RegistrationType::Sync, None);
        let bytes = event.serialize();
        assert_eq!(bytes.len(), 2 + 16 + 3 + 8 + 16);
        assert_eq!(Event::from_serialized(&bytes), Some(event));
    }

    #[test]
    fn from_serialized_rejects_bad_input() {
        let good = sample(RegistrationType::Linking, None).serialize();
        assert_eq!(
            Event::from_serialized(good.get(..good.len() - 1).unwrap_or_default()),
            None
        );

        let mut bad_source = good.clone();
        set_byte(&mut bad_source, 0, 2);
        assert_eq!(Event::from_serialized(&bad_source), None);

        let mut bad_request = good.clone();
        set_byte(&mut bad_request, 1, 2);
        assert_eq!(Event::from_serialized(&bad_request), None);

        // A sync event with trailing bytes is rejected.
        let mut sync_with_extra = sample(RegistrationType::Sync, None).serialize();
        sync_with_extra.push(1);
        assert_eq!(Event::from_serialized(&sync_with_extra), None);
    }

    #[test]
    fn from_serialized_maps_request_types_by_value() {
        let mut bytes = sample(RegistrationType::Sync, None).serialize();
        set_byte(&mut bytes, 1, 0);
        let event = Event::from_serialized(&bytes);
        assert_eq!(
            event.map(|e| e.request_type),
            Some(FidoRequestType::MakeCredential)
        );
    }

    fn fcm_message(payload: &crate::traits::MapValue) -> MessageData {
        use crate::test_support::TestCbor;
        use crate::traits::{CborCodec, CborValue};
        let bytes = TestCbor
            .write(&CborValue::Map(payload.clone()))
            .unwrap_or_default();
        let mut data = MessageData::new();
        data.insert("caBLE.tunnelID".into(), "01".repeat(16));
        data.insert("caBLE.routingID".into(), "020304".into());
        data.insert(
            "caBLE.clientPayload".into(),
            chromium_base::strings::hex_encode(&bytes),
        );
        data
    }

    fn valid_payload(request: &str) -> crate::traits::MapValue {
        use crate::traits::CborValue;
        let mut payload = crate::traits::MapValue::new();
        payload.insert(CborValue::Integer(1), CborValue::ByteString(vec![3; 8]));
        payload.insert(CborValue::Integer(2), CborValue::ByteString(vec![4; 16]));
        payload.insert(CborValue::Integer(3), CborValue::TextString(request.into()));
        payload
    }

    #[test]
    fn fcm_message_decodes_to_an_event() {
        use crate::test_support::TestCbor;
        let data = fcm_message(&valid_payload("mc"));
        let event = message_to_event(&TestCbor, &data, RegistrationType::Linking);
        assert_eq!(
            event,
            Some(Event {
                source: RegistrationType::Linking,
                request_type: FidoRequestType::MakeCredential,
                tunnel_id: [1; 16],
                routing_id: [2, 3, 4],
                pairing_id: [3; 8],
                client_nonce: [4; 16],
                contact_id: None,
            })
        );
    }

    #[test]
    fn fcm_message_rejects_unknown_request_types_and_bad_lengths() {
        use crate::test_support::TestCbor;
        let unknown = fcm_message(&valid_payload("dcp"));
        assert_eq!(
            message_to_event(&TestCbor, &unknown, RegistrationType::Sync),
            None
        );

        let mut short_tunnel = fcm_message(&valid_payload("ga"));
        short_tunnel.insert("caBLE.tunnelID".into(), "01".repeat(15));
        assert_eq!(
            message_to_event(&TestCbor, &short_tunnel, RegistrationType::Sync),
            None
        );

        let mut missing_routing = fcm_message(&valid_payload("ga"));
        missing_routing.remove("caBLE.routingID");
        assert_eq!(
            message_to_event(&TestCbor, &missing_routing, RegistrationType::Sync),
            None
        );
    }
}
