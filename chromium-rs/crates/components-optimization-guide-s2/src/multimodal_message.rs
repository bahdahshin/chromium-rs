// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/model_execution/multimodal_message.h`
//! and `multimodal_message.cc`.
//!
//! A [`MultimodalMessage`] is a protocol buffer message with extra data for its
//! fields: images for media fields, audio for media fields, the set of pending
//! fields, and the overlays of nested and repeated message fields.
//!
//! The C++ code reads and writes the message through generic protobuf
//! reflection (`GetProtoValue`, `SetProtoField`, `GetProtoMutableMessage` and
//! the other descriptor functions of `on_device_model_execution_proto_descriptors.h`).
//! That is the trait [`MultimodalProto`]: the caller implements it for its
//! message type. Images are [`third_party_api::skia::Bitmap`]. Audio is the type
//! parameter `A`, because `ml::AudioBuffer` has no port in the tree.

use std::collections::{BTreeMap, BTreeSet};

use chromium_proto::components::optimization_guide::proto::descriptors::{ProtoField, Value};
use third_party_api::skia::Bitmap;

use crate::on_device_model_execution_proto_status::ProtoStatus;

/// `MultimodalType`: the kind of data stored for a field of a multimodal
/// message.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MultimodalType {
    /// No multimodal data.
    None = 0,
    /// An image.
    Image = 1,
    /// Audio data.
    Audio = 2,
}

/// The type name of the media message that holds the data of a media field.
const MEDIA_TYPE_NAME: &str = "optimization_guide.proto.Media";

/// The calls that `MultimodalMessage` makes on a protocol buffer message
/// (`google::protobuf::MessageLite`), and the descriptor functions of
/// `on_device_model_execution_proto_descriptors.h`.
///
/// Field tags are the proto field numbers. A `ProtoField` is a path of tags,
/// and the last tag is the field itself.
pub trait MultimodalProto: Sized {
    /// `GetTypeName()`: the full name of the message type.
    fn type_name(&self) -> &str;

    /// `New()`: a new empty message of the same type.
    fn new_empty(&self) -> Self;

    /// `CheckTypeAndMergeFrom()`: merges `other` into `self`, as protobuf
    /// `MergeFrom` does.
    ///
    /// # Panics
    ///
    /// Panics if the two messages have different types, as the protobuf CHECK
    /// does.
    fn check_type_and_merge_from(&mut self, other: &Self);

    /// `GetProtoValue`: the value of `proto_field` in this message. Returns
    /// `None` when the field does not exist or its type has no `Value`.
    fn proto_value(&self, proto_field: &ProtoField) -> Option<Value>;

    /// `GetProtoMessage`: the singular message field `tag`, or `None` if the
    /// tag is not a message field.
    fn proto_message(&self, tag: i32) -> Option<&Self>;

    /// `GetProtoMutableMessage`: the singular message field `tag`, or `None` if
    /// the tag is not a message field.
    fn proto_mutable_message(&mut self, tag: i32) -> Option<&mut Self>;

    /// `GetProtoRepeatedSize`: the number of elements of the repeated message
    /// field `tag`. Zero if the tag is not such a field.
    fn proto_repeated_size(&self, tag: i32) -> usize;

    /// `GetProtoMutableRepeatedMessage` on a shared message: element `offset`
    /// of the repeated message field `tag`.
    fn proto_repeated_message(&self, tag: i32, offset: usize) -> Option<&Self>;

    /// `GetProtoMutableRepeatedMessage`: element `offset` of the repeated
    /// message field `tag`.
    fn proto_mutable_repeated_message(&mut self, tag: i32, offset: usize) -> Option<&mut Self>;

    /// `AddProtoMessage`: appends an empty message to the repeated message
    /// field `tag`. Returns the number of elements afterwards, or zero if the
    /// field or the message is not supported.
    fn add_proto_message(&mut self, tag: i32) -> usize;

    /// `SetProtoField`: sets the string field `tag` to `value`.
    fn set_proto_field(&mut self, tag: i32, value: &str) -> ProtoStatus;
}

/// The tags of a `ProtoField`, in order.
fn field_tags(proto_field: &ProtoField) -> Vec<i32> {
    proto_field
        .proto_descriptors
        .iter()
        .map(|descriptor| descriptor.tag_number)
        .collect()
}

/// Splits a field path into its leaf tag and the tags before it.
///
/// # Panics
///
/// Panics if the path is empty.
fn split_leaf(tags: &[i32]) -> (i32, &[i32]) {
    match tags.split_last() {
        Some((leaf, prefix)) => (*leaf, prefix),
        None => panic!("a proto field must have at least one tag"),
    }
}

/// Stores extra information associated with a proto message's fields.
///
/// `MultimodalMessageData` in C++.
#[derive(Clone, Debug)]
pub struct MultimodalMessageData<A> {
    /// Which fields are currently marked pending.
    pub pending: BTreeSet<i32>,
    /// Images stored for fields of the message.
    pub images: BTreeMap<i32, Bitmap>,
    /// Audio data for fields of the message.
    pub audio: BTreeMap<i32, A>,
    /// Overlay data for singular message fields.
    pub nested: BTreeMap<i32, MultimodalMessageData<A>>,
    /// Overlay data for repeated message fields.
    pub repeated: BTreeMap<i32, RepeatedMultimodalMessageData<A>>,
}

impl<A> Default for MultimodalMessageData<A> {
    fn default() -> Self {
        Self {
            pending: BTreeSet::new(),
            images: BTreeMap::new(),
            audio: BTreeMap::new(),
            nested: BTreeMap::new(),
            repeated: BTreeMap::new(),
        }
    }
}

/// Stores extra information associated with a repeated field's messages.
///
/// `RepeatedMultimodalMessageData` in C++.
#[derive(Clone, Debug)]
pub struct RepeatedMultimodalMessageData<A> {
    /// Overlays for each element of the repeated field. May be shorter than
    /// the field, which is the case when elements were added by an initial
    /// message or by a merge.
    pub overlays: Vec<MultimodalMessageData<A>>,
    /// Whether more data may be added to this field later.
    pub incomplete: bool,
}

impl<A> Default for RepeatedMultimodalMessageData<A> {
    fn default() -> Self {
        Self {
            overlays: Vec::new(),
            incomplete: false,
        }
    }
}

/// A mutable view of a `MultimodalMessage` (or a submessage of it).
///
/// `MultimodalMessageEditView` in C++.
pub struct MultimodalMessageEditView<'a, M, A> {
    message: &'a mut M,
    overlay: &'a mut MultimodalMessageData<A>,
}

impl<'a, M, A> MultimodalMessageEditView<'a, M, A> {
    /// A view of `message` with its overlay `overlay`.
    pub fn new(message: &'a mut M, overlay: &'a mut MultimodalMessageData<A>) -> Self {
        Self { message, overlay }
    }
}

impl<'a, M: MultimodalProto, A> MultimodalMessageEditView<'a, M, A> {
    /// Marks a field as pending, or clears the mark if `pending` is false.
    pub fn mark_pending(&mut self, tag: i32, pending: bool) {
        if pending {
            self.overlay.pending.insert(tag);
        } else {
            self.overlay.pending.remove(&tag);
        }
    }

    /// Sets a string field value.
    ///
    /// # Panics
    ///
    /// Panics if `SetProtoField` fails, as the C++ CHECK does.
    pub fn set_string(&mut self, tag: i32, value: &str) {
        let status = self.message.set_proto_field(tag, value);
        assert_eq!(status, ProtoStatus::Ok, "SetProtoField failed");
    }

    /// Sets a media field to an image.
    ///
    /// # Panics
    ///
    /// Panics if the field is not a message field, or if that message is not
    /// a `Media` message.
    pub fn set_image(&mut self, tag: i32, value: Bitmap) {
        self.check_media_field(tag);
        self.overlay.images.insert(tag, value);
    }

    /// Sets a media field to audio data.
    ///
    /// # Panics
    ///
    /// Panics if the field is not a message field, or if that message is not
    /// a `Media` message.
    pub fn set_audio(&mut self, tag: i32, value: A) {
        self.check_media_field(tag);
        self.overlay.audio.insert(tag, value);
    }

    /// Checks that `tag` is a field whose message has the `Media` type.
    fn check_media_field(&mut self, tag: i32) {
        let Some(nested) = self.message.proto_mutable_message(tag) else {
            panic!("tag {tag} is not a message field");
        };
        assert_eq!(nested.type_name(), MEDIA_TYPE_NAME);
    }

    /// Retrieves the overlay of a message field, creating it if needed.
    ///
    /// # Panics
    ///
    /// Panics if `tag` is not a singular message field.
    pub fn get_mutable_message(self, tag: i32) -> MultimodalMessageEditView<'a, M, A> {
        let Self { message, overlay } = self;
        let Some(nested) = message.proto_mutable_message(tag) else {
            panic!("tag {tag} is not a message field");
        };
        MultimodalMessageEditView {
            message: nested,
            overlay: overlay.nested.entry(tag).or_default(),
        }
    }

    /// Retrieves the overlay of a repeated field, creating it if needed.
    pub fn mutable_repeated_field(self, tag: i32) -> RepeatedMultimodalMessageEditView<'a, M, A> {
        let Self { message, overlay } = self;
        RepeatedMultimodalMessageEditView {
            parent: message,
            tag,
            overlay: overlay.repeated.entry(tag).or_default(),
        }
    }

    /// Merges the data of `other` into this message.
    ///
    /// # Panics
    ///
    /// Panics if the types differ.
    pub fn check_type_and_merge_from(&mut self, other: &M) {
        self.message.check_type_and_merge_from(other);
    }
}

/// An immutable view of a `MultimodalMessage` (or a submessage of it).
///
/// `MultimodalMessageReadView` in C++. It is a shared reference, so it can be
/// copied.
pub struct MultimodalMessageReadView<'a, M, A> {
    message: &'a M,
    /// The overlay data. `None` if there is no overlay for this message.
    overlay: Option<&'a MultimodalMessageData<A>>,
}

impl<M, A> Clone for MultimodalMessageReadView<'_, M, A> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<M, A> Copy for MultimodalMessageReadView<'_, M, A> {}

impl<'a, M, A> MultimodalMessageReadView<'a, M, A> {
    /// A view of `message` with its overlay `overlay`, which is `None` if the
    /// message has no overlay.
    pub fn new(message: &'a M, overlay: Option<&'a MultimodalMessageData<A>>) -> Self {
        Self { message, overlay }
    }

    /// A view of `message` without an overlay.
    pub fn without_overlay(message: &'a M) -> Self {
        Self {
            message,
            overlay: None,
        }
    }
}

impl<'a, M: MultimodalProto, A> MultimodalMessageReadView<'a, M, A> {
    /// The type name of the underlying message.
    pub fn get_type_name(self) -> &'a str {
        self.message.type_name()
    }

    /// Whether the field or any of its parents is marked pending.
    ///
    /// # Panics
    ///
    /// Panics if the field path is empty.
    pub fn is_pending(self, proto_field: &ProtoField) -> bool {
        let tags = field_tags(proto_field);
        let (leaf, prefix) = split_leaf(&tags);
        let mut parent = self;
        for &tag in prefix {
            let Some(overlay) = parent.overlay else {
                return false;
            };
            if overlay.pending.contains(&tag) {
                return true;
            }
            match parent.get_nested(tag) {
                Some(next) => parent = next,
                None => return false,
            }
        }
        parent
            .overlay
            .is_some_and(|overlay| overlay.pending.contains(&leaf))
    }

    /// The kind of multimodal data stored for a field.
    ///
    /// # Panics
    ///
    /// Panics if the field path is empty.
    pub fn get_multimodal_type(self, proto_field: &ProtoField) -> MultimodalType {
        let tags = field_tags(proto_field);
        let (leaf, prefix) = split_leaf(&tags);
        let Some(parent) = self.get_enclosing_message(prefix) else {
            return MultimodalType::None;
        };
        // A message without an overlay has no media data, so this returns
        // `None`.
        let Some(overlay) = parent.overlay else {
            return MultimodalType::None;
        };
        if overlay.images.contains_key(&leaf) {
            MultimodalType::Image
        } else if overlay.audio.contains_key(&leaf) {
            MultimodalType::Audio
        } else {
            MultimodalType::None
        }
    }

    /// The image stored for a field, if any.
    ///
    /// # Panics
    ///
    /// Panics if the field path is empty.
    pub fn get_image(self, proto_field: &ProtoField) -> Option<&'a Bitmap> {
        let tags = field_tags(proto_field);
        let (leaf, prefix) = split_leaf(&tags);
        let parent = self.get_enclosing_message(prefix)?;
        parent.overlay?.images.get(&leaf)
    }

    /// The audio data stored for a field, if any.
    ///
    /// # Panics
    ///
    /// Panics if the field path is empty.
    pub fn get_audio(self, proto_field: &ProtoField) -> Option<&'a A> {
        let tags = field_tags(proto_field);
        let (leaf, prefix) = split_leaf(&tags);
        let parent = self.get_enclosing_message(prefix)?;
        parent.overlay?.audio.get(&leaf)
    }

    /// The value of a field of the message.
    pub fn get_value(self, proto_field: &ProtoField) -> Option<Value> {
        self.message.proto_value(proto_field)
    }

    /// A view of a repeated message field.
    ///
    /// # Panics
    ///
    /// Panics if the field path is empty.
    pub fn get_repeated(
        self,
        proto_field: &ProtoField,
    ) -> Option<RepeatedMultimodalMessageReadView<'a, M, A>> {
        let tags = field_tags(proto_field);
        let (leaf, prefix) = split_leaf(&tags);
        let parent = self.get_enclosing_message(prefix)?;
        let overlay = parent.overlay.and_then(|o| o.repeated.get(&leaf));
        Some(RepeatedMultimodalMessageReadView {
            parent: parent.message,
            tag: leaf,
            overlay,
        })
    }

    /// The view of a singular message field, or `None` if `tag` is not one.
    fn get_nested(self, tag: i32) -> Option<Self> {
        let child = self.message.proto_message(tag)?;
        let overlay = self.overlay.and_then(|o| o.nested.get(&tag));
        Some(Self {
            message: child,
            overlay,
        })
    }

    /// The view that holds the field of the path `prefix`, which is the path
    /// without its last tag.
    fn get_enclosing_message(self, prefix: &[i32]) -> Option<Self> {
        let mut parent = self;
        for &tag in prefix {
            parent = parent.get_nested(tag)?;
        }
        Some(parent)
    }
}

/// A mutable view of a repeated field of a `MultimodalMessage`.
///
/// `RepeatedMultimodalMessageEditView` in C++.
pub struct RepeatedMultimodalMessageEditView<'a, M, A> {
    parent: &'a mut M,
    tag: i32,
    overlay: &'a mut RepeatedMultimodalMessageData<A>,
}

impl<'a, M, A> RepeatedMultimodalMessageEditView<'a, M, A> {
    /// A view of the field `tag` of `parent` with its overlay `overlay`.
    pub fn new(
        parent: &'a mut M,
        tag: i32,
        overlay: &'a mut RepeatedMultimodalMessageData<A>,
    ) -> Self {
        Self {
            parent,
            tag,
            overlay,
        }
    }
}

impl<'a, M: MultimodalProto, A> RepeatedMultimodalMessageEditView<'a, M, A> {
    /// Adds an empty message to the field.
    ///
    /// # Panics
    ///
    /// Panics if the field or its message is not supported, as the C++ CHECK
    /// does.
    pub fn add(self) -> MultimodalMessageEditView<'a, M, A> {
        let new_size = self.parent.add_proto_message(self.tag);
        assert!(new_size > 0, "AddProtoMessage: unsupported field");
        self.get(new_size - 1)
    }

    /// Adds a message to the field and merges `initial_message` into it.
    ///
    /// # Panics
    ///
    /// Panics as [`Self::add`] does, or if the types differ.
    pub fn add_with_initial_message(
        self,
        initial_message: &M,
    ) -> MultimodalMessageEditView<'a, M, A> {
        let mut result = self.add();
        result.check_type_and_merge_from(initial_message);
        result
    }

    /// Gets a previously added message.
    ///
    /// # Panics
    ///
    /// Panics if element `n` does not exist.
    pub fn get(self, n: usize) -> MultimodalMessageEditView<'a, M, A> {
        let Self {
            parent,
            tag,
            overlay,
        } = self;
        let Some(message) = parent.proto_mutable_repeated_message(tag, n) else {
            panic!("element {n} of repeated field {tag} does not exist");
        };
        // The overlays may be shorter than the field, when elements were added
        // by an initial message or by a merge. The missing ones get defaults.
        if n >= overlay.overlays.len() {
            overlay
                .overlays
                .resize_with(n + 1, MultimodalMessageData::default);
        }
        let Some(element) = overlay.overlays.get_mut(n) else {
            panic!("overlay {n} is missing");
        };
        MultimodalMessageEditView {
            message,
            overlay: element,
        }
    }

    /// Marks the field as incomplete, or complete again.
    pub fn mark_incomplete(&mut self, incomplete: bool) {
        self.overlay.incomplete = incomplete;
    }
}

/// An immutable view of a repeated field of a `MultimodalMessage`.
///
/// `RepeatedMultimodalMessageReadView` in C++. It is a shared reference, so it
/// can be copied.
pub struct RepeatedMultimodalMessageReadView<'a, M, A> {
    parent: &'a M,
    tag: i32,
    /// The overlay data for the elements. `None` if there is no overlay data.
    overlay: Option<&'a RepeatedMultimodalMessageData<A>>,
}

impl<M, A> Clone for RepeatedMultimodalMessageReadView<'_, M, A> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<M, A> Copy for RepeatedMultimodalMessageReadView<'_, M, A> {}

impl<'a, M, A> RepeatedMultimodalMessageReadView<'a, M, A> {
    /// A view of the field `tag` of `parent` with its overlay `overlay`, which
    /// is `None` if there is no overlay data.
    pub fn new(
        parent: &'a M,
        tag: i32,
        overlay: Option<&'a RepeatedMultimodalMessageData<A>>,
    ) -> Self {
        Self {
            parent,
            tag,
            overlay,
        }
    }
}

impl<'a, M: MultimodalProto, A> RepeatedMultimodalMessageReadView<'a, M, A> {
    /// The number of elements in the field.
    pub fn size(self) -> usize {
        self.parent.proto_repeated_size(self.tag)
    }

    /// A view of element `n` of the field.
    ///
    /// # Panics
    ///
    /// Panics if element `n` does not exist.
    pub fn get(self, n: usize) -> MultimodalMessageReadView<'a, M, A> {
        let Some(message) = self.parent.proto_repeated_message(self.tag, n) else {
            panic!("element {n} of repeated field {} does not exist", self.tag);
        };
        // Without an overlay, or past its end, the element was added by an
        // initial message or by a merge, and has no overlay.
        let overlay = self.overlay.and_then(|o| o.overlays.get(n));
        MultimodalMessageReadView { message, overlay }
    }

    /// Whether the list was marked incomplete.
    pub fn is_incomplete(self) -> bool {
        self.overlay.is_some_and(|o| o.incomplete)
    }
}

/// Clears the pending marks and the incomplete marks of an overlay, recursively.
fn clear_pending<A>(data: &mut MultimodalMessageData<A>) {
    data.pending.clear();
    for nested in data.nested.values_mut() {
        clear_pending(nested);
    }
    for repeated in data.repeated.values_mut() {
        repeated.incomplete = false;
        for item in &mut repeated.overlays {
            clear_pending(item);
        }
    }
}

/// An object for building messages where fields can have associated media
/// data.
///
/// `MultimodalMessage` in C++. The default message has no protobuf message
/// yet, as in C++ the message pointer is null.
pub struct MultimodalMessage<M, A> {
    message: Option<M>,
    overlay: MultimodalMessageData<A>,
}

impl<M, A> Default for MultimodalMessage<M, A> {
    fn default() -> Self {
        Self {
            message: None,
            overlay: MultimodalMessageData::default(),
        }
    }
}

impl<M: MultimodalProto, A> MultimodalMessage<M, A> {
    /// A message that starts with the data of `initial_message`.
    pub fn from_initial_message(initial_message: &M) -> Self {
        let mut message = initial_message.new_empty();
        message.check_type_and_merge_from(initial_message);
        Self {
            message: Some(message),
            overlay: MultimodalMessageData::default(),
        }
    }

    /// A copy of this message.
    ///
    /// This is `Clone()` in C++. It is not the Rust `Clone` trait, because
    /// the C++ copies the protobuf message by merging it into a new one.
    pub fn clone_message(&self) -> Self
    where
        A: Clone,
    {
        let mut result = match &self.message {
            Some(message) => Self::from_initial_message(message),
            None => Self::default(),
        };
        result.overlay = self.overlay.clone();
        result
    }

    /// A new message with the data of `other` merged into this one. The
    /// pending marks are cleared in the result.
    pub fn merge(&self, other: &M) -> Self
    where
        A: Clone,
    {
        if self.message.is_none() {
            return Self::from_initial_message(other);
        }
        let mut result = self.clone_message();
        clear_pending(&mut result.overlay);
        result.edit().check_type_and_merge_from(other);
        result
    }

    /// The message with all media fields converted to proto.
    ///
    /// # Panics
    ///
    /// Panics if the message is the default one, which has no protobuf message.
    pub fn build_proto_message(&self) -> &M {
        // The media fields are not converted to proto here, as in the C++ code.
        self.proto()
    }

    /// The mutable view of the message.
    ///
    /// # Panics
    ///
    /// Panics if the message is the default one, which has no protobuf message.
    pub fn edit(&mut self) -> MultimodalMessageEditView<'_, M, A> {
        let Self { message, overlay } = self;
        let Some(message) = message.as_mut() else {
            panic!("the message has no protobuf message");
        };
        MultimodalMessageEditView { message, overlay }
    }

    /// The immutable view of the message.
    ///
    /// # Panics
    ///
    /// Panics if the message is the default one, which has no protobuf message.
    pub fn read(&self) -> MultimodalMessageReadView<'_, M, A> {
        MultimodalMessageReadView {
            message: self.proto(),
            overlay: Some(&self.overlay),
        }
    }

    /// The type name of the message.
    ///
    /// # Panics
    ///
    /// Panics if the message is the default one, which has no protobuf message.
    pub fn get_type_name(&self) -> &str {
        self.proto().type_name()
    }

    /// The protobuf message.
    ///
    /// # Panics
    ///
    /// Panics if the message is the default one, which has no protobuf message.
    fn proto(&self) -> &M {
        let Some(message) = self.message.as_ref() else {
            panic!("the message has no protobuf message");
        };
        message
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used, clippy::indexing_slicing)]
mod message_tests {
    use chromium_proto::components::optimization_guide::proto::descriptors::{
        ProtoDescriptor, Value, Value_TypeOneof,
    };
    use third_party_api::skia::{Bitmap, ImageInfo};

    use super::*;

    /// A stand-in for the `ExampleForTesting` messages of
    /// `components/optimization_guide/proto/features/example_for_testing.proto`
    /// (`ExampleForTestingRequest`, `ExampleForTestingMessage` and `Media`).
    /// The tag numbers are those of the proto file.
    #[derive(Clone, Debug, PartialEq)]
    enum TestProto {
        Request {
            bool_value: bool,
            string_value: String,
            enum_value: i32,
            nested1: Box<TestProto>,
            nested2: Box<TestProto>,
            repeated_field: Vec<TestProto>,
        },
        Message {
            bool_value: bool,
            string_value: String,
            enum_value: i32,
            media: Box<TestProto>,
        },
        Media,
    }

    const REQUEST_TYPE: &str = "optimization_guide.proto.ExampleForTestingRequest";
    const MESSAGE_TYPE: &str = "optimization_guide.proto.ExampleForTestingMessage";

    const BOOL_VALUE: i32 = 1;
    const STRING_VALUE: i32 = 2;
    const ENUM_VALUE: i32 = 3;
    const NESTED1: i32 = 4;
    const NESTED2: i32 = 5;
    const REPEATED_FIELD: i32 = 6;
    /// `ExampleForTestingMessage::kMediaFieldNumber`.
    const MEDIA: i32 = 4;

    fn message() -> TestProto {
        TestProto::Message {
            bool_value: false,
            string_value: String::new(),
            enum_value: 0,
            media: Box::new(TestProto::Media),
        }
    }

    fn request() -> TestProto {
        TestProto::Request {
            bool_value: false,
            string_value: String::new(),
            enum_value: 0,
            nested1: Box::new(message()),
            nested2: Box::new(message()),
            repeated_field: Vec::new(),
        }
    }

    impl TestProto {
        fn with_bool(mut self, value: bool) -> Self {
            match &mut self {
                TestProto::Request { bool_value, .. } | TestProto::Message { bool_value, .. } => {
                    *bool_value = value
                }
                TestProto::Media => {}
            }
            self
        }

        fn with_string(mut self, value: &str) -> Self {
            match &mut self {
                TestProto::Request { string_value, .. }
                | TestProto::Message { string_value, .. } => *string_value = value.to_string(),
                TestProto::Media => {}
            }
            self
        }

        fn with_enum(mut self, value: i32) -> Self {
            match &mut self {
                TestProto::Request { enum_value, .. } | TestProto::Message { enum_value, .. } => {
                    *enum_value = value
                }
                TestProto::Media => {}
            }
            self
        }

        fn with_nested1(mut self, value: TestProto) -> Self {
            if let TestProto::Request { nested1, .. } = &mut self {
                **nested1 = value;
            }
            self
        }

        fn with_repeated(mut self, value: TestProto) -> Self {
            if let TestProto::Request { repeated_field, .. } = &mut self {
                repeated_field.push(value);
            }
            self
        }

        /// The value of a scalar field with tag `tag`.
        fn scalar(&self, tag: i32) -> Option<Value> {
            let (bool_value, string_value, enum_value) = match self {
                TestProto::Request {
                    bool_value,
                    string_value,
                    enum_value,
                    ..
                }
                | TestProto::Message {
                    bool_value,
                    string_value,
                    enum_value,
                    ..
                } => (*bool_value, string_value.clone(), *enum_value),
                TestProto::Media => return None,
            };
            let r#type = match tag {
                BOOL_VALUE => Value_TypeOneof::BooleanValue(bool_value),
                STRING_VALUE => Value_TypeOneof::StringValue(string_value),
                ENUM_VALUE => Value_TypeOneof::Int32Value(enum_value),
                _ => return None,
            };
            Some(Value {
                r#type: Some(r#type),
                ..Default::default()
            })
        }
    }

    impl MultimodalProto for TestProto {
        fn type_name(&self) -> &str {
            match self {
                TestProto::Request { .. } => REQUEST_TYPE,
                TestProto::Message { .. } => MESSAGE_TYPE,
                TestProto::Media => MEDIA_TYPE_NAME,
            }
        }

        fn new_empty(&self) -> Self {
            match self {
                TestProto::Request { .. } => request(),
                TestProto::Message { .. } => message(),
                TestProto::Media => TestProto::Media,
            }
        }

        fn check_type_and_merge_from(&mut self, other: &Self) {
            assert_eq!(self.type_name(), other.type_name());
            match (self, other) {
                (
                    TestProto::Request {
                        bool_value,
                        string_value,
                        enum_value,
                        nested1,
                        nested2,
                        repeated_field,
                    },
                    TestProto::Request {
                        bool_value: other_bool,
                        string_value: other_string,
                        enum_value: other_enum,
                        nested1: other_nested1,
                        nested2: other_nested2,
                        repeated_field: other_repeated,
                    },
                ) => {
                    if *other_bool {
                        *bool_value = true;
                    }
                    if !other_string.is_empty() {
                        string_value.clone_from(other_string);
                    }
                    if *other_enum != 0 {
                        *enum_value = *other_enum;
                    }
                    nested1.check_type_and_merge_from(other_nested1);
                    nested2.check_type_and_merge_from(other_nested2);
                    repeated_field.extend(other_repeated.iter().cloned());
                }
                (
                    TestProto::Message {
                        bool_value,
                        string_value,
                        enum_value,
                        media,
                    },
                    TestProto::Message {
                        bool_value: other_bool,
                        string_value: other_string,
                        enum_value: other_enum,
                        media: other_media,
                    },
                ) => {
                    if *other_bool {
                        *bool_value = true;
                    }
                    if !other_string.is_empty() {
                        string_value.clone_from(other_string);
                    }
                    if *other_enum != 0 {
                        *enum_value = *other_enum;
                    }
                    media.check_type_and_merge_from(other_media);
                }
                _ => {}
            }
        }

        fn proto_value(&self, proto_field: &ProtoField) -> Option<Value> {
            let tags = field_tags(proto_field);
            let (leaf, prefix) = tags.split_last()?;
            let mut node = self;
            for &tag in prefix {
                node = node.proto_message(tag)?;
            }
            node.scalar(*leaf)
        }

        fn proto_message(&self, tag: i32) -> Option<&Self> {
            match self {
                TestProto::Request {
                    nested1, nested2, ..
                } => match tag {
                    NESTED1 => Some(&**nested1),
                    NESTED2 => Some(&**nested2),
                    _ => None,
                },
                TestProto::Message { media, .. } if tag == MEDIA => Some(&**media),
                _ => None,
            }
        }

        fn proto_mutable_message(&mut self, tag: i32) -> Option<&mut Self> {
            match self {
                TestProto::Request {
                    nested1, nested2, ..
                } => match tag {
                    NESTED1 => Some(&mut **nested1),
                    NESTED2 => Some(&mut **nested2),
                    _ => None,
                },
                TestProto::Message { media, .. } if tag == MEDIA => Some(&mut **media),
                _ => None,
            }
        }

        fn proto_repeated_size(&self, tag: i32) -> usize {
            match self {
                TestProto::Request { repeated_field, .. } if tag == REPEATED_FIELD => {
                    repeated_field.len()
                }
                _ => 0,
            }
        }

        fn proto_repeated_message(&self, tag: i32, offset: usize) -> Option<&Self> {
            match self {
                TestProto::Request { repeated_field, .. } if tag == REPEATED_FIELD => {
                    repeated_field.get(offset)
                }
                _ => None,
            }
        }

        fn proto_mutable_repeated_message(&mut self, tag: i32, offset: usize) -> Option<&mut Self> {
            match self {
                TestProto::Request { repeated_field, .. } if tag == REPEATED_FIELD => {
                    repeated_field.get_mut(offset)
                }
                _ => None,
            }
        }

        fn add_proto_message(&mut self, tag: i32) -> usize {
            match self {
                TestProto::Request { repeated_field, .. } if tag == REPEATED_FIELD => {
                    repeated_field.push(message());
                    repeated_field.len()
                }
                _ => 0,
            }
        }

        fn set_proto_field(&mut self, tag: i32, value: &str) -> ProtoStatus {
            match self {
                TestProto::Request { string_value, .. }
                | TestProto::Message { string_value, .. }
                    if tag == STRING_VALUE =>
                {
                    *string_value = value.to_string();
                    ProtoStatus::Ok
                }
                _ => ProtoStatus::Error,
            }
        }
    }

    type Multimodal = MultimodalMessage<TestProto, ()>;

    fn field(tags: &[i32]) -> ProtoField {
        ProtoField {
            proto_descriptors: tags
                .iter()
                .map(|&tag_number| ProtoDescriptor {
                    tag_number,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }
    }

    /// `CreateBlackSkBitmap`: an image of the given size. Only the size is set
    /// here, and the tests check the size only.
    fn create_bitmap(width: i32, height: i32) -> Bitmap {
        Bitmap::new(ImageInfo::n32_premul(width, height)).expect("bitmap")
    }

    #[test]
    fn invalid_field() {
        let proto_field = field(&[999]);
        let builder = Multimodal::from_initial_message(&request());
        assert!(builder.read().get_value(&proto_field).is_none());
        assert!(builder.read().get_image(&proto_field).is_none());
        assert_eq!(
            builder
                .read()
                .get_repeated(&proto_field)
                .expect("repeated")
                .size(),
            0
        );
    }

    #[test]
    fn invalid_nested_field() {
        let proto_field = field(&[999, 1]);
        let builder = Multimodal::from_initial_message(&request());
        assert!(builder.read().get_value(&proto_field).is_none());
        assert!(builder.read().get_image(&proto_field).is_none());
        assert!(builder.read().get_repeated(&proto_field).is_none());
    }

    #[test]
    fn string_field() {
        let proto_field = field(&[STRING_VALUE]);
        let mut builder = Multimodal::from_initial_message(&request());
        assert_eq!(
            builder
                .read()
                .get_value(&proto_field)
                .expect("value")
                .string_value(),
            ""
        );
        assert!(builder.read().get_image(&proto_field).is_none());
        assert_eq!(
            builder
                .read()
                .get_repeated(&proto_field)
                .expect("repeated")
                .size(),
            0
        );
        builder.edit().set_string(STRING_VALUE, "my_string_value");
        assert_eq!(
            builder
                .read()
                .get_value(&proto_field)
                .expect("value")
                .string_value(),
            "my_string_value"
        );
        assert!(builder.read().get_image(&proto_field).is_none());
        assert_eq!(
            builder
                .read()
                .get_repeated(&proto_field)
                .expect("repeated")
                .size(),
            0
        );
    }

    #[test]
    fn image_field() {
        let proto_field = field(&[NESTED1, MEDIA]);
        let mut builder = Multimodal::from_initial_message(&request());
        assert!(builder.read().get_value(&proto_field).is_none());
        assert!(builder.read().get_image(&proto_field).is_none());
        assert_eq!(
            builder
                .read()
                .get_repeated(&proto_field)
                .expect("repeated")
                .size(),
            0
        );
        builder
            .edit()
            .get_mutable_message(NESTED1)
            .set_image(MEDIA, create_bitmap(1, 1));
        assert!(builder.read().get_value(&proto_field).is_none());
        assert!(builder.read().get_image(&proto_field).is_some());
        assert_eq!(
            builder
                .read()
                .get_repeated(&proto_field)
                .expect("repeated")
                .size(),
            0
        );
        assert_eq!(
            builder
                .read()
                .get_image(&proto_field)
                .expect("image")
                .width(),
            1
        );
        builder
            .edit()
            .get_mutable_message(NESTED1)
            .set_image(MEDIA, create_bitmap(2, 2));
        assert_eq!(
            builder
                .read()
                .get_image(&proto_field)
                .expect("image")
                .width(),
            2
        );
    }

    #[test]
    fn image_field_in_repeated() {
        let repeated = field(&[REPEATED_FIELD]);
        let proto_field = field(&[MEDIA]);
        let mut builder = Multimodal::from_initial_message(&request());
        assert_eq!(
            builder
                .read()
                .get_repeated(&repeated)
                .expect("repeated")
                .size(),
            0
        );
        builder
            .edit()
            .mutable_repeated_field(REPEATED_FIELD)
            .add()
            .set_image(MEDIA, create_bitmap(1, 1));
        assert_eq!(
            builder
                .read()
                .get_repeated(&repeated)
                .expect("repeated")
                .size(),
            1
        );
        assert!(builder
            .read()
            .get_repeated(&repeated)
            .expect("repeated")
            .get(0)
            .get_image(&proto_field)
            .is_some());
    }

    /// Tests that fields of nested messages can be initialized and read.
    #[test]
    fn nested_message() {
        let nested_field = field(&[NESTED1]);
        let bool_field = field(&[NESTED1, BOOL_VALUE]);
        let string_field = field(&[NESTED1, STRING_VALUE]);
        let enum_field = field(&[NESTED1, ENUM_VALUE]);
        let mut builder = Multimodal::from_initial_message(&request());

        assert!(builder.read().get_value(&nested_field).is_none());
        assert!(builder.read().get_image(&nested_field).is_none());
        assert_eq!(
            builder
                .read()
                .get_repeated(&nested_field)
                .expect("repeated")
                .size(),
            0
        );
        assert!(!builder
            .read()
            .get_value(&bool_field)
            .expect("value")
            .boolean_value());
        assert_eq!(
            builder
                .read()
                .get_value(&string_field)
                .expect("value")
                .string_value(),
            ""
        );
        assert_eq!(
            builder
                .read()
                .get_value(&enum_field)
                .expect("value")
                .int32_value(),
            0
        );

        let nested = message().with_enum(1);

        let mut nested_view = builder.edit().get_mutable_message(NESTED1);
        nested_view.check_type_and_merge_from(&nested);
        nested_view.set_string(STRING_VALUE, "my_string_value");

        assert!(!builder
            .read()
            .get_value(&bool_field)
            .expect("value")
            .boolean_value());
        assert_eq!(
            builder
                .read()
                .get_value(&string_field)
                .expect("value")
                .string_value(),
            "my_string_value"
        );
        assert_eq!(
            builder
                .read()
                .get_value(&enum_field)
                .expect("value")
                .int32_value(),
            1
        );
    }

    /// Tests the behavior of CheckTypeAndMergeFrom on a message with a nested field.
    #[test]
    fn merge_with_nested_field() {
        let nested_field = field(&[NESTED1]);
        let bool_field = field(&[NESTED1, BOOL_VALUE]);
        let string_field = field(&[NESTED1, STRING_VALUE]);
        let image_field = field(&[NESTED1, MEDIA]);
        let mut builder = Multimodal::from_initial_message(&request());
        builder
            .edit()
            .get_mutable_message(NESTED1)
            .set_string(STRING_VALUE, "old_value");
        builder
            .edit()
            .get_mutable_message(NESTED1)
            .set_image(MEDIA, create_bitmap(1, 1));

        let to_merge = request().with_nested1(message().with_bool(true).with_string("new_value"));
        builder.edit().check_type_and_merge_from(&to_merge);

        assert!(builder.read().get_value(&nested_field).is_none());
        assert!(builder.read().get_image(&nested_field).is_none());
        assert_eq!(
            builder
                .read()
                .get_repeated(&nested_field)
                .expect("repeated")
                .size(),
            0
        );
        assert!(builder
            .read()
            .get_value(&bool_field)
            .expect("value")
            .boolean_value());
        assert_eq!(
            builder
                .read()
                .get_value(&string_field)
                .expect("value")
                .string_value(),
            "new_value"
        );
        assert!(builder.read().get_image(&image_field).is_some());
    }

    #[test]
    fn repeated_messages() {
        let repeated = field(&[REPEATED_FIELD]);
        let string_field = field(&[STRING_VALUE]);
        let image_field = field(&[MEDIA]);

        let initial = request().with_repeated(message().with_string("entry0"));
        let mut builder = Multimodal::from_initial_message(&initial);

        assert_eq!(
            builder
                .read()
                .get_repeated(&repeated)
                .expect("repeated")
                .size(),
            1
        );

        let entry1 = message().with_string("entry1");
        builder
            .edit()
            .mutable_repeated_field(REPEATED_FIELD)
            .add_with_initial_message(&entry1)
            .set_image(MEDIA, create_bitmap(1, 1));

        assert_eq!(
            builder
                .read()
                .get_repeated(&repeated)
                .expect("repeated")
                .size(),
            2
        );

        let to_merge = request().with_repeated(message().with_string("entry2"));
        builder.edit().check_type_and_merge_from(&to_merge);

        assert_eq!(
            builder
                .read()
                .get_repeated(&repeated)
                .expect("repeated")
                .size(),
            3
        );

        builder
            .edit()
            .mutable_repeated_field(REPEATED_FIELD)
            .add()
            .set_string(STRING_VALUE, "entry3");

        let repeated_view = builder.read().get_repeated(&repeated).expect("repeated");

        assert_eq!(repeated_view.size(), 4);

        assert_eq!(
            repeated_view
                .get(0)
                .get_value(&string_field)
                .expect("value")
                .string_value(),
            "entry0"
        );
        assert!(repeated_view.get(0).get_image(&image_field).is_none());
        assert_eq!(
            repeated_view
                .get(1)
                .get_value(&string_field)
                .expect("value")
                .string_value(),
            "entry1"
        );
        assert!(repeated_view.get(1).get_image(&image_field).is_some());
        assert_eq!(
            repeated_view
                .get(2)
                .get_value(&string_field)
                .expect("value")
                .string_value(),
            "entry2"
        );
        assert!(repeated_view.get(2).get_image(&image_field).is_none());
        assert_eq!(
            repeated_view
                .get(3)
                .get_value(&string_field)
                .expect("value")
                .string_value(),
            "entry3"
        );
        assert!(repeated_view.get(3).get_image(&image_field).is_none());
    }

    /// A view without an overlay has no media data, and reads the values of
    /// the message.
    #[test]
    fn read_view_without_overlay() {
        let image_field = field(&[NESTED1, MEDIA]);
        let string_field = field(&[NESTED1, STRING_VALUE]);
        let mut builder = Multimodal::from_initial_message(&request());
        builder
            .edit()
            .get_mutable_message(NESTED1)
            .set_image(MEDIA, create_bitmap(1, 1));
        builder
            .edit()
            .get_mutable_message(NESTED1)
            .set_string(STRING_VALUE, "value");

        let plain = MultimodalMessageReadView::<TestProto, ()>::without_overlay(builder.proto());
        assert!(plain.get_image(&image_field).is_none());
        assert_eq!(
            plain.get_multimodal_type(&image_field),
            MultimodalType::None
        );
        assert_eq!(
            plain
                .get_value(&string_field)
                .expect("value")
                .string_value(),
            "value"
        );
    }

    #[test]
    fn empty_merge() {
        let string_field = field(&[STRING_VALUE]);
        let empty = Multimodal::default();

        let to_merge = request().with_string("my_value");

        let merged = empty.merge(&to_merge);

        assert_eq!(
            merged
                .read()
                .get_value(&string_field)
                .expect("value")
                .string_value(),
            "my_value"
        );
    }

    #[test]
    fn non_empty_merge() {
        let bool_field = field(&[BOOL_VALUE]);
        let string_field = field(&[STRING_VALUE]);

        let initial = request().with_bool(true);
        let non_empty = Multimodal::from_initial_message(&initial);

        let to_merge = request().with_string("my_value");

        let merged = non_empty.merge(&to_merge);

        assert_eq!(
            merged
                .read()
                .get_value(&string_field)
                .expect("value")
                .string_value(),
            "my_value"
        );
        assert!(merged
            .read()
            .get_value(&bool_field)
            .expect("value")
            .boolean_value());
    }
}
