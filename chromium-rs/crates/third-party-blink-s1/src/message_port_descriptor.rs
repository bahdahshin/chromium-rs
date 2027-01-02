// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/messaging/message_port_descriptor.h`
//! and of `third_party/blink/common/messaging/message_port_descriptor.cc`.
//!
//! The C++ `DCHECK`s are `debug_assert!`s, and the checks that are only built
//! with `DCHECK_IS_ON()` (the serialization state) are kept in the same way.
//! The C++ instrumentation delegate is one global per process. Here it is a
//! thread-local, because the delegate is an `Rc`, which is not `Send`: a
//! delegate that is set on one thread is not seen on another.

use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_base::token::{SystemRandom, UnguessableToken};
use chromium_mojom::bindings;
use services_service_manager_public_cpp_1::stand_ins::ScopedMessagePipeHandle;

/// The interface of the two ends of a message pipe. A message pipe has no
/// interface of its own, so its ends are typed with this marker.
pub trait MessagePipeEnd {}

/// `mojo::MessagePipe`: creates both ends of a new pipe, as `handle0` and
/// `handle1`.
fn new_message_pipe() -> (ScopedMessagePipeHandle, ScopedMessagePipeHandle) {
    let queue = TaskQueue::default();
    let (remote, receiver) = bindings::pipe::<dyn MessagePipeEnd>(&queue);
    (
        ScopedMessagePipeHandle::from_remote(remote),
        ScopedMessagePipeHandle::from_receiver(receiver),
    )
}

/// `MessagePortDescriptor::InstrumentationDelegate`: told about the state of
/// message ports. The C++ `ExecutionContext` is the associated type
/// `ExecutionContext`, so that the delegate can name the Blink context type.
pub trait InstrumentationDelegate {
    /// `blink::ExecutionContext`, which is not in this port.
    type ExecutionContext: ?Sized;

    /// Notifies that a pair of matching ports was created.
    fn notify_message_port_pair_created(
        &self,
        port0_id: &UnguessableToken,
        port1_id: &UnguessableToken,
    );

    /// Notifies that a handle was attached to an execution context. The context
    /// is never null, but it may already be destroyed.
    fn notify_message_port_attached(
        &self,
        port_id: &UnguessableToken,
        sequence_number: u64,
        execution_context: &Self::ExecutionContext,
    );

    /// Notifies that a handle was attached to an embedder.
    fn notify_message_port_attached_to_embedder(
        &self,
        port_id: &UnguessableToken,
        sequence_number: u64,
    );

    /// Notifies that a handle was detached from an execution context.
    fn notify_message_port_detached(&self, port_id: &UnguessableToken, sequence_number: u64);

    /// Notifies that a handle was destroyed.
    fn notify_message_port_destroyed(&self, port_id: &UnguessableToken, sequence_number: u64);
}

/// The delegate as the global holds it. The execution context is `dyn Any`,
/// since the Blink type is not in this port.
pub type InstrumentationDelegateRef = Rc<dyn InstrumentationDelegate<ExecutionContext = dyn Any>>;

thread_local! {
    static INSTRUMENTATION_DELEGATE: RefCell<Option<InstrumentationDelegateRef>> =
        const { RefCell::new(None) };
}

fn current_instrumentation_delegate() -> Option<InstrumentationDelegateRef> {
    INSTRUMENTATION_DELEGATE.with(|delegate| delegate.borrow().clone())
}

/// `MessagePortDescriptor::SetInstrumentationDelegate`. Setting a delegate
/// while one is set, or clearing when none is set, fails a `DCHECK`.
pub fn set_instrumentation_delegate(delegate: Option<InstrumentationDelegateRef>) {
    let is_set = INSTRUMENTATION_DELEGATE.with(|current| current.borrow().is_some());
    debug_assert!(delegate.is_some() != is_set);
    let previous = INSTRUMENTATION_DELEGATE.with(|current| current.replace(delegate));
    drop(previous);
}

/// `MessagePortDescriptor::kInvalidSequenceNumber`: the sequence number of a
/// port that is not valid.
pub const INVALID_SEQUENCE_NUMBER: u64 = 0;
/// `MessagePortDescriptor::kFirstValidSequenceNumber`.
pub const FIRST_VALID_SEQUENCE_NUMBER: u64 = 1;

/// The `serialization_state_` of the C++ class, which is kept only with
/// `DCHECK_IS_ON()`. It records which fields were taken for serialization.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct SerializationState {
    took_handle_for_serialization: bool,
    took_id_for_serialization: bool,
    took_sequence_number_for_serialization: bool,
}

/// `blink::MessagePortDescriptor`: a move-only description of one end of a
/// message channel. It holds the pipe handle, the id of the port, and the
/// sequence number of its instrumentation messages.
///
/// The destructor is [`Drop`], which calls [`reset`](Self::reset). Assignment
/// drops the old value first, as the C++ move assignment resets it.
#[derive(Default)]
pub struct MessagePortDescriptor {
    handle: ScopedMessagePipeHandle,
    /// `None` is the empty token of a default port.
    id: Option<UnguessableToken>,
    sequence_number: u64,
    serialization_state: SerializationState,
}

impl Drop for MessagePortDescriptor {
    fn drop(&mut self) {
        self.reset();
    }
}

impl MessagePortDescriptor {
    /// `kInvalidSequenceNumber`: the sequence number of a port that is not
    /// valid.
    pub const INVALID_SEQUENCE_NUMBER: u64 = INVALID_SEQUENCE_NUMBER;
    /// `kFirstValidSequenceNumber`.
    pub const FIRST_VALID_SEQUENCE_NUMBER: u64 = FIRST_VALID_SEQUENCE_NUMBER;

    /// `MessagePortDescriptor(mojo::ScopedMessagePipeHandle handle)`: a port
    /// with a new random id, at the first valid sequence number.
    pub fn from_handle(handle: ScopedMessagePipeHandle) -> Self {
        Self {
            handle,
            id: Some(UnguessableToken::create(&SystemRandom)),
            sequence_number: FIRST_VALID_SEQUENCE_NUMBER,
            serialization_state: SerializationState::default(),
        }
    }

    /// `handle()`: the pipe handle of the port.
    pub fn handle(&self) -> &ScopedMessagePipeHandle {
        &self.handle
    }

    /// `id()`: the id that follows the port between execution contexts. `None`
    /// for a default port.
    pub fn id(&self) -> Option<&UnguessableToken> {
        self.id.as_ref()
    }

    /// `sequence_number()`: the sequence number of the instrumentation messages
    /// of this port.
    pub fn sequence_number(&self) -> u64 {
        self.sequence_number
    }

    /// `IsValid()`: whether the port has an id and a sequence number, whether
    /// or not its handle is still here.
    pub fn is_valid(&self) -> bool {
        self.ensure_valid_serialization_state();
        debug_assert_eq!(
            self.id.is_none(),
            self.sequence_number == INVALID_SEQUENCE_NUMBER
        );
        self.id.is_some() && self.sequence_number != INVALID_SEQUENCE_NUMBER
    }

    /// `IsEntangled()`: a valid port whose handle was taken to entangle it.
    pub fn is_entangled(&self) -> bool {
        self.ensure_not_serialized();
        self.is_valid() && !self.handle.is_valid()
    }

    /// `IsDefault()`: a port that is not valid.
    pub fn is_default(&self) -> bool {
        self.ensure_valid_serialization_state();
        if self.is_valid() {
            return false;
        }
        debug_assert!(!self.handle.is_valid());
        true
    }

    /// `Reset()`: returns the port to its default state. A valid port sends
    /// its destroyed notification first.
    pub fn reset(&mut self) {
        self.ensure_valid_serialization_state();
        self.serialization_state = SerializationState::default();
        if self.is_valid() {
            self.notify_destroyed();
            debug_assert!(self.handle.is_valid());
            self.handle = ScopedMessagePipeHandle::empty();
            self.id = None;
            self.sequence_number = INVALID_SEQUENCE_NUMBER;
        }
    }

    /// `InitializeFromSerializedValues()`: sets the handle, id and sequence
    /// number of a default port, from a deserialized message. `None` is the
    /// empty token.
    ///
    /// The checks come before any change, so a failed check leaves the port as
    /// it was.
    pub fn initialize_from_serialized_values(
        &mut self,
        handle: ScopedMessagePipeHandle,
        id: Option<UnguessableToken>,
        sequence_number: u64,
    ) {
        self.ensure_valid_serialization_state();
        debug_assert!(self.is_default());
        let valid = id.is_some() && sequence_number != INVALID_SEQUENCE_NUMBER;
        debug_assert_eq!(id.is_none(), sequence_number == INVALID_SEQUENCE_NUMBER);
        // `(IsValid() && !IsEntangled()) || IsDefault()` for the new values.
        debug_assert!((valid && handle.is_valid()) || (!valid && !handle.is_valid()));
        self.serialization_state = SerializationState::default();
        self.handle = handle;
        self.id = id;
        self.sequence_number = sequence_number;
    }

    /// `TakeHandleForSerialization()`: takes the pipe handle of a port that is
    /// not entangled.
    pub fn take_handle_for_serialization(&mut self) -> ScopedMessagePipeHandle {
        debug_assert!(self.handle.is_valid());
        debug_assert!(!self.serialization_state.took_handle_for_serialization);
        self.serialization_state.took_handle_for_serialization = true;
        std::mem::take(&mut self.handle)
    }

    /// `TakeIdForSerialization()`: takes the id. `None` is the empty token.
    pub fn take_id_for_serialization(&mut self) -> Option<UnguessableToken> {
        debug_assert!(self.id.is_some());
        debug_assert!(
            self.serialization_state.took_handle_for_serialization || self.handle.is_valid()
        );
        debug_assert!(!self.serialization_state.took_id_for_serialization);
        self.serialization_state.took_id_for_serialization = true;
        self.id.take()
    }

    /// `TakeSequenceNumberForSerialization()`: takes the sequence number.
    pub fn take_sequence_number_for_serialization(&mut self) -> u64 {
        debug_assert_ne!(self.sequence_number, INVALID_SEQUENCE_NUMBER);
        debug_assert!(
            self.serialization_state.took_handle_for_serialization || self.handle.is_valid()
        );
        debug_assert!(
            !self
                .serialization_state
                .took_sequence_number_for_serialization
        );
        self.serialization_state
            .took_sequence_number_for_serialization = true;
        std::mem::replace(&mut self.sequence_number, INVALID_SEQUENCE_NUMBER)
    }

    /// `TakeHandleToEntangle()`: takes the handle to entangle the port with an
    /// execution context, and notifies that it is attached.
    pub fn take_handle_to_entangle(
        &mut self,
        execution_context: &dyn Any,
    ) -> ScopedMessagePipeHandle {
        self.ensure_not_serialized();
        debug_assert!(self.handle.is_valid());
        self.notify_attached(execution_context);
        std::mem::take(&mut self.handle)
    }

    /// `TakeHandleToEntangleWithEmbedder()`: as [`take_handle_to_entangle`],
    /// for an embedder that has no execution context.
    ///
    /// [`take_handle_to_entangle`]: Self::take_handle_to_entangle
    pub fn take_handle_to_entangle_with_embedder(&mut self) -> ScopedMessagePipeHandle {
        self.ensure_not_serialized();
        debug_assert!(self.handle.is_valid());
        self.notify_attached_to_embedder();
        std::mem::take(&mut self.handle)
    }

    /// `GiveDisentangledHandle()`: gives back the handle of an entangled port.
    /// An invalid handle is replaced by a new pipe, whose other end is closed.
    pub fn give_disentangled_handle(&mut self, handle: ScopedMessagePipeHandle) {
        self.ensure_not_serialized();
        self.handle = handle;
        if !self.handle.is_valid() {
            let (handle0, _handle1) = new_message_pipe();
            self.handle = handle0;
        }
        self.notify_detached();
    }

    /// `NotifyAttached()`. The sequence number advances only when a delegate
    /// is set, as in the C++ code.
    fn notify_attached(&mut self, execution_context: &dyn Any) {
        self.ensure_not_serialized();
        debug_assert!(self.id.is_some());
        let Some(delegate) = current_instrumentation_delegate() else {
            return;
        };
        let Some(id) = self.id else {
            return;
        };
        let sequence_number = self.sequence_number;
        self.sequence_number += 1;
        delegate.notify_message_port_attached(&id, sequence_number, execution_context);
    }

    /// `NotifyAttachedToEmbedder()`.
    fn notify_attached_to_embedder(&mut self) {
        self.ensure_not_serialized();
        debug_assert!(self.id.is_some());
        let Some(delegate) = current_instrumentation_delegate() else {
            return;
        };
        let Some(id) = self.id else {
            return;
        };
        let sequence_number = self.sequence_number;
        self.sequence_number += 1;
        delegate.notify_message_port_attached_to_embedder(&id, sequence_number);
    }

    /// `NotifyDetached()`.
    fn notify_detached(&mut self) {
        self.ensure_not_serialized();
        debug_assert!(self.id.is_some());
        let Some(delegate) = current_instrumentation_delegate() else {
            return;
        };
        let Some(id) = self.id else {
            return;
        };
        let sequence_number = self.sequence_number;
        self.sequence_number += 1;
        delegate.notify_message_port_detached(&id, sequence_number);
    }

    /// `NotifyDestroyed()`.
    fn notify_destroyed(&mut self) {
        self.ensure_not_serialized();
        debug_assert!(self.id.is_some());
        let Some(delegate) = current_instrumentation_delegate() else {
            return;
        };
        let Some(id) = self.id else {
            return;
        };
        let sequence_number = self.sequence_number;
        self.sequence_number += 1;
        delegate.notify_message_port_destroyed(&id, sequence_number);
    }

    /// `EnsureNotSerialized()`: checks that no field was taken for
    /// serialization.
    fn ensure_not_serialized(&self) {
        debug_assert!(
            !self.serialization_state.took_handle_for_serialization
                && !self.serialization_state.took_id_for_serialization
                && !self
                    .serialization_state
                    .took_sequence_number_for_serialization
        );
    }

    /// `EnsureValidSerializationState()`: checks that the fields were taken
    /// all together, or not at all.
    fn ensure_valid_serialization_state(&self) {
        debug_assert!(
            self.serialization_state.took_handle_for_serialization
                == self.serialization_state.took_id_for_serialization
                && self.serialization_state.took_handle_for_serialization
                    == self
                        .serialization_state
                        .took_sequence_number_for_serialization
        );
    }
}

/// `blink::MessagePortDescriptorPair`: the two ends of one channel.
pub struct MessagePortDescriptorPair {
    port0: MessagePortDescriptor,
    port1: MessagePortDescriptor,
}

impl Default for MessagePortDescriptorPair {
    /// The C++ default constructor creates a new channel. It is not an empty
    /// pair.
    fn default() -> Self {
        Self::new_channel()
    }
}

impl MessagePortDescriptorPair {
    /// `MessagePortDescriptorPair()`: creates a pipe, and a port with a new id
    /// at each end. Notifies the delegate that the pair was created.
    pub fn new_channel() -> Self {
        let (handle0, handle1) = new_message_pipe();
        let pair = Self {
            port0: MessagePortDescriptor::from_handle(handle0),
            port1: MessagePortDescriptor::from_handle(handle1),
        };
        if let Some(delegate) = current_instrumentation_delegate() {
            if let (Some(port0_id), Some(port1_id)) = (pair.port0.id(), pair.port1.id()) {
                delegate.notify_message_port_pair_created(port0_id, port1_id);
            }
        }
        pair
    }

    /// Makes a pair from two ports that were made already.
    pub fn new(port0: MessagePortDescriptor, port1: MessagePortDescriptor) -> Self {
        Self { port0, port1 }
    }

    /// `port0()`.
    pub fn port0(&self) -> &MessagePortDescriptor {
        &self.port0
    }

    /// `port1()`.
    pub fn port1(&self) -> &MessagePortDescriptor {
        &self.port1
    }

    /// `TakePort0()`: moves the first port out. The pair keeps an empty port.
    pub fn take_port0(&mut self) -> MessagePortDescriptor {
        std::mem::take(&mut self.port0)
    }

    /// `TakePort1()`: moves the second port out. The pair keeps an empty port.
    pub fn take_port1(&mut self) -> MessagePortDescriptor {
        std::mem::take(&mut self.port1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::panic::{catch_unwind, AssertUnwindSafe};

    /// The execution context that the C++ test passes (`kDummyEc`).
    const DUMMY_EC: u32 = 0xBAAD_F00D;

    #[derive(Clone, Debug, PartialEq)]
    enum Call {
        PairCreated(UnguessableToken, UnguessableToken),
        /// The context is the dummy one.
        Attached(UnguessableToken, u64, bool),
        AttachedToEmbedder(UnguessableToken, u64),
        Detached(UnguessableToken, u64),
        Destroyed(UnguessableToken, u64),
    }

    /// A delegate that records each notification in order, as the gmock
    /// `StrictMock` of the C++ test checks them.
    struct Recorder {
        calls: Rc<RefCell<Vec<Call>>>,
    }

    impl Recorder {
        fn new() -> (Rc<Self>, Rc<RefCell<Vec<Call>>>) {
            let calls = Rc::new(RefCell::new(Vec::new()));
            (
                Rc::new(Self {
                    calls: calls.clone(),
                }),
                calls,
            )
        }
    }

    impl InstrumentationDelegate for Recorder {
        type ExecutionContext = dyn Any;

        fn notify_message_port_pair_created(
            &self,
            port0_id: &UnguessableToken,
            port1_id: &UnguessableToken,
        ) {
            self.calls
                .borrow_mut()
                .push(Call::PairCreated(*port0_id, *port1_id));
        }

        fn notify_message_port_attached(
            &self,
            port_id: &UnguessableToken,
            sequence_number: u64,
            execution_context: &dyn Any,
        ) {
            let is_dummy = execution_context.downcast_ref::<u32>() == Some(&DUMMY_EC);
            self.calls
                .borrow_mut()
                .push(Call::Attached(*port_id, sequence_number, is_dummy));
        }

        fn notify_message_port_attached_to_embedder(
            &self,
            port_id: &UnguessableToken,
            sequence_number: u64,
        ) {
            self.calls
                .borrow_mut()
                .push(Call::AttachedToEmbedder(*port_id, sequence_number));
        }

        fn notify_message_port_detached(&self, port_id: &UnguessableToken, sequence_number: u64) {
            self.calls
                .borrow_mut()
                .push(Call::Detached(*port_id, sequence_number));
        }

        fn notify_message_port_destroyed(&self, port_id: &UnguessableToken, sequence_number: u64) {
            self.calls
                .borrow_mut()
                .push(Call::Destroyed(*port_id, sequence_number));
        }
    }

    /// Whether `f` fails a `DCHECK`, which is a panic here. The C++ test uses
    /// `EXPECT_DCHECK_DEATH`, and it runs only where `DCHECK`s are on.
    fn dies(f: impl FnOnce()) -> bool {
        catch_unwind(AssertUnwindSafe(f)).is_err()
    }

    #[test]
    fn default_port_is_empty_with_the_invalid_sequence_number() {
        let port = MessagePortDescriptor::default();
        assert!(!port.handle().is_valid());
        assert!(port.id().is_none());
        assert_eq!(
            port.sequence_number(),
            MessagePortDescriptor::INVALID_SEQUENCE_NUMBER
        );
        assert!(!port.is_valid());
        assert!(!port.is_entangled());
        assert!(port.is_default());
        assert_eq!(MessagePortDescriptor::FIRST_VALID_SEQUENCE_NUMBER, 1);
    }

    #[test]
    fn default_pair_creates_a_channel_with_distinct_ids() {
        // The C++ default constructor creates a pipe and an id at each end.
        let mut pair = MessagePortDescriptorPair::default();
        let port0 = pair.take_port0();
        let port1 = pair.take_port1();
        assert!(port0.is_valid());
        assert!(port1.is_valid());
        assert!(port0.handle().is_valid());
        assert!(port1.handle().is_valid());
        assert_ne!(port0.id(), port1.id());
        assert_eq!(port0.sequence_number(), FIRST_VALID_SEQUENCE_NUMBER);
        assert_eq!(port1.sequence_number(), FIRST_VALID_SEQUENCE_NUMBER);
    }

    #[test]
    fn take_leaves_an_empty_port_in_the_pair() {
        let mut pair = MessagePortDescriptorPair::new_channel();
        let first = pair.take_port0();
        assert!(first.is_valid());
        assert!(pair.port0().is_default());
        drop(first);
    }

    #[test]
    fn instrumentation_and_serialization_works() {
        // Port of `InstrumentationAndSerializationWorks`.
        let (delegate, calls) = Recorder::new();
        set_instrumentation_delegate(Some(delegate));

        let mut pair = MessagePortDescriptorPair::new_channel();
        let mut port0 = MessagePortDescriptor::default();
        let mut port1 = MessagePortDescriptor::default();
        assert!(!port0.is_valid());
        assert!(!port1.is_valid());
        assert!(!port0.is_entangled());
        assert!(!port1.is_entangled());
        assert!(port0.is_default());
        assert!(port1.is_default());

        port0 = pair.take_port0();
        port1 = pair.take_port1();
        assert!(port0.is_valid());
        assert!(port1.is_valid());
        assert!(!port0.is_entangled());
        assert!(!port1.is_entangled());
        assert!(!port0.is_default());
        assert!(!port1.is_default());

        // The data received at creation matches the actual ports.
        let (token0, token1) = match calls.borrow().first() {
            Some(Call::PairCreated(token0, token1)) => (*token0, *token1),
            other => panic!("expected the pair to be created first, got {other:?}"),
        };
        assert_eq!(Some(&token0), port0.id());
        assert_eq!(Some(&token1), port1.id());
        assert_eq!(1, port0.sequence_number());
        assert_eq!(1, port1.sequence_number());

        // A handle is attached by taking the pipe handle.
        let ec = DUMMY_EC;
        let handle0 = port0.take_handle_to_entangle(&ec);
        assert!(port0.is_valid());
        assert!(port0.is_entangled());
        assert!(!port0.is_default());

        // The handle is detached by giving the pipe handle back.
        port0.give_disentangled_handle(handle0);
        assert!(port0.is_valid());
        assert!(!port0.is_entangled());
        assert!(!port0.is_default());

        // Tear down a handle explicitly.
        port1.reset();

        // The other handle is torn down when its descriptor is dropped.
        drop(port0);

        assert_eq!(
            *calls.borrow(),
            vec![
                Call::PairCreated(token0, token1),
                Call::Attached(token0, 1, true),
                Call::Detached(token0, 2),
                Call::Destroyed(token1, 1),
                Call::Destroyed(token0, 3),
            ]
        );
        set_instrumentation_delegate(None);
    }

    #[test]
    fn instrumentation_sequence_numbers_advance_only_with_a_delegate() {
        // Without a delegate nothing is sent, and the sequence number does not
        // move, as in the C++ code.
        let mut pair = MessagePortDescriptorPair::new_channel();
        let mut port0 = pair.take_port0();
        let ec = DUMMY_EC;
        let handle0 = port0.take_handle_to_entangle(&ec);
        assert_eq!(FIRST_VALID_SEQUENCE_NUMBER, port0.sequence_number());
        port0.give_disentangled_handle(handle0);
        assert_eq!(FIRST_VALID_SEQUENCE_NUMBER, port0.sequence_number());
    }

    #[test]
    #[cfg(debug_assertions)]
    fn invalid_usage_instrumentation_delegate() {
        // Port of `InvalidUsageInstrumentationDelegate`.
        let (delegate1, _) = Recorder::new();
        let (delegate2, _) = Recorder::new();
        let delegate1: InstrumentationDelegateRef = delegate1;
        let delegate2: InstrumentationDelegateRef = delegate2;

        assert!(dies(|| set_instrumentation_delegate(None)));
        set_instrumentation_delegate(Some(delegate1.clone()));
        // Setting the same or another delegate should explode.
        assert!(dies(|| set_instrumentation_delegate(Some(
            delegate1.clone()
        ))));
        assert!(dies(|| set_instrumentation_delegate(Some(
            delegate2.clone()
        ))));
        // Unset the delegate so that the rest of the test gets no notifications.
        set_instrumentation_delegate(None);
    }

    #[test]
    #[cfg(debug_assertions)]
    fn invalid_usage_for_serialization() {
        // Port of `InvalidUsageForSerialization`.
        let mut port0 = MessagePortDescriptor::default();
        assert!(dies(|| {
            port0.take_handle_for_serialization();
        }));
        assert!(dies(|| {
            port0.take_id_for_serialization();
        }));
        assert!(dies(|| {
            port0.take_sequence_number_for_serialization();
        }));

        let mut pair = MessagePortDescriptorPair::new_channel();
        port0 = pair.take_port0();
        let _port1 = pair.take_port1();

        // Dismantle the port as if for serialization. Trying to take a field a
        // second time should explode, and so should a reset of a partly taken port.
        let handle = port0.take_handle_for_serialization();
        assert!(dies(|| {
            port0.take_handle_for_serialization();
        }));
        assert!(dies(|| port0.reset()));
        let id = port0.take_id_for_serialization();
        assert!(dies(|| {
            port0.take_id_for_serialization();
        }));
        assert!(dies(|| port0.reset()));
        let sequence_number = port0.take_sequence_number_for_serialization();
        assert!(dies(|| {
            port0.take_sequence_number_for_serialization();
        }));

        // This time reset should *not* explode, as the object has been fully taken
        // for serialization.
        port0.reset();

        // Reserializing with inconsistent state should explode. Each probe gets
        // a new handle, since the C++ probes move them in a death test only.
        let fresh = || new_message_pipe().0;
        assert!(dies(|| port0.initialize_from_serialized_values(
            ScopedMessagePipeHandle::empty(),
            id,
            sequence_number
        )));
        assert!(dies(|| port0.initialize_from_serialized_values(
            fresh(),
            None,
            sequence_number
        )));
        assert!(dies(|| port0.initialize_from_serialized_values(
            fresh(),
            id,
            INVALID_SEQUENCE_NUMBER
        )));
        // Next try with any 2 of the 3 fields being invalid.
        assert!(dies(|| port0.initialize_from_serialized_values(
            fresh(),
            None,
            INVALID_SEQUENCE_NUMBER
        )));
        assert!(dies(|| port0.initialize_from_serialized_values(
            ScopedMessagePipeHandle::empty(),
            id,
            INVALID_SEQUENCE_NUMBER
        )));
        assert!(dies(|| port0.initialize_from_serialized_values(
            ScopedMessagePipeHandle::empty(),
            None,
            sequence_number
        )));

        // Restoring the port with default state should work (all 3 fields invalid).
        port0.initialize_from_serialized_values(
            ScopedMessagePipeHandle::empty(),
            None,
            INVALID_SEQUENCE_NUMBER,
        );
        assert!(port0.is_default());

        // Restoring the port with full state should work (all 3 fields valid).
        port0.initialize_from_serialized_values(handle, id, sequence_number);
        assert!(port0.is_valid());
        assert!(!port0.is_entangled());
    }

    #[test]
    #[cfg(debug_assertions)]
    fn invalid_usage_for_entangling() {
        // Port of `InvalidUsageForEntangling`.
        let mut pair = MessagePortDescriptorPair::new_channel();
        let mut port0 = pair.take_port0();
        let _port1 = pair.take_port1();
        let ec = DUMMY_EC;

        // Entangle the port.
        let handle0 = port0.take_handle_to_entangle_with_embedder();

        // Trying to entangle a second time should explode.
        assert!(dies(|| {
            port0.take_handle_to_entangle_with_embedder();
        }));
        assert!(dies(|| {
            port0.take_handle_to_entangle(&ec);
        }));

        // Destroying an entangled port should explode: the handle needs to be
        // given back before the descriptor dies.
        assert!(dies(|| port0.reset()));

        // Serializing an entangled port should explode.
        assert!(dies(|| {
            port0.take_handle_for_serialization();
        }));
        assert!(dies(|| {
            port0.take_id_for_serialization();
        }));
        assert!(dies(|| {
            port0.take_sequence_number_for_serialization();
        }));

        // Assigning over an entangled port amounts to destroying it. The probe
        // uses another entangled port, so that `port0` is not replaced.
        let mut other_pair = MessagePortDescriptorPair::new_channel();
        let mut other = other_pair.take_port0();
        let _other_handle = other.take_handle_to_entangle_with_embedder();
        assert!(dies(|| {
            let old = std::mem::take(&mut other);
            drop(old);
        }));

        // Disentangle the port so that it is clean at teardown.
        port0.give_disentangled_handle(handle0);
    }
}
