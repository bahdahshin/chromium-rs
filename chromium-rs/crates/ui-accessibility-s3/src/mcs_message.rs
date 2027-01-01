// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `google_apis/gcm/base/mcs_message.{h,cc}`.
//!
//! An `MCSMessage` is a protocol message with its tag and its size. Copies
//! share the message. The C++ message is a `google::protobuf::MessageLite`,
//! which the stand-in types of `google-apis-youtube-music-s1` implement as
//! [`MessageLite`]. Those stand-ins have no wire encoding, so the byte size,
//! the serialization and the copy of a message are the trait [`McsWire`],
//! which the caller supplies.

use std::rc::Rc;

use google_apis_youtube_music_s1::mcs_proto::MessageLite;
use google_apis_youtube_music_s1::mcs_util::get_mcs_proto_tag;

/// The protobuf calls of a message: `ByteSizeLong`, `SerializeAsString` and
/// `New` with `CheckTypeAndMergeFrom`, which copies a message.
pub trait McsWire {
    /// `ByteSizeLong()`.
    fn byte_size_long(&self, message: &dyn MessageLite) -> usize;

    /// `SerializeAsString()`.
    fn serialize_as_string(&self, message: &dyn MessageLite) -> Vec<u8>;

    /// A copy of `message` of the same type, `New()` and
    /// `CheckTypeAndMergeFrom(message)`.
    fn clone_message(&self, message: &dyn MessageLite) -> Box<dyn MessageLite>;
}

/// `MCSMessage::Core`: the message that copies of an `MCSMessage` share.
struct Core {
    protobuf: Box<dyn MessageLite>,
}

/// `MCSMessage`.
#[derive(Clone, Default)]
pub struct MCSMessage {
    tag: u8,
    size: usize,
    core: Option<Rc<Core>>,
}

impl MCSMessage {
    /// `MCSMessage(protobuf)`: copies `protobuf`, and takes its tag from the
    /// message type.
    pub fn from_message(protobuf: &dyn MessageLite, wire: &dyn McsWire) -> Self {
        Self {
            tag: get_mcs_proto_tag(protobuf) as u8,
            size: wire.byte_size_long(protobuf),
            core: Some(Rc::new(Core {
                protobuf: wire.clone_message(protobuf),
            })),
        }
    }

    /// `MCSMessage(tag, protobuf)`: copies `protobuf`, with `tag`. The tag is
    /// checked against the message type in debug builds.
    pub fn with_tag(tag: u8, protobuf: &dyn MessageLite, wire: &dyn McsWire) -> Self {
        debug_assert_eq!(i32::from(tag), get_mcs_proto_tag(protobuf));
        Self {
            tag,
            size: wire.byte_size_long(protobuf),
            core: Some(Rc::new(Core {
                protobuf: wire.clone_message(protobuf),
            })),
        }
    }

    /// `MCSMessage(tag, std::move(protobuf))`: takes over `protobuf`, with
    /// `tag`. The tag is checked against the message type in debug builds.
    pub fn with_owned_tag(tag: u8, protobuf: Box<dyn MessageLite>, wire: &dyn McsWire) -> Self {
        debug_assert_eq!(i32::from(tag), get_mcs_proto_tag(protobuf.as_ref()));
        let size = wire.byte_size_long(protobuf.as_ref());
        Self {
            tag,
            size,
            core: Some(Rc::new(Core { protobuf })),
        }
    }

    /// `IsValid()`: false for a message made by `Default`.
    pub fn is_valid(&self) -> bool {
        self.core.is_some()
    }

    /// `tag()`.
    pub fn tag(&self) -> u8 {
        self.tag
    }

    /// `size()`: the byte size of the message when it was made.
    pub fn size(&self) -> usize {
        self.size
    }

    /// `SerializeAsString()`. `None` for a message that is not valid.
    pub fn serialize_as_string(&self, wire: &dyn McsWire) -> Option<Vec<u8>> {
        self.core
            .as_ref()
            .map(|core| wire.serialize_as_string(core.protobuf.as_ref()))
    }

    /// `GetProtobuf()`. `None` for a message that is not valid.
    pub fn get_protobuf(&self) -> Option<&dyn MessageLite> {
        self.core.as_ref().map(|core| core.protobuf.as_ref())
    }

    /// `CloneProtobuf()`: a copy of the message. `None` for a message that is
    /// not valid.
    pub fn clone_protobuf(&self, wire: &dyn McsWire) -> Option<Box<dyn MessageLite>> {
        self.core
            .as_ref()
            .map(|core| wire.clone_message(core.protobuf.as_ref()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use google_apis_youtube_music_s1::mcs_proto::LoginRequest;
    use google_apis_youtube_music_s1::mcs_util::{build_login_request, LOGIN_REQUEST_TAG};

    const ANDROID_ID: u64 = 12345;
    const SECRET: u64 = 54321;

    // The serialization of a login request is its debug text. Other message
    // types are written as their type name, which is enough for these tests.
    struct FakeWire;

    impl McsWire for FakeWire {
        fn byte_size_long(&self, message: &dyn MessageLite) -> usize {
            self.serialize_as_string(message).len()
        }

        fn serialize_as_string(&self, message: &dyn MessageLite) -> Vec<u8> {
            match message.as_any().downcast_ref::<LoginRequest>() {
                Some(request) => format!("{request:?}").into_bytes(),
                None => message.type_name().as_bytes().to_vec(),
            }
        }

        fn clone_message(&self, message: &dyn MessageLite) -> Box<dyn MessageLite> {
            let request = message
                .as_any()
                .downcast_ref::<LoginRequest>()
                .expect("the fake wire only copies login requests");
            Box::new(request.clone())
        }
    }

    fn login_request() -> LoginRequest {
        build_login_request(ANDROID_ID, SECRET, "")
    }

    #[test]
    fn invalid() {
        let message = MCSMessage::default();
        assert!(!message.is_valid());
        assert!(message.get_protobuf().is_none());
    }

    #[test]
    fn init_infer_tag() {
        let wire = FakeWire;
        let request = login_request();
        let message = MCSMessage::from_message(&request, &wire);
        assert!(message.is_valid());
        assert_eq!(LOGIN_REQUEST_TAG, message.tag());
        assert_eq!(wire.byte_size_long(&request), message.size());
        assert_eq!(
            Some(wire.serialize_as_string(&request)),
            message.serialize_as_string(&wire)
        );
        let protobuf = message.get_protobuf().expect("message is valid");
        assert_eq!(
            wire.serialize_as_string(&request),
            wire.serialize_as_string(protobuf)
        );
        let clone = message.clone_protobuf(&wire).expect("message is valid");
        assert_eq!(
            wire.serialize_as_string(&request),
            wire.serialize_as_string(clone.as_ref())
        );
    }

    #[test]
    fn init_with_tag() {
        let wire = FakeWire;
        let request = login_request();
        let message = MCSMessage::with_tag(LOGIN_REQUEST_TAG, &request, &wire);
        assert!(message.is_valid());
        assert_eq!(LOGIN_REQUEST_TAG, message.tag());
        assert_eq!(wire.byte_size_long(&request), message.size());
        assert_eq!(
            Some(wire.serialize_as_string(&request)),
            message.serialize_as_string(&wire)
        );
        let clone = message.clone_protobuf(&wire).expect("message is valid");
        assert_eq!(
            wire.serialize_as_string(&request),
            wire.serialize_as_string(clone.as_ref())
        );
    }

    #[test]
    fn init_pass_ownership() {
        let wire = FakeWire;
        let request = login_request();
        let message =
            MCSMessage::with_owned_tag(LOGIN_REQUEST_TAG, Box::new(request.clone()), &wire);
        assert!(message.is_valid());
        assert_eq!(LOGIN_REQUEST_TAG, message.tag());
        assert_eq!(wire.byte_size_long(&request), message.size());
        assert_eq!(
            Some(wire.serialize_as_string(&request)),
            message.serialize_as_string(&wire)
        );
        let clone = message.clone_protobuf(&wire).expect("message is valid");
        assert_eq!(
            wire.serialize_as_string(&request),
            wire.serialize_as_string(clone.as_ref())
        );
    }
}
