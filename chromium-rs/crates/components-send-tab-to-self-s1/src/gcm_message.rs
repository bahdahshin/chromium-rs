// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/gcm_driver/common/gcm_message.h` and `.cc`.

use std::collections::BTreeMap;

/// `gcm::MessageData`: key-value pairs. The C++ `std::string` keys and values
/// can hold any bytes, so they are `Vec<u8>`.
pub type MessageData = BTreeMap<Vec<u8>, Vec<u8>>;

/// `gcm::OutgoingMessage`: a message to be delivered to the other party.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutgoingMessage {
    /// Message ID.
    pub id: String,
    /// In seconds.
    pub time_to_live: i32,
    pub data: MessageData,
}

impl OutgoingMessage {
    /// `OutgoingMessage::kMaximumTTL`: one day, in seconds.
    pub const MAXIMUM_TTL: i32 = 24 * 60 * 60;
}

impl Default for OutgoingMessage {
    fn default() -> Self {
        Self {
            id: String::new(),
            time_to_live: Self::MAXIMUM_TTL,
            data: MessageData::new(),
        }
    }
}

/// `gcm::IncomingMessage`: a message being received from the other party.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IncomingMessage {
    pub data: MessageData,
    pub collapse_key: String,
    pub sender_id: String,
    pub message_id: String,
    /// The payload. It is binary data, so it is not text.
    pub raw_data: Vec<u8>,
    /// Whether the contents of the message have been decrypted, and are
    /// available in `raw_data`.
    pub decrypted: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maximum_ttl_is_one_day() {
        assert_eq!(OutgoingMessage::MAXIMUM_TTL, 86_400);
        assert_eq!(OutgoingMessage::default().time_to_live, 86_400);
    }

    #[test]
    fn incoming_message_is_not_decrypted_by_default() {
        let message = IncomingMessage::default();
        assert!(!message.decrypted);
        assert!(message.raw_data.is_empty());
    }
}
