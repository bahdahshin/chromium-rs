// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/common/messaging/message_port_descriptor_mojom_traits.cc`.
//!
//! The generated `MessagePortDescriptorDataView` and its nested
//! `UnguessableTokenDataView` are not in `chromium-mojom`, so the reader takes
//! the fields that the C++ reads, through [`MessagePortDescriptorDataView`].
//! The writer side calls the `*_for_serialization` methods of
//! [`MessagePortDescriptor`], as the C++ traits do.

use chromium_base::token::UnguessableToken;
use services_service_manager_public_cpp_1::stand_ins::ScopedMessagePipeHandle;
use third_party_blink_s1::message_port_descriptor::MessagePortDescriptor;

/// The reading side of `MessagePortDescriptorDataView`.
pub trait MessagePortDescriptorDataView {
    /// `TakePipeHandle()`: takes the pipe handle out of the message.
    fn take_pipe_handle(&mut self) -> ScopedMessagePipeHandle;
    /// `sequence_number()`.
    fn sequence_number(&self) -> u64;
    /// `UnguessableTokenDataView::high()` of the `id` field.
    fn id_high(&self) -> u64;
    /// `UnguessableTokenDataView::low()` of the `id` field.
    fn id_low(&self) -> u64;
}

/// `StructTraits<MessagePortDescriptorDataView, MessagePortDescriptor>::Read`.
///
/// The token is read as `mojo_base::mojom::UnguessableToken` does: the high and
/// low halves must not both be zero. A zero token is malformed data, and the
/// read fails. The handle is taken from `data` first, as in the C++, so it is
/// dropped when the read fails.
pub fn read(
    data: &mut impl MessagePortDescriptorDataView,
    output: &mut MessagePortDescriptor,
) -> bool {
    let handle = data.take_pipe_handle();
    let sequence_number = data.sequence_number();
    let Some(id) = UnguessableToken::deserialize(data.id_high(), data.id_low()) else {
        return false;
    };
    output.initialize_from_serialized_values(handle, Some(id), sequence_number);
    true
}

/// `StructTraits<...>::pipe_handle`: takes the handle of a port that is not
/// entangled.
pub fn pipe_handle(input: &mut MessagePortDescriptor) -> ScopedMessagePipeHandle {
    input.take_handle_for_serialization()
}

/// `StructTraits<...>::id`. `None` is the empty token of a default port.
pub fn id(input: &mut MessagePortDescriptor) -> Option<UnguessableToken> {
    input.take_id_for_serialization()
}

/// `StructTraits<...>::sequence_number`.
pub fn sequence_number(input: &mut MessagePortDescriptor) -> u64 {
    input.take_sequence_number_for_serialization()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::task::TaskQueue;
    use chromium_mojom::bindings;
    use third_party_blink_s1::message_port_descriptor::MessagePipeEnd;

    /// One end of a new message pipe, as `mojo::MessagePipe` gives it.
    fn pipe_end() -> ScopedMessagePipeHandle {
        let queue = TaskQueue::default();
        let (remote, _receiver) = bindings::pipe::<dyn MessagePipeEnd>(&queue);
        ScopedMessagePipeHandle::from_remote(remote)
    }

    /// A fake `MessagePortDescriptorDataView` with fixed fields.
    struct FakeView {
        handle: Option<ScopedMessagePipeHandle>,
        sequence_number: u64,
        id_high: u64,
        id_low: u64,
    }

    impl MessagePortDescriptorDataView for FakeView {
        fn take_pipe_handle(&mut self) -> ScopedMessagePipeHandle {
            self.handle
                .take()
                .unwrap_or_else(ScopedMessagePipeHandle::empty)
        }
        fn sequence_number(&self) -> u64 {
            self.sequence_number
        }
        fn id_high(&self) -> u64 {
            self.id_high
        }
        fn id_low(&self) -> u64 {
            self.id_low
        }
    }

    #[test]
    fn read_sets_the_port_from_the_serialized_values() {
        let token = UnguessableToken::deserialize(1, 2).expect("non-empty token");
        let mut view = FakeView {
            handle: Some(pipe_end()),
            sequence_number: 7,
            id_high: 1,
            id_low: 2,
        };
        let mut port = MessagePortDescriptor::default();
        assert!(read(&mut view, &mut port));
        assert!(port.handle().is_valid());
        assert_eq!(Some(&token), port.id());
        assert_eq!(7, port.sequence_number());
    }

    #[test]
    fn read_fails_on_an_empty_token() {
        let mut view = FakeView {
            handle: Some(pipe_end()),
            sequence_number: 7,
            id_high: 0,
            id_low: 0,
        };
        let mut port = MessagePortDescriptor::default();
        assert!(!read(&mut view, &mut port));
        assert!(port.is_default());
        assert_eq!(None, port.id());
    }

    #[test]
    fn writer_accessors_return_the_taken_values() {
        let token = UnguessableToken::deserialize(3, 4).expect("non-empty token");
        let mut port = MessagePortDescriptor::default();
        port.initialize_from_serialized_values(pipe_end(), Some(token), 9);
        assert!(pipe_handle(&mut port).is_valid());
        assert_eq!(Some(token), id(&mut port));
        assert_eq!(9, sequence_number(&mut port));
    }
}
