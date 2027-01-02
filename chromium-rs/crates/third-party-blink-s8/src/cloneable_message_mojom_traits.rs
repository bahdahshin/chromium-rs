// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/messaging/cloneable_message_mojom_traits.h`
//! and `third_party/blink/common/messaging/cloneable_message_mojom_traits.cc`.
//!
//! The mojom `CloneableMessage::DataView` is the [`wire::CloneableMessage`]
//! struct here. `Read` is [`read_cloneable_message`], which returns `None`
//! where the C++ returns `false`. The getters are the `StructTraits` getters of
//! the header, and the message's `encoded_message` is copied into
//! `owned_encoded_message`, as the C++ does.

use chromium_base::token::UnguessableToken;
use chromium_mojom::bindings::PendingRemote;
use chromium_mojom::third_party::blink::public::mojom::file_system_access::file_system_access_transfer_token::FileSystemAccessTransferToken;
use chromium_mojom::third_party::blink::public::mojom::blob::serialized_blob::SerializedBlob;
use third_party_blink_s1::cloneable_message::CloneableMessage;
use url_s3::origin::Origin;

/// The wire form of `blink::mojom::CloneableMessage`.
pub mod wire {
    use super::*;

    /// `blink::mojom::CloneableMessage`: the fields that `Read` takes.
    #[derive(Debug, Default)]
    pub struct CloneableMessage {
        pub encoded_message: Vec<u8>,
        pub blobs: Vec<SerializedBlob>,
        /// `sender_agent_cluster_id`. `None` is an all-zero token on the wire,
        /// which the C++ `UnguessableToken` traits reject.
        pub sender_agent_cluster_id: Option<UnguessableToken>,
        pub sender_origin: Option<Origin>,
        pub file_system_access_tokens: Vec<PendingRemote<dyn FileSystemAccessTransferToken>>,
        pub stack_trace_id: u64,
        pub stack_trace_debugger_id_first: i64,
        pub stack_trace_debugger_id_second: i64,
        pub stack_trace_should_pause: bool,
        pub locked_to_sender_agent_cluster: bool,
    }
}

/// `StructTraits<CloneableMessage::DataView, CloneableMessage>::encoded_message`.
pub fn encoded_message(input: &CloneableMessage) -> &[u8] {
    &input.encoded_message
}

/// `StructTraits<...>::blobs`.
pub fn blobs(input: &mut CloneableMessage) -> &mut Vec<SerializedBlob> {
    &mut input.blobs
}

/// `StructTraits<...>::sender_origin`.
pub fn sender_origin(input: &CloneableMessage) -> Option<&Origin> {
    input.sender_origin.as_ref()
}

/// `StructTraits<...>::stack_trace_id`.
pub fn stack_trace_id(input: &CloneableMessage) -> u64 {
    input.stack_trace_id
}

/// `StructTraits<...>::stack_trace_debugger_id_first`.
pub fn stack_trace_debugger_id_first(input: &CloneableMessage) -> i64 {
    input.stack_trace_debugger_id_first
}

/// `StructTraits<...>::stack_trace_debugger_id_second`.
pub fn stack_trace_debugger_id_second(input: &CloneableMessage) -> i64 {
    input.stack_trace_debugger_id_second
}

/// `StructTraits<...>::stack_trace_should_pause`.
pub fn stack_trace_should_pause(input: &CloneableMessage) -> bool {
    input.stack_trace_should_pause
}

/// `StructTraits<...>::sender_agent_cluster_id`.
pub fn sender_agent_cluster_id(input: &CloneableMessage) -> Option<&UnguessableToken> {
    input.sender_agent_cluster_id.as_ref()
}

/// `StructTraits<...>::locked_to_sender_agent_cluster`.
pub fn locked_to_sender_agent_cluster(input: &CloneableMessage) -> bool {
    input.locked_to_sender_agent_cluster
}

/// `StructTraits<...>::file_system_access_tokens`.
pub fn file_system_access_tokens(
    input: &mut CloneableMessage,
) -> &mut Vec<PendingRemote<dyn FileSystemAccessTransferToken>> {
    &mut input.file_system_access_tokens
}

/// `StructTraits<CloneableMessage::DataView, CloneableMessage>::Read`.
///
/// The C++ `ReadSenderAgentClusterId` reads a `base::UnguessableToken`, and
/// the traits of that type reject an all-zero token, so the whole read fails.
/// The port returns `None` in that case too. The sender origin is already a
/// typed origin here: its validity is checked where the wire data is decoded.
pub fn read_cloneable_message(data: wire::CloneableMessage) -> Option<CloneableMessage> {
    let sender_agent_cluster_id = data.sender_agent_cluster_id?;
    let mut out = CloneableMessage::default();
    out.blobs = data.blobs;
    out.sender_origin = data.sender_origin;
    out.file_system_access_tokens = data.file_system_access_tokens;
    out.owned_encoded_message = data.encoded_message;
    out.encoded_message = out.owned_encoded_message.clone();
    out.stack_trace_id = data.stack_trace_id;
    out.stack_trace_debugger_id_first = data.stack_trace_debugger_id_first;
    out.stack_trace_debugger_id_second = data.stack_trace_debugger_id_second;
    out.stack_trace_should_pause = data.stack_trace_should_pause;
    out.sender_agent_cluster_id = Some(sender_agent_cluster_id);
    out.locked_to_sender_agent_cluster = data.locked_to_sender_agent_cluster;
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn some_token() -> UnguessableToken {
        UnguessableToken::deserialize(1, 2).expect("a token with a non-zero part")
    }

    #[test]
    fn read_copies_the_encoded_message_into_the_owned_copy() {
        let data = wire::CloneableMessage {
            encoded_message: vec![1, 2, 3],
            sender_agent_cluster_id: Some(some_token()),
            stack_trace_id: 7,
            locked_to_sender_agent_cluster: true,
            ..Default::default()
        };
        let message = read_cloneable_message(data).expect("the message reads");
        assert_eq!(&[1, 2, 3][..], encoded_message(&message));
        assert_eq!(message.encoded_message, message.owned_encoded_message);
        assert_eq!(7, stack_trace_id(&message));
        assert!(locked_to_sender_agent_cluster(&message));
        assert_eq!(Some(&some_token()), sender_agent_cluster_id(&message));
    }

    #[test]
    fn a_zero_cluster_token_fails_the_read() {
        // The C++ `UnguessableToken` traits reject an all-zero token.
        let data = wire::CloneableMessage::default();
        assert!(read_cloneable_message(data).is_none());
    }

    #[test]
    fn absent_sender_origin_stays_none() {
        let data = wire::CloneableMessage {
            sender_agent_cluster_id: Some(some_token()),
            ..Default::default()
        };
        let message = read_cloneable_message(data).expect("the message reads");
        assert!(sender_origin(&message).is_none());
        assert!(!stack_trace_should_pause(&message));
    }
}
