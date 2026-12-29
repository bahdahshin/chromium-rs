// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/protocol/attachment_metadata.h` and `.cc`.
//!
//! ## Differences from the C++
//!
//! - `EstimateMemoryUsage` of a temporary blob ID is its capacity, and of a
//!   committed attachment ID its length, since the ID is seen only through
//!   `value()`. C++ adds one byte to a heap string and gives 0 for a string that
//!   is stored inline (the short string optimisation), which depends on the
//!   standard library. So the value can differ from C++.
//! - `PrintTo` is the [`std::fmt::Display`] implementation.

use std::fmt;

use chromium_proto::components::sync::protocol::attachment::{Attachment, Attachment_BlobRefOneof};
use components_sync_s4::base::attachment_id::AttachmentId;

/// The temporary blob ID of a new attachment. C++ `TemporaryBlobId`.
#[derive(Clone, Debug, PartialEq, Eq)]
struct TemporaryBlobId(String);

/// `BlobRef`: either a temporary blob ID or a committed attachment ID.
#[derive(Clone, Debug, PartialEq, Eq)]
enum BlobRef {
    TemporaryBlobId(TemporaryBlobId),
    AttachmentId(AttachmentId),
}

/// `AttachmentMetadata`: metadata of a blob attachment that a Sync entity refers
/// to. It is either a new upload, identified by a temporary blob ID, or a
/// committed attachment, identified by a server-assigned ID.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AttachmentMetadata {
    blob_ref: BlobRef,
}

impl AttachmentMetadata {
    /// `ForNew`: a new attachment with a non-empty temporary blob ID, ready to
    /// be committed to the Sync server.
    ///
    /// # Panics
    ///
    /// If `temporary_blob_id` is empty (`CHECK`).
    pub fn for_new(temporary_blob_id: String) -> Self {
        assert!(!temporary_blob_id.is_empty(), "temporary blob ID is empty");
        Self {
            blob_ref: BlobRef::TemporaryBlobId(TemporaryBlobId(temporary_blob_id)),
        }
    }

    /// `FromProto`: the metadata of `proto`. Returns `None` if `proto` has neither
    /// a non-empty temporary blob ID nor a non-empty attachment ID.
    pub fn from_proto(proto: &Attachment) -> Option<Self> {
        match &proto.blob_ref {
            Some(Attachment_BlobRefOneof::TemporaryBlobId(id)) => {
                if id.is_empty() {
                    return None;
                }
                Some(Self {
                    blob_ref: BlobRef::TemporaryBlobId(TemporaryBlobId(id.clone())),
                })
            }
            Some(Attachment_BlobRefOneof::AttachmentId(id)) => {
                if id.is_empty() {
                    return None;
                }
                Some(Self {
                    blob_ref: BlobRef::AttachmentId(AttachmentId::new(id.clone())),
                })
            }
            None => None,
        }
    }

    /// `GetTemporaryBlobId`: the temporary blob ID of a new upload, or `None` if
    /// this refers to a committed attachment.
    pub fn get_temporary_blob_id(&self) -> Option<&str> {
        match &self.blob_ref {
            BlobRef::TemporaryBlobId(id) => Some(&id.0),
            BlobRef::AttachmentId(_) => None,
        }
    }

    /// `GetAttachmentId`: the server-assigned ID of a committed attachment, or
    /// `None` if this carries a temporary blob ID.
    pub fn get_attachment_id(&self) -> Option<&AttachmentId> {
        match &self.blob_ref {
            BlobRef::TemporaryBlobId(_) => None,
            BlobRef::AttachmentId(id) => Some(id),
        }
    }

    /// `ToProto`: the protocol buffer of this metadata.
    pub fn to_proto(&self) -> Attachment {
        let blob_ref = match &self.blob_ref {
            BlobRef::TemporaryBlobId(id) => Attachment_BlobRefOneof::TemporaryBlobId(id.0.clone()),
            BlobRef::AttachmentId(id) => {
                Attachment_BlobRefOneof::AttachmentId(id.value().to_owned())
            }
        };
        Attachment {
            blob_ref: Some(blob_ref),
            ..Attachment::default()
        }
    }

    /// `EstimateMemoryUsage`: the capacity of the ID string. See the module
    /// documentation for the difference from C++.
    pub fn estimate_memory_usage(&self) -> usize {
        match &self.blob_ref {
            BlobRef::TemporaryBlobId(id) => id.0.capacity(),
            BlobRef::AttachmentId(id) => id.value().len(),
        }
    }
}

/// `PrintTo`: `{ temporary_blob_id: '...' }` or `{ attachment_id: '...' }`.
impl fmt::Display for AttachmentMetadata {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.blob_ref {
            BlobRef::TemporaryBlobId(id) => {
                write!(f, "{{ temporary_blob_id: '{}' }}", id.0)
            }
            BlobRef::AttachmentId(id) => {
                write!(f, "{{ attachment_id: '{}' }}", id.value())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use chromium_proto::components::sync::protocol::attachment::{
        Attachment, Attachment_BlobRefOneof,
    };
    use components_sync_s4::base::attachment_id::AttachmentId;

    use super::*;

    fn proto_with_temporary_blob_id(id: &str) -> Attachment {
        Attachment {
            blob_ref: Some(Attachment_BlobRefOneof::TemporaryBlobId(id.to_owned())),
            ..Attachment::default()
        }
    }

    fn proto_with_attachment_id(id: &str) -> Attachment {
        Attachment {
            blob_ref: Some(Attachment_BlobRefOneof::AttachmentId(id.to_owned())),
            ..Attachment::default()
        }
    }

    // Verifies round-tripping a new attachment carrying `temporary_blob_id`.
    #[test]
    fn from_and_to_proto_with_temporary_blob_id() {
        let proto = proto_with_temporary_blob_id("temp_blob_123");
        let metadata = AttachmentMetadata::from_proto(&proto).unwrap();
        assert_eq!(metadata.get_temporary_blob_id(), Some("temp_blob_123"));
        assert_eq!(metadata.get_attachment_id(), None);
        assert_eq!(
            metadata,
            AttachmentMetadata::for_new("temp_blob_123".to_owned())
        );
        assert_eq!(metadata.to_proto(), proto);
    }

    // Verifies round-tripping a committed attachment carrying `attachment_id`.
    #[test]
    fn from_and_to_proto_with_attachment_id() {
        let proto = proto_with_attachment_id("attachment_id_123");
        let metadata = AttachmentMetadata::from_proto(&proto).unwrap();
        assert_eq!(metadata.get_temporary_blob_id(), None);
        assert_eq!(
            metadata.get_attachment_id(),
            Some(&AttachmentId::new("attachment_id_123".to_owned()))
        );
        assert_eq!(metadata.to_proto(), proto);
    }

    // Verifies that `from_proto` returns `None` when neither blob reference is
    // populated with a non-empty value.
    #[test]
    fn from_proto_returns_none_when_unset_or_empty() {
        assert_eq!(AttachmentMetadata::from_proto(&Attachment::default()), None);
        assert_eq!(
            AttachmentMetadata::from_proto(&proto_with_temporary_blob_id("")),
            None
        );
        assert_eq!(
            AttachmentMetadata::from_proto(&proto_with_attachment_id("")),
            None
        );
    }

    // Verifies that equality distinguishes a `temporary_blob_id` from an
    // `attachment_id` even when they carry the same string value.
    #[test]
    fn equality_distinguishes_blob_ref_types() {
        let existing =
            AttachmentMetadata::from_proto(&proto_with_attachment_id("same_id")).unwrap();
        assert_ne!(AttachmentMetadata::for_new("same_id".to_owned()), existing);
    }

    #[test]
    fn print_to_names_the_blob_ref() {
        let temporary = AttachmentMetadata::for_new("t1".to_owned());
        assert_eq!(temporary.to_string(), "{ temporary_blob_id: 't1' }");
        let committed = AttachmentMetadata::from_proto(&proto_with_attachment_id("a1")).unwrap();
        assert_eq!(committed.to_string(), "{ attachment_id: 'a1' }");
    }

    #[test]
    #[should_panic]
    fn for_new_rejects_empty_id() {
        let _ = AttachmentMetadata::for_new(String::new());
    }
}
