// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/messaging/cloneable_message.h`.

use chromium_base::token::UnguessableToken;
use chromium_mojom::bindings::PendingRemote;
use chromium_mojom::third_party::blink::public::mojom::blob::blob::Blob;
use chromium_mojom::third_party::blink::public::mojom::blob::serialized_blob::SerializedBlob;
use chromium_mojom::third_party::blink::public::mojom::file_system_access::file_system_access_transfer_token::FileSystemAccessTransferToken;
use url_s3::origin::Origin;

/// `blink::CloneableMessage`: a message whose data can be cloned.
///
/// The C++ `encoded_message` is a `base::span` that may point into
/// `owned_encoded_message` or into other memory. A Rust struct cannot hold such
/// a view without a lifetime, so `encoded_message` is an owned copy here, and
/// the serialized bytes are the same.
pub struct CloneableMessage {
    /// The serialized message.
    pub encoded_message: Vec<u8>,
    /// The bytes of the message when it was deserialized.
    pub owned_encoded_message: Vec<u8>,
    /// Blob handles for any blobs being sent in this message.
    pub blobs: Vec<SerializedBlob>,
    /// Set by the sender to stop remote origins from using
    /// `file_system_access_tokens`. `None` means the sender did not say.
    pub sender_origin: Option<Origin>,
    /// Stack trace captured by the sender. See `v8_inspector::V8StackTraceId`.
    pub stack_trace_id: u64,
    pub stack_trace_debugger_id_first: i64,
    pub stack_trace_debugger_id_second: i64,
    pub stack_trace_should_pause: bool,
    /// The sender's agent cluster ID. `None` is the empty token, which is the
    /// C++ default.
    pub sender_agent_cluster_id: Option<UnguessableToken>,
    /// If true, this message is locked to the sender agent cluster ID.
    pub locked_to_sender_agent_cluster: bool,
    /// Tokens required to clone FileSystemFileHandles and/or
    /// FileSystemDirectoryHandles.
    pub file_system_access_tokens: Vec<PendingRemote<dyn FileSystemAccessTransferToken>>,
}

impl Default for CloneableMessage {
    /// `CloneableMessage()`: no data, no blobs and no tokens.
    fn default() -> Self {
        Self {
            encoded_message: Vec::new(),
            owned_encoded_message: Vec::new(),
            blobs: Vec::new(),
            sender_origin: None,
            stack_trace_id: 0,
            stack_trace_debugger_id_first: 0,
            stack_trace_debugger_id_second: 0,
            stack_trace_should_pause: false,
            sender_agent_cluster_id: None,
            locked_to_sender_agent_cluster: false,
            file_system_access_tokens: Vec::new(),
        }
    }
}

/// The mojo calls that `CloneableMessage::ShallowClone()` makes: each call
/// clones one pending remote, and leaves the source as it was.
///
/// The C++ binds the source remote, calls `Clone()` on it, and unbinds it again.
/// That takes a remote out of the message and puts it back. The implementation
/// here does the same, and gives back the new pending remote.
pub trait PendingRemoteCloner {
    /// Clones a `blink::mojom::Blob` pending remote.
    fn clone_blob(&mut self, source: &mut PendingRemote<dyn Blob>) -> PendingRemote<dyn Blob>;

    /// Clones a `FileSystemAccessTransferToken` pending remote.
    fn clone_file_system_access_transfer_token(
        &mut self,
        source: &mut PendingRemote<dyn FileSystemAccessTransferToken>,
    ) -> PendingRemote<dyn FileSystemAccessTransferToken>;
}

impl CloneableMessage {
    /// `ShallowClone()`: a copy of the message whose pending remotes are cloned
    /// with `cloner`. The encoded bytes are copied. The blobs, the tokens and
    /// the agent cluster ID are cloned as in the C++. The other fields are not
    /// copied, as in the C++.
    pub fn shallow_clone(&mut self, cloner: &mut dyn PendingRemoteCloner) -> CloneableMessage {
        let mut clone = CloneableMessage {
            encoded_message: self.encoded_message.clone(),
            ..CloneableMessage::default()
        };
        for blob in &mut self.blobs {
            let cloned_blob = cloner.clone_blob(&mut blob.blob);
            clone.blobs.push(SerializedBlob {
                uuid: blob.uuid.clone(),
                content_type: blob.content_type.clone(),
                size: blob.size,
                blob: cloned_blob,
            });
        }
        for token in &mut self.file_system_access_tokens {
            let cloned_token = cloner.clone_file_system_access_transfer_token(token);
            clone.file_system_access_tokens.push(cloned_token);
        }
        clone.sender_agent_cluster_id = self.sender_agent_cluster_id;
        clone
    }

    /// `EnsureDataIsOwned()`: makes `owned_encoded_message` hold the bytes of
    /// `encoded_message`.
    ///
    /// The C++ returns early when the two already share memory. A Rust
    /// `Vec` cannot share memory, so the copy is always made, and the result
    /// holds the same bytes.
    pub fn ensure_data_is_owned(&mut self) {
        self.owned_encoded_message = self.encoded_message.clone();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::task::TaskQueue;
    use chromium_mojom::bindings::pipe;

    /// A pending remote whose receiving end is dropped, for the tests.
    fn pending<T: ?Sized + 'static>() -> PendingRemote<T> {
        let queue = TaskQueue::default();
        let (remote, _receiver) = pipe::<T>(&queue);
        remote
    }

    /// A cloner that counts its calls and gives back empty remotes.
    #[derive(Default)]
    struct CountingCloner {
        blob_calls: usize,
        token_calls: usize,
    }

    impl PendingRemoteCloner for CountingCloner {
        fn clone_blob(&mut self, _source: &mut PendingRemote<dyn Blob>) -> PendingRemote<dyn Blob> {
            self.blob_calls += 1;
            pending()
        }

        fn clone_file_system_access_transfer_token(
            &mut self,
            _source: &mut PendingRemote<dyn FileSystemAccessTransferToken>,
        ) -> PendingRemote<dyn FileSystemAccessTransferToken> {
            self.token_calls += 1;
            pending()
        }
    }

    #[test]
    fn shallow_clone_copies_the_bytes_and_clones_each_remote() {
        let mut message = CloneableMessage {
            encoded_message: vec![1, 2, 3],
            owned_encoded_message: vec![9],
            blobs: vec![SerializedBlob {
                uuid: "uuid".to_string(),
                content_type: "text/plain".to_string(),
                size: 3,
                blob: pending(),
            }],
            stack_trace_id: 7,
            file_system_access_tokens: vec![pending(), pending()],
            ..CloneableMessage::default()
        };
        let mut cloner = CountingCloner::default();
        let clone = message.shallow_clone(&mut cloner);
        assert_eq!(cloner.blob_calls, 1);
        assert_eq!(cloner.token_calls, 2);
        assert_eq!(clone.encoded_message, vec![1, 2, 3]);
        assert!(clone.owned_encoded_message.is_empty());
        assert_eq!(clone.blobs[0].uuid, "uuid");
        assert_eq!(clone.blobs[0].content_type, "text/plain");
        assert_eq!(clone.blobs[0].size, 3);
        assert_eq!(clone.file_system_access_tokens.len(), 2);
        assert_eq!(clone.stack_trace_id, 0);
        assert_eq!(message.blobs.len(), 1);
        assert_eq!(message.file_system_access_tokens.len(), 2);
    }

    #[test]
    fn ensure_data_is_owned_copies_the_encoded_bytes() {
        let mut message = CloneableMessage {
            encoded_message: vec![4, 5],
            ..CloneableMessage::default()
        };
        message.ensure_data_is_owned();
        assert_eq!(message.owned_encoded_message, vec![4, 5]);
        assert_eq!(message.encoded_message, vec![4, 5]);
    }
}
