// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/apdu/apdu_response.{h,cc}`: the response APDU of ISO 7816-4.

/// `apdu::ApduResponse::Status`: the status bytes (SW1 SW2).
///
/// The C++ enum class has a `uint16_t` underlying type, and any value can be
/// cast to it, so this is a newtype over the integer and the named values are
/// constants.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Status(u16);

impl Status {
    /// `Status::SW_NO_ERROR`.
    pub const SW_NO_ERROR: Status = Status(0x9000);
    /// `Status::SW_CONDITIONS_NOT_SATISFIED`.
    pub const SW_CONDITIONS_NOT_SATISFIED: Status = Status(0x6985);
    /// `Status::SW_COMMAND_NOT_ALLOWED`.
    pub const SW_COMMAND_NOT_ALLOWED: Status = Status(0x6986);
    /// `Status::SW_WRONG_DATA`.
    pub const SW_WRONG_DATA: Status = Status(0x6A80);
    /// `Status::SW_WRONG_LENGTH`.
    pub const SW_WRONG_LENGTH: Status = Status(0x6700);
    /// `Status::SW_INS_NOT_SUPPORTED`.
    pub const SW_INS_NOT_SUPPORTED: Status = Status(0x6D00);

    /// `static_cast<Status>(value)`: any 16-bit value is a status.
    pub const fn from_bits(bits: u16) -> Status {
        Status(bits)
    }

    /// `base::strict_cast<uint16_t>(status)`.
    pub const fn bits(self) -> u16 {
        self.0
    }
}

/// `apdu::ApduResponse`: a response APDU, its data and its status.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApduResponse {
    data: Vec<u8>,
    response_status: Status,
}

impl ApduResponse {
    /// `ApduResponse::CreateFromMessage`: creates a response from the
    /// serialized message. Returns `None` if the message is shorter than the
    /// status bytes.
    pub fn create_from_message(data: &[u8]) -> Option<ApduResponse> {
        // A message shorter than the two status bytes is invalid.
        let [head @ .., high, low] = data else {
            return None;
        };
        let status_bytes = (u16::from(*high) << 8) | u16::from(*low);
        Some(ApduResponse::new(
            head.to_vec(),
            Status::from_bits(status_bytes),
        ))
    }

    /// `ApduResponse(data, response_status)`.
    pub fn new(data: Vec<u8>, response_status: Status) -> ApduResponse {
        ApduResponse {
            data,
            response_status,
        }
    }

    /// `GetEncodedResponse`: the serialized message, with the status bytes at
    /// the end.
    pub fn get_encoded_response(&self) -> Vec<u8> {
        let mut encoded_response = self.data.clone();
        let status = self.response_status.bits();
        encoded_response.push(((status >> 8) & 0xff) as u8);
        encoded_response.push((status & 0xff) as u8);
        encoded_response
    }

    /// `data`.
    pub fn data(&self) -> &[u8] {
        &self.data
    }

    /// `status`.
    pub fn status(&self) -> Status {
        self.response_status
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_deserialize_response() {
        // An invalid length.
        assert!(ApduResponse::create_from_message(&[0xAA]).is_none());

        // A valid length and status, with no data.
        let status = Status::SW_CONDITIONS_NOT_SATISFIED;
        let message = [(status.bits() >> 8) as u8, status.bits() as u8];
        let response = ApduResponse::create_from_message(&message).expect("valid");
        assert_eq!(response.status(), Status::SW_CONDITIONS_NOT_SATISFIED);
        assert!(response.data().is_empty());

        // A valid length and status, with data.
        let status = Status::SW_NO_ERROR;
        let test_vector = [0x01, 0x02, 0xEF, 0xFF];
        let mut message = test_vector.to_vec();
        message.push((status.bits() >> 8) as u8);
        message.push(status.bits() as u8);
        let response = ApduResponse::create_from_message(&message).expect("valid");
        assert_eq!(response.status(), Status::SW_NO_ERROR);
        assert_eq!(response.data(), &test_vector);
    }

    #[test]
    fn encoded_response_ends_with_the_status_bytes() {
        let response = ApduResponse::new(vec![0x01, 0x02], Status::SW_WRONG_DATA);
        assert_eq!(
            response.get_encoded_response(),
            vec![0x01, 0x02, 0x6A, 0x80]
        );
        let other = ApduResponse::new(Vec::new(), Status::from_bits(0x1234));
        assert_eq!(other.get_encoded_response(), vec![0x12, 0x34]);
    }
}
