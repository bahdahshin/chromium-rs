// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/nearby_sharing/webrtc_request_builder.{h,cc}`.
//!
//! The request ids are random. The C++ takes them from `base::UnguessableToken`,
//! and here the caller gives the source of randomness.

use chromium_base::token::{Random, UnguessableToken};
use chromium_mojom::chromeos::ash::services::nearby::public::mojom::webrtc_signaling_messenger::{
    LocationHint, LocationStandardFormat,
};

use crate::instantmessaging_proto::{
    ApiVersion, ClientInfo, Id, IdType, LocationHint as ProtoLocationHint,
    LocationStandardFormat as ProtoLocationStandardFormat, Platform, ReceiveMessagesExpressRequest,
    RequestHeader, SendMessageExpressRequest,
};

/// `kAppName`.
const APP_NAME: &str = "Nearby";
/// `kMajorVersion`.
const MAJOR_VERSION: i32 = 1;
/// `kMinorVersion`.
const MINOR_VERSION: i32 = 24;
/// `kPointVersion`.
const POINT_VERSION: i32 = 0;

/// `ToProto()`: the format of a location, as the proto spells it.
fn to_proto(format: LocationStandardFormat) -> ProtoLocationStandardFormat {
    match format {
        LocationStandardFormat::E164_CALLING => ProtoLocationStandardFormat::E164Calling,
        LocationStandardFormat::ISO_3166_1_ALPHA_2 => ProtoLocationStandardFormat::Iso31661Alpha2,
    }
}

/// `BuildLocationHint()`.
fn build_location_hint(location_hint: LocationHint) -> ProtoLocationHint {
    ProtoLocationHint {
        location: location_hint.location,
        format: to_proto(location_hint.format),
    }
}

/// `BuildId()`.
fn build_id(id: &str, location_hint: LocationHint) -> Id {
    Id {
        r#type: IdType::NearbyId,
        id: id.to_string(),
        app: APP_NAME.to_string(),
        location_hint: Some(build_location_hint(location_hint)),
    }
}

/// `BuildHeader()`.
fn build_header(
    random: &dyn Random,
    requester_id: &str,
    location_hint: LocationHint,
) -> RequestHeader {
    RequestHeader {
        request_id: UnguessableToken::create(random).to_string(),
        app: APP_NAME.to_string(),
        requester_id: Some(build_id(requester_id, location_hint)),
        client_info: Some(ClientInfo {
            api_version: ApiVersion::V4,
            platform_type: Platform::Desktop,
            version_major: MAJOR_VERSION,
            version_minor: MINOR_VERSION,
            version_point: POINT_VERSION,
        }),
    }
}

/// `BuildSendRequest()`.
pub fn build_send_request(
    random: &dyn Random,
    self_id: &str,
    peer_id: &str,
    location_hint: LocationHint,
) -> SendMessageExpressRequest {
    SendMessageExpressRequest {
        dest_id: Some(build_id(peer_id, location_hint.clone())),
        header: Some(build_header(random, self_id, location_hint)),
    }
}

/// `BuildReceiveRequest()`.
pub fn build_receive_request(
    random: &dyn Random,
    self_id: &str,
    location_hint: LocationHint,
) -> ReceiveMessagesExpressRequest {
    ReceiveMessagesExpressRequest {
        header: Some(build_header(random, self_id, location_hint)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// Counts up, so that each request id differs.
    struct Counting(Cell<u64>);

    impl Random for Counting {
        fn next_u64(&self) -> u64 {
            let next = self.0.get().wrapping_add(1);
            self.0.set(next);
            next
        }
    }

    fn country_code_location_hint(country_code: &str) -> LocationHint {
        LocationHint {
            location: country_code.to_string(),
            format: LocationStandardFormat::ISO_3166_1_ALPHA_2,
        }
    }

    fn calling_code_location_hint(calling_code: &str) -> LocationHint {
        LocationHint {
            location: calling_code.to_string(),
            format: LocationStandardFormat::E164_CALLING,
        }
    }

    const SELF_ID: &str = "my_id";
    const PEER_ID: &str = "their_id";

    fn verify_location_hint(expected: &LocationHint, id: &Id) {
        let hint = id.location_hint.as_ref().cloned().unwrap_or_default();
        assert_eq!(expected.format as i32, hint.format as i32);
        assert_eq!(expected.location, hint.location);
    }

    #[test]
    fn build_send_request_test() {
        let random = Counting(Cell::new(0));
        let location_hint = country_code_location_hint("ZZ");
        let request = build_send_request(&random, SELF_ID, PEER_ID, location_hint.clone());
        let header = request.header.clone().unwrap_or_default();
        assert_ne!("", header.request_id);
        let requester = header.requester_id.clone().unwrap_or_default();
        assert_eq!(SELF_ID, requester.id);
        let dest = request.dest_id.clone().unwrap_or_default();
        assert_eq!(PEER_ID, dest.id);
        verify_location_hint(&location_hint, &dest);
        verify_location_hint(&location_hint, &requester);
    }

    #[test]
    fn build_receive_request_test() {
        let random = Counting(Cell::new(0));
        let location_hint = calling_code_location_hint("+1");
        let request = build_receive_request(&random, SELF_ID, location_hint.clone());
        let header = request.header.clone().unwrap_or_default();
        assert_ne!("", header.request_id);
        let requester = header.requester_id.clone().unwrap_or_default();
        assert_eq!(SELF_ID, requester.id);
        verify_location_hint(&location_hint, &requester);
    }

    #[test]
    fn request_ids_are_unique() {
        let random = Counting(Cell::new(0));
        let location_hint = country_code_location_hint("ZZ");
        let request_a = build_send_request(&random, SELF_ID, PEER_ID, location_hint.clone());
        let request_b = build_send_request(&random, SELF_ID, PEER_ID, location_hint);
        let id_a = request_a.header.unwrap_or_default().request_id;
        let id_b = request_b.header.unwrap_or_default().request_id;
        assert_ne!(id_a, id_b);
    }

    #[test]
    fn header_carries_the_client_info() {
        let random = Counting(Cell::new(0));
        let request = build_receive_request(&random, SELF_ID, calling_code_location_hint("+1"));
        let header = request.header.unwrap_or_default();
        assert_eq!(APP_NAME, header.app);
        let info = header.client_info.unwrap_or_default();
        assert_eq!(ApiVersion::V4, info.api_version);
        assert_eq!(Platform::Desktop, info.platform_type);
        assert_eq!(
            (1, 24, 0),
            (info.version_major, info.version_minor, info.version_point)
        );
        let requester = header.requester_id.unwrap_or_default();
        assert_eq!(IdType::NearbyId, requester.r#type);
    }
}
