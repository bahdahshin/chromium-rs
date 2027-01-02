// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `extensions/common/api/messaging/message.{h,cc}`: a message between
//! extension contexts, as JSON text or as a structured clone.

use third_party_blink_s1::cloneable_message::{CloneableMessage, PendingRemoteCloner};

use crate::mojom::SerializationFormat;

/// `StructuredCloneMessageData`: the structured clone of a message.
pub type StructuredCloneMessageData = CloneableMessage;

/// `MessageData`: `std::variant<std::string, StructuredCloneMessageData>`.
///
/// The JSON text is kept as bytes, as the C++ `std::string` may hold any bytes.
pub enum MessageData {
    /// The `std::string` alternative: a message in JSON.
    Json(Vec<u8>),
    /// The `StructuredCloneMessageData` alternative.
    StructuredClone(Box<StructuredCloneMessageData>),
}

impl Default for MessageData {
    /// The default of a `std::variant` is its first alternative, an empty string.
    fn default() -> Self {
        MessageData::Json(Vec::new())
    }
}

/// `Message`. A move-only message. The C++ deleted copy constructor and `==`
/// are not in Rust: use [`Message::clone_with`] for a copy.
#[derive(Default)]
pub struct Message {
    data: MessageData,
    user_gesture: bool,
    /// The equality check skips this field, as in the C++: it is used only for
    /// histograms.
    from_privileged_context: bool,
}

impl Message {
    /// `Message(MessageData data, bool user_gesture, bool from_privileged_context)`.
    pub fn new(data: MessageData, user_gesture: bool, from_privileged_context: bool) -> Self {
        Message {
            data,
            user_gesture,
            from_privileged_context,
        }
    }

    /// `Message::EqualsForTesting()`.
    ///
    /// For messages with blobs, this compares the blob metadata (UUID, content
    /// type and size), not the bytes of the blob.
    pub fn equals_for_testing(&self, other: &Message) -> bool {
        if self.format() != other.format() || self.user_gesture != other.user_gesture {
            return false;
        }
        match self.format() {
            SerializationFormat::Json => self.data() == other.data(),
            SerializationFormat::StructuredClone => {
                let this_msg = self.structured_message();
                let other_msg = other.structured_message();
                // This checks that the JS objects are structurally identical. It
                // does not compare the Blob data byte by byte.
                if this_msg.encoded_message != other_msg.encoded_message
                    || this_msg.blobs.len() != other_msg.blobs.len()
                {
                    return false;
                }
                // Each blob must have the same identity as the other one.
                this_msg
                    .blobs
                    .iter()
                    .zip(other_msg.blobs.iter())
                    .all(|(this_blob, other_blob)| {
                        this_blob.uuid == other_blob.uuid
                            && this_blob.content_type == other_blob.content_type
                            && this_blob.size == other_blob.size
                    })
            }
        }
    }

    /// `Message::Clone()`: a deep copy of the message.
    ///
    /// The C++ `Clone()` is `const`. Here the message is taken by `&mut`,
    /// because the Blink shallow clone takes each pending remote out of the
    /// message and puts it back. `cloner` makes the mojo clones.
    pub fn clone_with(&mut self, cloner: &mut dyn PendingRemoteCloner) -> Message {
        let data = match &mut self.data {
            MessageData::Json(text) => MessageData::Json(text.clone()),
            MessageData::StructuredClone(message) => {
                MessageData::StructuredClone(Box::new(clone_cloneable_message(message, cloner)))
            }
        };
        Message::new(data, self.user_gesture, self.from_privileged_context)
    }

    /// `Message::TakeStructuredMessage()`: moves the structured message out. The
    /// message is left with an empty structured message.
    ///
    /// # Panics
    ///
    /// Panics if the message is not a structured clone (the C++ `CHECK`).
    pub fn take_structured_message(&mut self) -> StructuredCloneMessageData {
        match &mut self.data {
            MessageData::StructuredClone(message) => std::mem::take(&mut **message),
            MessageData::Json(_) => {
                panic!("take_structured_message() on a JSON message");
            }
        }
    }

    /// `Message::data()`: the JSON text.
    ///
    /// # Panics
    ///
    /// Panics if the message is not JSON (the C++ `CHECK`).
    pub fn data(&self) -> &[u8] {
        match &self.data {
            MessageData::Json(text) => text,
            MessageData::StructuredClone(_) => {
                panic!("data() on a structured clone message");
            }
        }
    }

    /// `Message::structured_message()`: the structured clone.
    ///
    /// # Panics
    ///
    /// Panics if the message is not a structured clone (the C++ `CHECK`).
    pub fn structured_message(&self) -> &StructuredCloneMessageData {
        match &self.data {
            MessageData::StructuredClone(message) => message,
            MessageData::Json(_) => {
                panic!("structured_message() on a JSON message");
            }
        }
    }

    /// `Message::message_data()`.
    pub fn message_data(&self) -> &MessageData {
        &self.data
    }

    /// `Message::message_data()`, the mutable overload.
    pub fn message_data_mut(&mut self) -> &mut MessageData {
        &mut self.data
    }

    /// `Message::format()`.
    pub fn format(&self) -> SerializationFormat {
        match self.data {
            MessageData::Json(_) => SerializationFormat::Json,
            MessageData::StructuredClone(_) => SerializationFormat::StructuredClone,
        }
    }

    /// `Message::user_gesture()`.
    pub fn user_gesture(&self) -> bool {
        self.user_gesture
    }

    /// `Message::set_user_gesture()`.
    pub fn set_user_gesture(&mut self, user_gesture: bool) {
        self.user_gesture = user_gesture;
    }

    /// `Message::from_privileged_context()`.
    pub fn from_privileged_context(&self) -> bool {
        self.from_privileged_context
    }
}

/// `CloneCloneableMessage()`: a shallow clone, then a copy of the encoded bytes.
fn clone_cloneable_message(
    message: &mut CloneableMessage,
    cloner: &mut dyn PendingRemoteCloner,
) -> CloneableMessage {
    // The shallow clone clones the blobs and tokens, and shares the bytes.
    let mut clone = message.shallow_clone(cloner);
    // The clone gets its own copy of the encoded bytes.
    clone.ensure_data_is_owned();
    clone
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::task::TaskQueue;
    use chromium_mojom::bindings::{pipe, PendingRemote};
    use chromium_mojom::third_party::blink::public::mojom::blob::blob::Blob;
    use chromium_mojom::third_party::blink::public::mojom::file_system_access::file_system_access_transfer_token::FileSystemAccessTransferToken;
    use third_party_blink_s1::cloneable_message::PendingRemoteCloner;
    use chromium_mojom::third_party::blink::public::mojom::blob::serialized_blob::SerializedBlob;

    /// A cloner that counts its calls and gives back new pending remotes.
    #[derive(Default)]
    struct CountingCloner {
        blob_calls: usize,
    }

    impl PendingRemoteCloner for CountingCloner {
        fn clone_blob(&mut self, _source: &mut PendingRemote<dyn Blob>) -> PendingRemote<dyn Blob> {
            self.blob_calls += 1;
            let queue = TaskQueue::default();
            pipe::<dyn Blob>(&queue).0
        }

        fn clone_file_system_access_transfer_token(
            &mut self,
            _source: &mut PendingRemote<dyn FileSystemAccessTransferToken>,
        ) -> PendingRemote<dyn FileSystemAccessTransferToken> {
            let queue = TaskQueue::default();
            pipe::<dyn FileSystemAccessTransferToken>(&queue).0
        }
    }

    fn structured(encoded: &[u8], blob_uuid: &str) -> MessageData {
        let queue = TaskQueue::default();
        let mut message = CloneableMessage {
            encoded_message: encoded.to_vec(),
            ..CloneableMessage::default()
        };
        message.blobs.push(SerializedBlob {
            uuid: blob_uuid.to_owned(),
            content_type: "text/plain".to_owned(),
            size: 3,
            blob: pipe::<dyn Blob>(&queue).0,
        });
        MessageData::StructuredClone(Box::new(message))
    }

    #[test]
    fn default_message_is_empty_json() {
        let message = Message::default();
        assert_eq!(message.format(), SerializationFormat::Json);
        assert_eq!(message.data(), b"");
        assert!(!message.user_gesture());
        assert!(!message.from_privileged_context());
    }

    #[test]
    fn json_messages_compare_by_text_and_gesture() {
        let a = Message::new(MessageData::Json(b"[1]".to_vec()), true, false);
        let b = Message::new(MessageData::Json(b"[1]".to_vec()), true, true);
        let c = Message::new(MessageData::Json(b"[2]".to_vec()), true, false);
        let d = Message::new(MessageData::Json(b"[1]".to_vec()), false, false);
        assert!(a.equals_for_testing(&b));
        assert!(!a.equals_for_testing(&c));
        assert!(!a.equals_for_testing(&d));
        assert_eq!(a.data(), b"[1]");
    }

    #[test]
    fn structured_messages_compare_bytes_and_blob_metadata() {
        let a = Message::new(structured(b"x", "uuid-1"), false, false);
        let same = Message::new(structured(b"x", "uuid-1"), false, false);
        let other_bytes = Message::new(structured(b"y", "uuid-1"), false, false);
        let other_blob = Message::new(structured(b"x", "uuid-2"), false, false);
        let json = Message::new(MessageData::Json(b"x".to_vec()), false, false);
        assert!(a.equals_for_testing(&same));
        assert!(!a.equals_for_testing(&other_bytes));
        assert!(!a.equals_for_testing(&other_blob));
        assert!(!a.equals_for_testing(&json));
    }

    #[test]
    fn clone_copies_json_and_keeps_the_flags() {
        let mut message = Message::new(MessageData::Json(b"{}".to_vec()), true, true);
        let mut cloner = CountingCloner::default();
        let copy = message.clone_with(&mut cloner);
        assert!(copy.equals_for_testing(&message));
        assert!(copy.user_gesture());
        assert!(copy.from_privileged_context());
        assert_eq!(cloner.blob_calls, 0);
    }

    #[test]
    fn clone_clones_each_blob_and_copies_the_bytes() {
        let mut message = Message::new(structured(b"abc", "uuid-1"), false, false);
        let mut cloner = CountingCloner::default();
        let copy = message.clone_with(&mut cloner);
        assert_eq!(cloner.blob_calls, 1);
        assert_eq!(copy.structured_message().encoded_message, b"abc");
        assert_eq!(copy.structured_message().owned_encoded_message, b"abc");
        assert_eq!(copy.structured_message().blobs[0].uuid, "uuid-1");
        assert_eq!(copy.structured_message().blobs[0].size, 3);
        assert!(copy.equals_for_testing(&message));
        // The source keeps its blobs.
        assert_eq!(message.structured_message().blobs.len(), 1);
    }

    #[test]
    fn take_structured_message_leaves_an_empty_message() {
        let mut message = Message::new(structured(b"abc", "uuid-1"), false, false);
        let taken = message.take_structured_message();
        assert_eq!(taken.encoded_message, b"abc");
        assert_eq!(message.format(), SerializationFormat::StructuredClone);
        assert!(message.structured_message().encoded_message.is_empty());
        assert!(message.structured_message().blobs.is_empty());
    }

    #[test]
    #[should_panic]
    fn data_of_a_structured_message_panics() {
        let message = Message::new(structured(b"abc", "uuid-1"), false, false);
        let _ = message.data();
    }

    #[test]
    #[should_panic]
    fn structured_message_of_a_json_message_panics() {
        let message = Message::new(MessageData::Json(Vec::new()), false, false);
        let _ = message.structured_message();
    }

    #[test]
    fn setters_change_the_flags() {
        let mut message = Message::default();
        message.set_user_gesture(true);
        assert!(message.user_gesture());
        *message.message_data_mut() = MessageData::Json(b"1".to_vec());
        assert_eq!(message.data(), b"1");
    }
}
