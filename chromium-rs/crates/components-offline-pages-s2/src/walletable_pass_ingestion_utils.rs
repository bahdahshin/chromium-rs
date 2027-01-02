// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/wallet/core/browser/ingestion/walletable_pass_ingestion_utils.h`
//! and `.cc`.
//!
//! `ParseTime` calls `base::Time::FromUTCString`. That is NSPR's
//! `PR_ParseTimeString`, which `chromium-base` does not have, so the caller
//! supplies it as a [`UtcTimeParser`].

use chromium_base::time::Time;
use chromium_proto::components::optimization_guide::proto::features::walletable_pass_extraction as pb;

use crate::wallet_barcode::WalletBarcode;
use crate::wallet_pass::{EventPass, LoyaltyCard, PassData, TransitTicket, WalletPass};

/// `base::Time::FromUTCString`: parses `time_string` as a UTC time. Returns
/// `None` where the C++ returns false.
pub trait UtcTimeParser {
    fn parse_utc_string(&self, time_string: &str) -> Option<Time>;
}

/// `ParseTime`. A string that does not parse gives the null time.
fn parse_time<P: UtcTimeParser + ?Sized>(parser: &P, time_string: &str) -> Time {
    // `time_string.c_str()`: the C string ends at the first NUL byte.
    let c_string = time_string.split('\0').next().unwrap_or("");
    parser.parse_utc_string(c_string).unwrap_or_default()
}

/// `ExtractLoyaltyCardFromProto`.
fn extract_loyalty_card_from_proto(
    proto: &pb::LoyaltyCard,
    barcode: Option<WalletBarcode>,
) -> LoyaltyCard {
    LoyaltyCard {
        plan_name: proto.plan_name().to_string(),
        issuer_name: proto.issuer_name().to_string(),
        member_id: proto.member_id().to_string(),
        barcode,
    }
}

/// `ExtractEventPassFromProto`.
fn extract_event_pass_from_proto<P: UtcTimeParser + ?Sized>(
    proto: &pb::EventPass,
    barcode: Option<WalletBarcode>,
    parser: &P,
) -> EventPass {
    EventPass {
        event_name: proto.event_name().to_string(),
        event_start_time: parse_time(parser, proto.event_start_time()),
        event_end_time: parse_time(parser, proto.event_end_time()),
        seat: proto.seat().to_string(),
        row: proto.row().to_string(),
        section: proto.section().to_string(),
        gate: proto.gate().to_string(),
        venue: proto.venue().to_string(),
        address: proto.address().to_string(),
        owner_name: proto.owner_name().to_string(),
        issuer_name: proto.issuer_name().to_string(),
        barcode,
    }
}

/// `ExtractTransitTicketFromProto`.
fn extract_transit_ticket_from_proto<P: UtcTimeParser + ?Sized>(
    proto: &pb::TransitTicket,
    barcode: Option<WalletBarcode>,
    parser: &P,
) -> TransitTicket {
    TransitTicket {
        issuer_name: proto.issuer_name().to_string(),
        card_number: proto.card_number().to_string(),
        date_of_expiry: parse_time(parser, proto.date_of_expiry()),
        card_verification_code: proto.card_verification_code().to_string(),
        owner_name: proto.owner_name().to_string(),
        agency_name: proto.agency_name().to_string(),
        vehicle_number: proto.vehicle_number().to_string(),
        seat_number: proto.seat_number().to_string(),
        carriage_number: proto.carriage_number().to_string(),
        platform: proto.platform().to_string(),
        ticket_type: proto.ticket_type().to_string(),
        validity_period: proto.validity_period().to_string(),
        origin: proto.origin().to_string(),
        destination: proto.destination().to_string(),
        travel_time: parse_time(parser, proto.time_of_travel()),
        barcode,
    }
}

/// `ExtractWalletPassFromProto`. Extracts a `WalletPass` from its proto
/// representation. Gives `None` when no pass is set in the proto.
pub fn extract_wallet_pass_from_proto<P: UtcTimeParser + ?Sized>(
    proto: &pb::WalletablePass,
    barcode: Option<WalletBarcode>,
    parser: &P,
) -> Option<WalletPass> {
    let pass_data = match &proto.pass {
        Some(pb::WalletablePass_PassOneof::LoyaltyCard(card)) => {
            PassData::LoyaltyCard(extract_loyalty_card_from_proto(card, barcode))
        }
        Some(pb::WalletablePass_PassOneof::EventPass(event)) => {
            PassData::EventPass(extract_event_pass_from_proto(event, barcode, parser))
        }
        Some(pb::WalletablePass_PassOneof::TransitTicket(ticket)) => {
            PassData::TransitTicket(extract_transit_ticket_from_proto(ticket, barcode, parser))
        }
        None => return None,
    };
    Some(WalletPass {
        id: None,
        pass_data,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wallet_barcode::WalletBarcodeFormat;

    /// Parses no time. The C++ tests do not check any time of a pass.
    struct NoTimes;

    impl UtcTimeParser for NoTimes {
        fn parse_utc_string(&self, _time_string: &str) -> Option<Time> {
            None
        }
    }

    fn barcode(raw_value: &str, format: WalletBarcodeFormat) -> WalletBarcode {
        WalletBarcode {
            raw_value: raw_value.as_bytes().to_vec(),
            format,
            source_element: Default::default(),
        }
    }

    #[test]
    fn from_proto_loyalty_card_with_barcode() {
        let proto = pb::WalletablePass {
            pass: Some(pb::WalletablePass_PassOneof::LoyaltyCard(pb::LoyaltyCard {
                plan_name: Some("Plan B".to_string()),
                ..Default::default()
            })),
            ..Default::default()
        };
        let passed_barcode = barcode("loyalty_barcode", WalletBarcodeFormat::QrCode);

        let result = extract_wallet_pass_from_proto(&proto, Some(passed_barcode), &NoTimes);

        let Some(result) = result else {
            panic!("a loyalty card is extracted");
        };
        let PassData::LoyaltyCard(card) = result.pass_data else {
            panic!("the pass is a loyalty card");
        };
        assert_eq!("Plan B", card.plan_name);
        let Some(card_barcode) = card.barcode else {
            panic!("the barcode is set");
        };
        assert_eq!(
            b"loyalty_barcode".as_slice(),
            card_barcode.raw_value.as_slice()
        );
        assert_eq!(WalletBarcodeFormat::QrCode, card_barcode.format);
    }

    #[test]
    fn from_proto_event_pass_with_barcode() {
        let proto = pb::WalletablePass {
            pass: Some(pb::WalletablePass_PassOneof::EventPass(pb::EventPass {
                event_name: Some("Concert Y".to_string()),
                ..Default::default()
            })),
            ..Default::default()
        };
        let passed_barcode = barcode("event_barcode", WalletBarcodeFormat::Aztec);

        let result = extract_wallet_pass_from_proto(&proto, Some(passed_barcode), &NoTimes);

        let Some(result) = result else {
            panic!("an event pass is extracted");
        };
        let PassData::EventPass(event) = result.pass_data else {
            panic!("the pass is an event pass");
        };
        assert_eq!("Concert Y", event.event_name);
        let Some(event_barcode) = event.barcode else {
            panic!("the barcode is set");
        };
        assert_eq!(
            b"event_barcode".as_slice(),
            event_barcode.raw_value.as_slice()
        );
        assert_eq!(WalletBarcodeFormat::Aztec, event_barcode.format);
    }

    #[test]
    fn from_proto_transit_ticket() {
        let proto = pb::WalletablePass {
            pass: Some(pb::WalletablePass_PassOneof::TransitTicket(
                pb::TransitTicket {
                    issuer_name: Some("MTA".to_string()),
                    ticket_type: Some("Monthly Pass".to_string()),
                    origin: Some("New York".to_string()),
                    destination: Some("Brooklyn".to_string()),
                    ..Default::default()
                },
            )),
            ..Default::default()
        };
        let passed_barcode = barcode("detected_barcode_value", WalletBarcodeFormat::QrCode);

        let result = extract_wallet_pass_from_proto(&proto, Some(passed_barcode), &NoTimes);

        let Some(result) = result else {
            panic!("a transit ticket is extracted");
        };
        let PassData::TransitTicket(ticket) = result.pass_data else {
            panic!("the pass is a transit ticket");
        };
        assert_eq!("MTA", ticket.issuer_name);
        assert_eq!("Monthly Pass", ticket.ticket_type);
        assert_eq!("New York", ticket.origin);
        assert_eq!("Brooklyn", ticket.destination);
        let Some(ticket_barcode) = ticket.barcode else {
            panic!("the barcode is set");
        };
        assert_eq!(
            b"detected_barcode_value".as_slice(),
            ticket_barcode.raw_value.as_slice()
        );
        assert_eq!(WalletBarcodeFormat::QrCode, ticket_barcode.format);
    }

    #[test]
    fn from_proto_invalid() {
        // The proto is empty: neither a loyalty card nor an event pass is set.
        let proto = pb::WalletablePass::default();

        let result = extract_wallet_pass_from_proto(&proto, None, &NoTimes);

        assert!(result.is_none());
    }
}
