// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/apdu/apdu_command.{h,cc}`: the command APDU of ISO 7816-4.

/// `apdu::ApduCommand`: a command APDU with its header, data and expected
/// response length.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ApduCommand {
    cla: u8,
    ins: u8,
    p1: u8,
    p2: u8,
    response_length: usize,
    data: Vec<u8>,
}

/// `ApduCommand::kApduMaxResponseLength`.
pub const APDU_MAX_RESPONSE_LENGTH: usize = 65536;

/// `ApduCommand::kApduMinHeader`.
const APDU_MIN_HEADER: usize = 4;
/// `ApduCommand::kApduMaxHeader`.
const APDU_MAX_HEADER: usize = 7;
/// `ApduCommand::kApduCommandDataOffset`.
const APDU_COMMAND_DATA_OFFSET: usize = 7;
/// `ApduCommand::kApduCommandLengthOffset`.
const APDU_COMMAND_LENGTH_OFFSET: usize = 5;
/// `ApduCommand::kApduMaxDataLength`: as ISO 7816-4 says, request data is
/// limited to 16 bits.
const APDU_MAX_DATA_LENGTH: usize = 65535;
/// `ApduCommand::kApduMaxLength`.
const APDU_MAX_LENGTH: usize = APDU_MAX_DATA_LENGTH + APDU_MAX_HEADER + 2;

/// `ParseMessageLength`: the big-endian 16-bit value at `offset`. The caller
/// checks that the two bytes are there.
fn parse_message_length(message: &[u8], offset: usize) -> u16 {
    let high = message.get(offset).copied().unwrap_or(0);
    let low = message.get(offset + 1).copied().unwrap_or(0);
    (u16::from(high) << 8) | u16::from(low)
}

/// The bytes of `message` from `start` to `end`, or nothing if the range is
/// not in `message`. The callers check the range first.
fn slice(message: &[u8], start: usize, end: usize) -> &[u8] {
    message.get(start..end).unwrap_or(&[])
}

impl ApduCommand {
    /// `ApduCommand::CreateFromMessage`: constructs a command from the
    /// serialized message. Returns `None` if the message is not a valid APDU.
    pub fn create_from_message(message: &[u8]) -> Option<ApduCommand> {
        if message.len() < APDU_MIN_HEADER || message.len() > APDU_MAX_LENGTH {
            return None;
        }

        let cla = message.first().copied().unwrap_or(0);
        let ins = message.get(1).copied().unwrap_or(0);
        let p1 = message.get(2).copied().unwrap_or(0);
        let p2 = message.get(3).copied().unwrap_or(0);
        let mut response_length: usize = 0;
        let mut data: Vec<u8> = Vec::new();

        match message.len() {
            // No data present; no expected response.
            APDU_MIN_HEADER => {}
            // Invalid encoding sizes.
            n if n == APDU_MIN_HEADER + 1 || n == APDU_MIN_HEADER + 2 => {
                return None;
            }
            // No data present; response expected.
            n if n == APDU_MIN_HEADER + 3 => {
                // The fifth byte must be 0.
                if message.get(4) != Some(&0) {
                    return None;
                }
                response_length =
                    usize::from(parse_message_length(message, APDU_COMMAND_LENGTH_OFFSET));
                // A response length of 0x0000 corresponds to 65536, as ISO
                // 7816-4 defines.
                if response_length == 0 {
                    response_length = APDU_MAX_RESPONSE_LENGTH;
                }
            }
            _ => {
                // The fifth byte must be 0.
                if message.get(4) != Some(&0) {
                    return None;
                }
                let data_length =
                    usize::from(parse_message_length(message, APDU_COMMAND_LENGTH_OFFSET));
                if message.len() == data_length + APDU_COMMAND_DATA_OFFSET {
                    // No response is expected.
                    data.extend_from_slice(slice(message, APDU_COMMAND_DATA_OFFSET, message.len()));
                } else if message.len() == data_length + APDU_COMMAND_DATA_OFFSET + 2 {
                    // The maximum response size is in the final 2 bytes.
                    data.extend_from_slice(slice(
                        message,
                        APDU_COMMAND_DATA_OFFSET,
                        message.len() - 2,
                    ));
                    let response_length_offset = APDU_COMMAND_DATA_OFFSET + data_length;
                    response_length =
                        usize::from(parse_message_length(message, response_length_offset));
                    // A response length of 0x0000 corresponds to 65536, as ISO
                    // 7816-4 defines.
                    if response_length == 0 {
                        response_length = APDU_MAX_RESPONSE_LENGTH;
                    }
                } else {
                    return None;
                }
            }
        }

        Some(ApduCommand {
            cla,
            ins,
            p1,
            p2,
            response_length,
            data,
        })
    }

    /// `ApduCommand(cla, ins, p1, p2, response_length, data)`.
    pub fn new(
        cla: u8,
        ins: u8,
        p1: u8,
        p2: u8,
        response_length: usize,
        data: Vec<u8>,
    ) -> ApduCommand {
        ApduCommand {
            cla,
            ins,
            p1,
            p2,
            response_length,
            data,
        }
    }

    /// `GetEncodedCommand`: the serialized message.
    pub fn get_encoded_command(&self) -> Vec<u8> {
        let mut encoded = vec![self.cla, self.ins, self.p1, self.p2];

        // If data exists, the request size (Lc) is encoded in 3 bytes: a zero,
        // then the length in big-endian. If there is no data, the response size
        // (Le) is prepended with a zero byte.
        if !self.data.is_empty() {
            let data_length = self.data.len().min(APDU_MAX_DATA_LENGTH);
            encoded.push(0x0);
            encoded.push(((data_length >> 8) & 0xff) as u8);
            encoded.push((data_length & 0xff) as u8);
            encoded.extend(self.data.iter().take(data_length));
        } else if self.response_length > 0 {
            encoded.push(0x0);
        }

        if self.response_length > 0 {
            let response_length = self.response_length.min(APDU_MAX_RESPONSE_LENGTH);
            // A zero value represents a response length of 65,536 bytes.
            encoded.push(((response_length >> 8) & 0xff) as u8);
            encoded.push((response_length & 0xff) as u8);
        }

        encoded
    }

    /// `set_cla`.
    pub fn set_cla(&mut self, cla: u8) {
        self.cla = cla;
    }

    /// `set_ins`.
    pub fn set_ins(&mut self, ins: u8) {
        self.ins = ins;
    }

    /// `set_p1`.
    pub fn set_p1(&mut self, p1: u8) {
        self.p1 = p1;
    }

    /// `set_p2`.
    pub fn set_p2(&mut self, p2: u8) {
        self.p2 = p2;
    }

    /// `set_data`.
    pub fn set_data(&mut self, data: Vec<u8>) {
        self.data = data;
    }

    /// `set_response_length`.
    pub fn set_response_length(&mut self, response_length: usize) {
        self.response_length = response_length;
    }

    /// `cla`.
    pub fn cla(&self) -> u8 {
        self.cla
    }

    /// `ins`.
    pub fn ins(&self) -> u8 {
        self.ins
    }

    /// `p1`.
    pub fn p1(&self) -> u8 {
        self.p1
    }

    /// `p2`.
    pub fn p2(&self) -> u8 {
        self.p2
    }

    /// `response_length`.
    pub fn response_length(&self) -> usize {
        self.response_length
    }

    /// `data`.
    pub fn data(&self) -> &[u8] {
        &self.data
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_deserialize_basic() {
        let cla = 0xAA;
        let ins = 0xAB;
        let p1 = 0xAC;
        let p2 = 0xAD;
        let mut message = vec![cla, ins, p1, p2];
        let cmd = ApduCommand::create_from_message(&message).expect("valid");
        assert_eq!(cmd.response_length, 0);
        assert!(cmd.data.is_empty());
        assert_eq!(cmd.cla, cla);
        assert_eq!(cmd.ins, ins);
        assert_eq!(cmd.p1, p1);
        assert_eq!(cmd.p2, p2);

        // Invalid length.
        message = vec![cla, ins, p1];
        assert!(ApduCommand::create_from_message(&message).is_none());
        message.push(p2);
        message.push(0);
        // Set the APDU command data size as the maximum.
        message.push(0xFF);
        message.push(0xFF);
        message.resize(message.len() + APDU_MAX_DATA_LENGTH, 0);
        // Set the maximum response size.
        message.push(0);
        message.push(0);
        // The message is APDU encoded with the maximum data length.
        assert!(ApduCommand::create_from_message(&message).is_some());
        message.push(0);
        // The encoding now has data of the maximum length + 1.
        assert!(ApduCommand::create_from_message(&message).is_none());
    }

    #[test]
    fn test_deserialize_complex() {
        let cla = 0xAA;
        let ins = 0xAB;
        let p1 = 0xAC;
        let p2 = 0xAD;
        let data = vec![0x7F; APDU_MAX_DATA_LENGTH - APDU_MAX_HEADER - 2];
        let mut message = vec![cla, ins, p1, p2, 0];
        message.push(((data.len() >> 8) & 0xff) as u8);
        message.push((data.len() & 0xff) as u8);
        message.extend_from_slice(&data);

        // A message with no response expected.
        let cmd_no_response = ApduCommand::create_from_message(&message).expect("valid");
        assert_eq!(cmd_no_response.response_length, 0);
        assert_eq!(cmd_no_response.data, data);
        assert_eq!(cmd_no_response.cla, cla);
        assert_eq!(cmd_no_response.ins, ins);
        assert_eq!(cmd_no_response.p1, p1);
        assert_eq!(cmd_no_response.p2, p2);

        // Add the response length to the message.
        message.push(0xF1);
        message.push(0xD0);
        let cmd = ApduCommand::create_from_message(&message).expect("valid");
        assert_eq!(cmd.data, data);
        assert_eq!(cmd.cla, cla);
        assert_eq!(cmd.ins, ins);
        assert_eq!(cmd.p1, p1);
        assert_eq!(cmd.p2, p2);
        assert_eq!(cmd.response_length, 0xF1D0);
    }

    #[test]
    fn test_serialize_command() {
        let mut cmd = ApduCommand::default();
        cmd.set_cla(0xA);
        cmd.set_ins(0xB);
        cmd.set_p1(0xC);
        cmd.set_p2(0xD);

        // No data, no response expected.
        let mut expected = vec![0xA, 0xB, 0xC, 0xD];
        assert_eq!(cmd.get_encoded_command(), expected);
        let deserialized = ApduCommand::create_from_message(&expected).expect("valid");
        assert_eq!(deserialized.get_encoded_command(), expected);

        // No data, response expected.
        cmd.set_response_length(0xCAFE);
        expected = vec![0xA, 0xB, 0xC, 0xD, 0x0, 0xCA, 0xFE];
        assert_eq!(cmd.get_encoded_command(), expected);
        let deserialized = ApduCommand::create_from_message(&expected).expect("valid");
        assert_eq!(deserialized.get_encoded_command(), expected);

        // Data exists, response expected.
        let data = vec![0x1, 0x2, 0x3, 0x4];
        cmd.set_data(data);
        expected = vec![
            0xA, 0xB, 0xC, 0xD, 0x0, 0x0, 0x4, 0x1, 0x2, 0x3, 0x4, 0xCA, 0xFE,
        ];
        assert_eq!(cmd.get_encoded_command(), expected);
        let deserialized = ApduCommand::create_from_message(&expected).expect("valid");
        assert_eq!(deserialized.get_encoded_command(), expected);

        // Data exists, no response expected.
        cmd.set_response_length(0);
        expected = vec![0xA, 0xB, 0xC, 0xD, 0x0, 0x0, 0x4, 0x1, 0x2, 0x3, 0x4];
        assert_eq!(cmd.get_encoded_command(), expected);
        let deserialized = ApduCommand::create_from_message(&expected).expect("valid");
        assert_eq!(deserialized.get_encoded_command(), expected);
    }

    #[test]
    fn test_serialize_edge_cases() {
        let mut cmd = ApduCommand::default();
        cmd.set_cla(0xA);
        cmd.set_ins(0xB);
        cmd.set_p1(0xC);
        cmd.set_p2(0xD);

        // A response length of the maximum serializes to 0x0000.
        cmd.set_response_length(APDU_MAX_RESPONSE_LENGTH);
        let expected = vec![0xA, 0xB, 0xC, 0xD, 0x0, 0x0, 0x0];
        assert_eq!(cmd.get_encoded_command(), expected);
        let deserialized = ApduCommand::create_from_message(&expected).expect("valid");
        assert_eq!(deserialized.get_encoded_command(), expected);

        // The maximum data size.
        let oversized = vec![0; APDU_MAX_DATA_LENGTH];
        cmd.set_data(oversized);
        let encoded = cmd.get_encoded_command();
        let deserialized = ApduCommand::create_from_message(&encoded).expect("valid");
        assert_eq!(deserialized.get_encoded_command(), encoded);
    }
}
