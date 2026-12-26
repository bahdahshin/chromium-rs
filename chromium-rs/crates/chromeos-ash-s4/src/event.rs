// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/mojo_proxy/mojo_core/core/ports/event.h`
//! and `event.cc`.
//!
//! The C++ class `Event` has one subclass per event type. Here [`Event`] is an
//! enum with one variant per subclass, and each variant holds the struct of
//! that subclass. A [`ScopedEvent`] is a `Box<Event>`.
//!
//! The wire format is the one of the C++ code with `MOJO_LEGACY_BACKWARDS_COMPAT`
//! not defined, so the header includes `from_port` and `control_sequence_num`.
//! Integers are little-endian, as on the platforms that Chrome OS runs on. A
//! `PortDescriptor` is packed without gaps, 96 bytes.

use chromeos_ash_s1::ports_name::{NodeName, PortName, INVALID_PORT_NAME};
use chromeos_ash_s3::mojo_core::ports::user_message::{TypeInfo, UserMessage};

/// `Event::Type`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum EventType {
    /// A user message event contains arbitrary user-specified payload data
    /// which may include any number of ports and/or system handles (e.g. FDs).
    UserMessage = 0,
    /// When a Node receives a user message with one or more ports attached, it
    /// sends back an instance of this event for every attached port to indicate
    /// that the port has been accepted by its destination node.
    PortAccepted = 1,
    /// Begins circulation any time a port enters a proxying state.
    ObserveProxy = 2,
    /// Acknowledges to a proxy that all concerned nodes and ports are aware of
    /// its proxying state.
    ObserveProxyAck = 3,
    /// Indicates that a port has been closed.
    ObserveClosure = 4,
    /// Used to request the merging of two routes via two sacrificial receiving
    /// ports, one from each route.
    MergePort = 5,
    /// Used to request that the conjugate port acknowledges read messages by
    /// sending back a `UserMessageReadAck`.
    UserMessageReadAckRequest = 6,
    /// Used to acknowledge read messages to the conjugate.
    UserMessageReadAck = 7,
    /// Used to update the previous node and port name of a port.
    UpdatePreviousPeer = 8,
}

impl EventType {
    /// Converts the number read from a serialized header. Unknown numbers give
    /// `None`, as the C++ `default:` case of the switch does.
    fn from_wire(value: u32) -> Option<Self> {
        Some(match value {
            0 => Self::UserMessage,
            1 => Self::PortAccepted,
            2 => Self::ObserveProxy,
            3 => Self::ObserveProxyAck,
            4 => Self::ObserveClosure,
            5 => Self::MergePort,
            6 => Self::UserMessageReadAckRequest,
            7 => Self::UserMessageReadAck,
            8 => Self::UpdatePreviousPeer,
            _ => return None,
        })
    }
}

/// `ScopedEvent`: an event that is owned by one holder.
pub type ScopedEvent = Box<Event>;

/// Size of the serialized header: type, padding, port name, from port name and
/// control sequence number.
const HEADER_SIZE: usize = 4 + 4 + PORT_NAME_SIZE + PORT_NAME_SIZE + 8;
/// Size of a serialized `NodeName` or `PortName`.
const NAME_SIZE: usize = 16;
const PORT_NAME_SIZE: usize = NAME_SIZE;
/// Size of a serialized `Event::PortDescriptor`.
pub const PORT_DESCRIPTOR_SIZE: usize = 96;
/// Size of `UserMessageEventData`.
const USER_MESSAGE_DATA_SIZE: usize = 8 + 4 + 4;
/// `kPortsMessageAlignment`: each serialized structure is a multiple of this.
const PORTS_MESSAGE_ALIGNMENT: usize = 8;

const _: () = assert!(PORT_DESCRIPTOR_SIZE.is_multiple_of(PORTS_MESSAGE_ALIGNMENT));
const _: () = assert!(HEADER_SIZE.is_multiple_of(PORTS_MESSAGE_ALIGNMENT));
const _: () = assert!(USER_MESSAGE_DATA_SIZE.is_multiple_of(PORTS_MESSAGE_ALIGNMENT));
const _: () = assert!((4 * NAME_SIZE).is_multiple_of(PORTS_MESSAGE_ALIGNMENT));
const _: () = assert!((NAME_SIZE + PORT_DESCRIPTOR_SIZE).is_multiple_of(PORTS_MESSAGE_ALIGNMENT));
const _: () = assert!((2 * NAME_SIZE).is_multiple_of(PORTS_MESSAGE_ALIGNMENT));

/// `Event::PortDescriptor`: the state of a port that is sent with a user
/// message. It is serialized as 96 bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PortDescriptor {
    pub peer_node_name: NodeName,
    pub peer_port_name: PortName,
    pub referring_node_name: NodeName,
    pub referring_port_name: PortName,
    pub next_sequence_num_to_send: u64,
    pub next_sequence_num_to_receive: u64,
    pub last_sequence_num_to_receive: u64,
    /// `peer_closed`. Read from the wire, a byte that is not zero is true.
    pub peer_closed: bool,
    /// The bytes of `padding[7]`. They are copied as they were received.
    pub padding: [u8; 7],
}

/// The fields that every event has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EventHeader {
    pub port_name: PortName,
    pub from_port: PortName,
    pub control_sequence_num: u64,
}

impl EventHeader {
    /// The `Event` constructor.
    pub const fn new(port_name: PortName, from_port: PortName, control_sequence_num: u64) -> Self {
        Self {
            port_name,
            from_port,
            control_sequence_num,
        }
    }
}

/// Reads the wire format. Every read checks the length first and never
/// allocates from a value it reads.
struct Reader<'a> {
    data: &'a [u8],
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data }
    }

    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        if n > self.data.len() {
            return None;
        }
        let (head, tail) = self.data.split_at(n);
        self.data = tail;
        Some(head)
    }

    fn u32(&mut self) -> Option<u32> {
        let bytes = <[u8; 4]>::try_from(self.take(4)?).ok()?;
        Some(u32::from_le_bytes(bytes))
    }

    fn u64(&mut self) -> Option<u64> {
        let bytes = <[u8; 8]>::try_from(self.take(8)?).ok()?;
        Some(u64::from_le_bytes(bytes))
    }

    fn port_name(&mut self) -> Option<PortName> {
        let v1 = self.u64()?;
        let v2 = self.u64()?;
        Some(PortName::new(v1, v2))
    }

    fn node_name(&mut self) -> Option<NodeName> {
        let v1 = self.u64()?;
        let v2 = self.u64()?;
        Some(NodeName::new(v1, v2))
    }

    fn port_descriptor(&mut self) -> Option<PortDescriptor> {
        let peer_node_name = self.node_name()?;
        let peer_port_name = self.port_name()?;
        let referring_node_name = self.node_name()?;
        let referring_port_name = self.port_name()?;
        let next_sequence_num_to_send = self.u64()?;
        let next_sequence_num_to_receive = self.u64()?;
        let last_sequence_num_to_receive = self.u64()?;
        let peer_closed = self.take(1)?[0] != 0;
        let padding = <[u8; 7]>::try_from(self.take(7)?).ok()?;
        Some(PortDescriptor {
            peer_node_name,
            peer_port_name,
            referring_node_name,
            referring_port_name,
            next_sequence_num_to_send,
            next_sequence_num_to_receive,
            last_sequence_num_to_receive,
            peer_closed,
            padding,
        })
    }
}

fn put_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn put_u64(out: &mut Vec<u8>, value: u64) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn put_name(out: &mut Vec<u8>, name: &PortName) {
    put_u64(out, name.v1);
    put_u64(out, name.v2);
}

fn put_node_name(out: &mut Vec<u8>, name: &NodeName) {
    put_u64(out, name.v1);
    put_u64(out, name.v2);
}

fn put_port_descriptor(out: &mut Vec<u8>, descriptor: &PortDescriptor) {
    put_node_name(out, &descriptor.peer_node_name);
    put_name(out, &descriptor.peer_port_name);
    put_node_name(out, &descriptor.referring_node_name);
    put_name(out, &descriptor.referring_port_name);
    put_u64(out, descriptor.next_sequence_num_to_send);
    put_u64(out, descriptor.next_sequence_num_to_receive);
    put_u64(out, descriptor.last_sequence_num_to_receive);
    out.push(u8::from(descriptor.peer_closed));
    out.extend_from_slice(&descriptor.padding);
}

/// `mojo_legacy::core::ports::Event`, as an enum over the event types.
pub enum Event {
    UserMessage(UserMessageEvent),
    PortAccepted(PortAcceptedEvent),
    ObserveProxy(ObserveProxyEvent),
    ObserveProxyAck(ObserveProxyAckEvent),
    ObserveClosure(ObserveClosureEvent),
    MergePort(MergePortEvent),
    UserMessageReadAckRequest(UserMessageReadAckRequestEvent),
    UserMessageReadAck(UserMessageReadAckEvent),
    UpdatePreviousPeer(UpdatePreviousPeerEvent),
}

/// Converts a [`ScopedEvent`] to one event type, as `Event::Cast<T>` does.
pub trait CastEvent: Sized {
    /// Returns the event if it has this type, or gives it back otherwise.
    fn from_event(event: ScopedEvent) -> Result<Self, ScopedEvent>;
}

macro_rules! event_variant {
    ($ty:ident, $variant:ident) => {
        impl CastEvent for $ty {
            fn from_event(event: ScopedEvent) -> Result<Self, ScopedEvent> {
                match *event {
                    Event::$variant(inner) => Ok(inner),
                    other => Err(Box::new(other)),
                }
            }
        }
    };
}

event_variant!(UserMessageEvent, UserMessage);
event_variant!(PortAcceptedEvent, PortAccepted);
event_variant!(ObserveProxyEvent, ObserveProxy);
event_variant!(ObserveProxyAckEvent, ObserveProxyAck);
event_variant!(ObserveClosureEvent, ObserveClosure);
event_variant!(MergePortEvent, MergePort);
event_variant!(UserMessageReadAckRequestEvent, UserMessageReadAckRequest);
event_variant!(UserMessageReadAckEvent, UserMessageReadAck);
event_variant!(UpdatePreviousPeerEvent, UpdatePreviousPeer);

impl Event {
    /// `Event::Deserialize`: parses a serialized event. Returns `None` if the
    /// buffer is too short, the type is unknown, or the body is malformed.
    pub fn deserialize(buffer: &[u8]) -> Option<ScopedEvent> {
        if buffer.len() < HEADER_SIZE {
            return None;
        }
        let mut reader = Reader::new(buffer);
        let event_type = EventType::from_wire(reader.u32()?)?;
        let _padding = reader.u32()?;
        let port_name = reader.port_name()?;
        let from_port = reader.port_name()?;
        let control_sequence_num = reader.u64()?;
        let body = reader.data;
        let event = match event_type {
            EventType::UserMessage => Event::UserMessage(UserMessageEvent::deserialize(
                port_name,
                from_port,
                control_sequence_num,
                body,
            )?),
            EventType::PortAccepted => Event::PortAccepted(PortAcceptedEvent::deserialize(
                port_name,
                from_port,
                control_sequence_num,
                body,
            )?),
            EventType::ObserveProxy => Event::ObserveProxy(ObserveProxyEvent::deserialize(
                port_name,
                from_port,
                control_sequence_num,
                body,
            )?),
            EventType::ObserveProxyAck => {
                Event::ObserveProxyAck(ObserveProxyAckEvent::deserialize(
                    port_name,
                    from_port,
                    control_sequence_num,
                    body,
                )?)
            }
            EventType::ObserveClosure => Event::ObserveClosure(ObserveClosureEvent::deserialize(
                port_name,
                from_port,
                control_sequence_num,
                body,
            )?),
            EventType::MergePort => Event::MergePort(MergePortEvent::deserialize(
                port_name,
                from_port,
                control_sequence_num,
                body,
            )?),
            EventType::UserMessageReadAckRequest => {
                Event::UserMessageReadAckRequest(UserMessageReadAckRequestEvent::deserialize(
                    port_name,
                    from_port,
                    control_sequence_num,
                    body,
                )?)
            }
            EventType::UserMessageReadAck => {
                Event::UserMessageReadAck(UserMessageReadAckEvent::deserialize(
                    port_name,
                    from_port,
                    control_sequence_num,
                    body,
                )?)
            }
            EventType::UpdatePreviousPeer => {
                Event::UpdatePreviousPeer(UpdatePreviousPeerEvent::deserialize(
                    port_name,
                    from_port,
                    control_sequence_num,
                    body,
                )?)
            }
        };
        Some(Box::new(event))
    }

    /// `Event::Cast<T>`: converts the event to type `T`. If the event has
    /// another type, the event is given back unchanged.
    pub fn cast<T: CastEvent>(event: ScopedEvent) -> Result<Box<T>, ScopedEvent> {
        T::from_event(event).map(Box::new)
    }

    fn header(&self) -> &EventHeader {
        match self {
            Event::UserMessage(e) => &e.header,
            Event::PortAccepted(e) => &e.header,
            Event::ObserveProxy(e) => &e.header,
            Event::ObserveProxyAck(e) => &e.header,
            Event::ObserveClosure(e) => &e.header,
            Event::MergePort(e) => &e.header,
            Event::UserMessageReadAckRequest(e) => &e.header,
            Event::UserMessageReadAck(e) => &e.header,
            Event::UpdatePreviousPeer(e) => &e.header,
        }
    }

    fn header_mut(&mut self) -> &mut EventHeader {
        match self {
            Event::UserMessage(e) => &mut e.header,
            Event::PortAccepted(e) => &mut e.header,
            Event::ObserveProxy(e) => &mut e.header,
            Event::ObserveProxyAck(e) => &mut e.header,
            Event::ObserveClosure(e) => &mut e.header,
            Event::MergePort(e) => &mut e.header,
            Event::UserMessageReadAckRequest(e) => &mut e.header,
            Event::UserMessageReadAck(e) => &mut e.header,
            Event::UpdatePreviousPeer(e) => &mut e.header,
        }
    }

    /// `Event::type()`.
    pub fn event_type(&self) -> EventType {
        match self {
            Event::UserMessage(_) => EventType::UserMessage,
            Event::PortAccepted(_) => EventType::PortAccepted,
            Event::ObserveProxy(_) => EventType::ObserveProxy,
            Event::ObserveProxyAck(_) => EventType::ObserveProxyAck,
            Event::ObserveClosure(_) => EventType::ObserveClosure,
            Event::MergePort(_) => EventType::MergePort,
            Event::UserMessageReadAckRequest(_) => EventType::UserMessageReadAckRequest,
            Event::UserMessageReadAck(_) => EventType::UserMessageReadAck,
            Event::UpdatePreviousPeer(_) => EventType::UpdatePreviousPeer,
        }
    }

    /// `Event::port_name()`.
    pub fn port_name(&self) -> PortName {
        self.header().port_name
    }

    /// `Event::set_port_name()`.
    pub fn set_port_name(&mut self, port_name: PortName) {
        self.header_mut().port_name = port_name;
    }

    /// `Event::from_port()`.
    pub fn from_port(&self) -> PortName {
        self.header().from_port
    }

    /// `Event::set_from_port()`.
    pub fn set_from_port(&mut self, from_port: PortName) {
        self.header_mut().from_port = from_port;
    }

    /// `Event::control_sequence_num()`.
    pub fn control_sequence_num(&self) -> u64 {
        self.header().control_sequence_num
    }

    /// `Event::set_control_sequence_num()`.
    pub fn set_control_sequence_num(&mut self, control_sequence_num: u64) {
        self.header_mut().control_sequence_num = control_sequence_num;
    }

    /// `Event::GetSerializedSize()`. The sum is saturated at `usize::MAX`
    /// instead of crashing; no event can reach that size in memory.
    pub fn serialized_size(&self) -> usize {
        HEADER_SIZE.saturating_add(self.serialized_data_size())
    }

    /// `Event::Serialize()`. Returns the bytes, which are `serialized_size()`
    /// long, instead of writing into a caller's buffer.
    pub fn serialize(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.serialized_size());
        put_u32(&mut out, self.event_type() as u32);
        put_u32(&mut out, 0);
        let header = self.header();
        put_name(&mut out, &header.port_name);
        put_name(&mut out, &header.from_port);
        put_u64(&mut out, header.control_sequence_num);
        self.serialize_data(&mut out);
        out
    }

    /// `Event::CloneForBroadcast()`. Only `ObserveProxy` events can be
    /// broadcast; for the others this is `None`.
    pub fn clone_for_broadcast(&self) -> Option<ScopedEvent> {
        match self {
            Event::ObserveProxy(e) => e
                .clone_for_broadcast()
                .map(|e| Box::new(Event::ObserveProxy(e))),
            _ => None,
        }
    }

    fn serialized_data_size(&self) -> usize {
        match self {
            Event::UserMessage(e) => e.serialized_data_size(),
            Event::PortAccepted(e) => e.serialized_data_size(),
            Event::ObserveProxy(e) => e.serialized_data_size(),
            Event::ObserveProxyAck(e) => e.serialized_data_size(),
            Event::ObserveClosure(e) => e.serialized_data_size(),
            Event::MergePort(e) => e.serialized_data_size(),
            Event::UserMessageReadAckRequest(e) => e.serialized_data_size(),
            Event::UserMessageReadAck(e) => e.serialized_data_size(),
            Event::UpdatePreviousPeer(e) => e.serialized_data_size(),
        }
    }

    fn serialize_data(&self, out: &mut Vec<u8>) {
        match self {
            Event::UserMessage(e) => e.serialize_data(out),
            Event::PortAccepted(e) => e.serialize_data(out),
            Event::ObserveProxy(e) => e.serialize_data(out),
            Event::ObserveProxyAck(e) => e.serialize_data(out),
            Event::ObserveClosure(e) => e.serialize_data(out),
            Event::MergePort(e) => e.serialize_data(out),
            Event::UserMessageReadAckRequest(e) => e.serialize_data(out),
            Event::UserMessageReadAck(e) => e.serialize_data(out),
            Event::UpdatePreviousPeer(e) => e.serialize_data(out),
        }
    }
}

/// `UserMessageEvent`: an arbitrary user message, with the ports that it
/// carries.
pub struct UserMessageEvent {
    header: EventHeader,
    sequence_num: u64,
    port_descriptors: Vec<PortDescriptor>,
    ports: Vec<PortName>,
    message: Option<Box<dyn UserMessage>>,
}

impl UserMessageEvent {
    /// `UserMessageEvent(size_t num_ports)`: the control sequence number is
    /// `u64::MAX`, as the C++ `-1`.
    pub fn new(num_ports: usize) -> Self {
        let mut event = Self {
            header: EventHeader::new(INVALID_PORT_NAME, INVALID_PORT_NAME, u64::MAX),
            sequence_num: 0,
            port_descriptors: Vec::new(),
            ports: Vec::new(),
            message: None,
        };
        event.reserve_ports(num_ports);
        event
    }

    /// The constructor that `Deserialize` uses.
    fn with_header(
        port_name: PortName,
        from_port: PortName,
        control_sequence_num: u64,
        sequence_num: u64,
    ) -> Self {
        Self {
            header: EventHeader::new(port_name, from_port, control_sequence_num),
            sequence_num,
            port_descriptors: Vec::new(),
            ports: Vec::new(),
            message: None,
        }
    }

    /// `AttachMessage()`. A message that is already attached is replaced, and
    /// the C++ `DCHECK` that it was empty is a `debug_assert`.
    pub fn attach_message(&mut self, message: Box<dyn UserMessage>) {
        debug_assert!(self.message.is_none());
        self.message = Some(message);
    }

    /// `HasMessage()`.
    pub fn has_message(&self) -> bool {
        self.message.is_some()
    }

    /// `GetMessage<T>()`. Returns the message if its type info is `type_info`.
    /// Rust cannot cast a trait object to a concrete type here, so the caller
    /// gets the trait object. If there is no message, or it has another type,
    /// this is `None`, where the C++ `DCHECK`s fail.
    pub fn get_message(&self, type_info: &'static TypeInfo) -> Option<&dyn UserMessage> {
        let message = self.message.as_deref()?;
        std::ptr::eq(message.type_info(), type_info).then_some(message)
    }

    /// `GetMessage<T>()` for a message that can be changed.
    pub fn get_message_mut(
        &mut self,
        type_info: &'static TypeInfo,
    ) -> Option<&mut dyn UserMessage> {
        let message = self.message.as_deref_mut()?;
        std::ptr::eq(message.type_info(), type_info).then_some(message)
    }

    /// `ReservePorts()`: sets the number of ports, which are cleared.
    pub fn reserve_ports(&mut self, num_ports: usize) {
        self.port_descriptors
            .resize_with(num_ports, PortDescriptor::default);
        self.ports.resize_with(num_ports, PortName::default);
    }

    /// `NotifyWillBeRoutedExternally()`. `None` if there is no message, where
    /// the C++ `DCHECK` fails.
    pub fn notify_will_be_routed_externally(&mut self) -> Option<bool> {
        self.message
            .as_mut()
            .map(|message| message.will_be_routed_externally())
    }

    /// `sequence_num()`.
    pub fn sequence_num(&self) -> u64 {
        self.sequence_num
    }

    /// `set_sequence_num()`.
    pub fn set_sequence_num(&mut self, sequence_num: u64) {
        self.sequence_num = sequence_num;
    }

    /// `num_ports()`.
    pub fn num_ports(&self) -> usize {
        self.ports.len()
    }

    /// `port_descriptors()`.
    pub fn port_descriptors(&self) -> &[PortDescriptor] {
        &self.port_descriptors
    }

    /// `port_descriptors()` for changes.
    pub fn port_descriptors_mut(&mut self) -> &mut [PortDescriptor] {
        &mut self.port_descriptors
    }

    /// `ports()`.
    pub fn ports(&self) -> &[PortName] {
        &self.ports
    }

    /// `ports()` for changes.
    pub fn ports_mut(&mut self) -> &mut [PortName] {
        &mut self.ports
    }

    /// `UserMessageEvent::Deserialize()`.
    pub fn deserialize(
        port_name: PortName,
        from_port: PortName,
        control_sequence_num: u64,
        buffer: &[u8],
    ) -> Option<Self> {
        let mut reader = Reader::new(buffer);
        if buffer.len() < USER_MESSAGE_DATA_SIZE {
            return None;
        }
        let sequence_num = reader.u64()?;
        let num_ports = usize::try_from(reader.u32()?).ok()?;
        let _padding = reader.u32()?;
        // The count is checked against the length of the buffer before any
        // memory is reserved for the ports.
        let port_data_size = num_ports.checked_mul(PORT_DESCRIPTOR_SIZE + PORT_NAME_SIZE)?;
        let total_size = port_data_size.checked_add(USER_MESSAGE_DATA_SIZE)?;
        if buffer.len() < total_size {
            return None;
        }
        let mut event = Self::with_header(port_name, from_port, control_sequence_num, sequence_num);
        event.reserve_ports(num_ports);
        for descriptor in event.port_descriptors.iter_mut() {
            *descriptor = reader.port_descriptor()?;
        }
        for name in event.ports.iter_mut() {
            *name = reader.port_name()?;
        }
        Some(event)
    }

    /// `GetSizeIfSerialized()`: the size of the message, or zero if there is
    /// none.
    pub fn get_size_if_serialized(&self) -> usize {
        self.message
            .as_ref()
            .map_or(0, |message| message.get_size_if_serialized())
    }

    fn serialized_data_size(&self) -> usize {
        self.ports
            .len()
            .saturating_mul(PORT_DESCRIPTOR_SIZE + PORT_NAME_SIZE)
            .saturating_add(USER_MESSAGE_DATA_SIZE)
    }

    fn serialize_data(&self, out: &mut Vec<u8>) {
        put_u64(out, self.sequence_num);
        debug_assert!(u32::try_from(self.ports.len()).is_ok());
        put_u32(out, self.ports.len() as u32);
        put_u32(out, 0);
        for descriptor in &self.port_descriptors {
            put_port_descriptor(out, descriptor);
        }
        for name in &self.ports {
            put_name(out, name);
        }
    }
}

/// `PortAcceptedEvent`. It has no body.
pub struct PortAcceptedEvent {
    header: EventHeader,
}

impl PortAcceptedEvent {
    /// The constructor.
    pub fn new(port_name: PortName, from_port: PortName, control_sequence_num: u64) -> Self {
        Self {
            header: EventHeader::new(port_name, from_port, control_sequence_num),
        }
    }

    /// `PortAcceptedEvent::Deserialize()`. The body is ignored, as in C++.
    pub fn deserialize(
        port_name: PortName,
        from_port: PortName,
        control_sequence_num: u64,
        _buffer: &[u8],
    ) -> Option<Self> {
        Some(Self::new(port_name, from_port, control_sequence_num))
    }

    fn serialized_data_size(&self) -> usize {
        0
    }

    fn serialize_data(&self, _out: &mut Vec<u8>) {}
}

/// `ObserveProxyEvent`: names the proxy and the port that it forwards to.
pub struct ObserveProxyEvent {
    header: EventHeader,
    proxy_node_name: NodeName,
    proxy_port_name: PortName,
    proxy_target_node_name: NodeName,
    proxy_target_port_name: PortName,
}

impl ObserveProxyEvent {
    /// The constructor.
    pub fn new(
        port_name: PortName,
        from_port: PortName,
        control_sequence_num: u64,
        proxy_node_name: NodeName,
        proxy_port_name: PortName,
        proxy_target_node_name: NodeName,
        proxy_target_port_name: PortName,
    ) -> Self {
        Self {
            header: EventHeader::new(port_name, from_port, control_sequence_num),
            proxy_node_name,
            proxy_port_name,
            proxy_target_node_name,
            proxy_target_port_name,
        }
    }

    /// `proxy_node_name()`.
    pub fn proxy_node_name(&self) -> NodeName {
        self.proxy_node_name
    }

    /// `proxy_port_name()`.
    pub fn proxy_port_name(&self) -> PortName {
        self.proxy_port_name
    }

    /// `proxy_target_node_name()`.
    pub fn proxy_target_node_name(&self) -> NodeName {
        self.proxy_target_node_name
    }

    /// `proxy_target_port_name()`.
    pub fn proxy_target_port_name(&self) -> PortName {
        self.proxy_target_port_name
    }

    /// `ObserveProxyEvent::Deserialize()`.
    pub fn deserialize(
        port_name: PortName,
        from_port: PortName,
        control_sequence_num: u64,
        buffer: &[u8],
    ) -> Option<Self> {
        let mut reader = Reader::new(buffer);
        let proxy_node_name = reader.node_name()?;
        let proxy_port_name = reader.port_name()?;
        let proxy_target_node_name = reader.node_name()?;
        let proxy_target_port_name = reader.port_name()?;
        Some(Self::new(
            port_name,
            from_port,
            control_sequence_num,
            proxy_node_name,
            proxy_port_name,
            proxy_target_node_name,
            proxy_target_port_name,
        ))
    }

    fn serialized_data_size(&self) -> usize {
        4 * NAME_SIZE
    }

    fn serialize_data(&self, out: &mut Vec<u8>) {
        put_node_name(out, &self.proxy_node_name);
        put_name(out, &self.proxy_port_name);
        put_node_name(out, &self.proxy_target_node_name);
        put_name(out, &self.proxy_target_port_name);
    }

    /// `CloneForBroadcast()`. Events aimed at a specific port are not
    /// broadcast, so that a node cannot use a broadcast to get past the
    /// sender check.
    fn clone_for_broadcast(&self) -> Option<Self> {
        if self.header.port_name != INVALID_PORT_NAME {
            return None;
        }
        Some(Self::new(
            self.header.port_name,
            self.header.from_port,
            self.header.control_sequence_num,
            self.proxy_node_name,
            self.proxy_port_name,
            self.proxy_target_node_name,
            self.proxy_target_port_name,
        ))
    }
}

/// `ObserveProxyAckEvent`.
pub struct ObserveProxyAckEvent {
    header: EventHeader,
    last_sequence_num: u64,
}

impl ObserveProxyAckEvent {
    /// The constructor.
    pub fn new(
        port_name: PortName,
        from_port: PortName,
        control_sequence_num: u64,
        last_sequence_num: u64,
    ) -> Self {
        Self {
            header: EventHeader::new(port_name, from_port, control_sequence_num),
            last_sequence_num,
        }
    }

    /// `last_sequence_num()`.
    pub fn last_sequence_num(&self) -> u64 {
        self.last_sequence_num
    }

    /// `ObserveProxyAckEvent::Deserialize()`.
    pub fn deserialize(
        port_name: PortName,
        from_port: PortName,
        control_sequence_num: u64,
        buffer: &[u8],
    ) -> Option<Self> {
        let last_sequence_num = Reader::new(buffer).u64()?;
        Some(Self::new(
            port_name,
            from_port,
            control_sequence_num,
            last_sequence_num,
        ))
    }

    fn serialized_data_size(&self) -> usize {
        8
    }

    fn serialize_data(&self, out: &mut Vec<u8>) {
        put_u64(out, self.last_sequence_num);
    }
}

/// `ObserveClosureEvent`.
pub struct ObserveClosureEvent {
    header: EventHeader,
    last_sequence_num: u64,
}

impl ObserveClosureEvent {
    /// The constructor.
    pub fn new(
        port_name: PortName,
        from_port: PortName,
        control_sequence_num: u64,
        last_sequence_num: u64,
    ) -> Self {
        Self {
            header: EventHeader::new(port_name, from_port, control_sequence_num),
            last_sequence_num,
        }
    }

    /// `last_sequence_num()`.
    pub fn last_sequence_num(&self) -> u64 {
        self.last_sequence_num
    }

    /// `set_last_sequence_num()`.
    pub fn set_last_sequence_num(&mut self, last_sequence_num: u64) {
        self.last_sequence_num = last_sequence_num;
    }

    /// `ObserveClosureEvent::Deserialize()`.
    pub fn deserialize(
        port_name: PortName,
        from_port: PortName,
        control_sequence_num: u64,
        buffer: &[u8],
    ) -> Option<Self> {
        let last_sequence_num = Reader::new(buffer).u64()?;
        Some(Self::new(
            port_name,
            from_port,
            control_sequence_num,
            last_sequence_num,
        ))
    }

    fn serialized_data_size(&self) -> usize {
        8
    }

    fn serialize_data(&self, out: &mut Vec<u8>) {
        put_u64(out, self.last_sequence_num);
    }
}

/// `MergePortEvent`: asks for the port `new_port_name` to be merged in.
pub struct MergePortEvent {
    header: EventHeader,
    new_port_name: PortName,
    new_port_descriptor: PortDescriptor,
}

impl MergePortEvent {
    /// The constructor.
    pub fn new(
        port_name: PortName,
        from_port: PortName,
        control_sequence_num: u64,
        new_port_name: PortName,
        new_port_descriptor: PortDescriptor,
    ) -> Self {
        Self {
            header: EventHeader::new(port_name, from_port, control_sequence_num),
            new_port_name,
            new_port_descriptor,
        }
    }

    /// `new_port_name()`.
    pub fn new_port_name(&self) -> PortName {
        self.new_port_name
    }

    /// `new_port_descriptor()`.
    pub fn new_port_descriptor(&self) -> &PortDescriptor {
        &self.new_port_descriptor
    }

    /// `MergePortEvent::Deserialize()`.
    pub fn deserialize(
        port_name: PortName,
        from_port: PortName,
        control_sequence_num: u64,
        buffer: &[u8],
    ) -> Option<Self> {
        let mut reader = Reader::new(buffer);
        let new_port_name = reader.port_name()?;
        let new_port_descriptor = reader.port_descriptor()?;
        Some(Self::new(
            port_name,
            from_port,
            control_sequence_num,
            new_port_name,
            new_port_descriptor,
        ))
    }

    fn serialized_data_size(&self) -> usize {
        NAME_SIZE + PORT_DESCRIPTOR_SIZE
    }

    fn serialize_data(&self, out: &mut Vec<u8>) {
        put_name(out, &self.new_port_name);
        put_port_descriptor(out, &self.new_port_descriptor);
    }
}

/// `UserMessageReadAckRequestEvent`.
pub struct UserMessageReadAckRequestEvent {
    header: EventHeader,
    sequence_num_to_acknowledge: u64,
}

impl UserMessageReadAckRequestEvent {
    /// The constructor.
    pub fn new(
        port_name: PortName,
        from_port: PortName,
        control_sequence_num: u64,
        sequence_num_to_acknowledge: u64,
    ) -> Self {
        Self {
            header: EventHeader::new(port_name, from_port, control_sequence_num),
            sequence_num_to_acknowledge,
        }
    }

    /// `sequence_num_to_acknowledge()`.
    pub fn sequence_num_to_acknowledge(&self) -> u64 {
        self.sequence_num_to_acknowledge
    }

    /// `UserMessageReadAckRequestEvent::Deserialize()`.
    pub fn deserialize(
        port_name: PortName,
        from_port: PortName,
        control_sequence_num: u64,
        buffer: &[u8],
    ) -> Option<Self> {
        let sequence_num_to_acknowledge = Reader::new(buffer).u64()?;
        Some(Self::new(
            port_name,
            from_port,
            control_sequence_num,
            sequence_num_to_acknowledge,
        ))
    }

    fn serialized_data_size(&self) -> usize {
        8
    }

    fn serialize_data(&self, out: &mut Vec<u8>) {
        put_u64(out, self.sequence_num_to_acknowledge);
    }
}

/// `UserMessageReadAckEvent`.
pub struct UserMessageReadAckEvent {
    header: EventHeader,
    sequence_num_acknowledged: u64,
}

impl UserMessageReadAckEvent {
    /// The constructor.
    pub fn new(
        port_name: PortName,
        from_port: PortName,
        control_sequence_num: u64,
        sequence_num_acknowledged: u64,
    ) -> Self {
        Self {
            header: EventHeader::new(port_name, from_port, control_sequence_num),
            sequence_num_acknowledged,
        }
    }

    /// `sequence_num_acknowledged()`.
    pub fn sequence_num_acknowledged(&self) -> u64 {
        self.sequence_num_acknowledged
    }

    /// `UserMessageReadAckEvent::Deserialize()`.
    pub fn deserialize(
        port_name: PortName,
        from_port: PortName,
        control_sequence_num: u64,
        buffer: &[u8],
    ) -> Option<Self> {
        let sequence_num_acknowledged = Reader::new(buffer).u64()?;
        Some(Self::new(
            port_name,
            from_port,
            control_sequence_num,
            sequence_num_acknowledged,
        ))
    }

    fn serialized_data_size(&self) -> usize {
        8
    }

    fn serialize_data(&self, out: &mut Vec<u8>) {
        put_u64(out, self.sequence_num_acknowledged);
    }
}

/// `UpdatePreviousPeerEvent`.
pub struct UpdatePreviousPeerEvent {
    header: EventHeader,
    new_node_name: NodeName,
    new_port_name: PortName,
}

impl UpdatePreviousPeerEvent {
    /// The constructor.
    pub fn new(
        port_name: PortName,
        from_port: PortName,
        control_sequence_num: u64,
        new_node_name: NodeName,
        new_port_name: PortName,
    ) -> Self {
        Self {
            header: EventHeader::new(port_name, from_port, control_sequence_num),
            new_node_name,
            new_port_name,
        }
    }

    /// `new_node_name()`.
    pub fn new_node_name(&self) -> NodeName {
        self.new_node_name
    }

    /// `new_port_name()`.
    pub fn new_port_name(&self) -> PortName {
        self.new_port_name
    }

    /// `UpdatePreviousPeerEvent::Deserialize()`.
    pub fn deserialize(
        port_name: PortName,
        from_port: PortName,
        control_sequence_num: u64,
        buffer: &[u8],
    ) -> Option<Self> {
        let mut reader = Reader::new(buffer);
        let new_node_name = reader.node_name()?;
        let new_port_name = reader.port_name()?;
        Some(Self::new(
            port_name,
            from_port,
            control_sequence_num,
            new_node_name,
            new_port_name,
        ))
    }

    fn serialized_data_size(&self) -> usize {
        2 * NAME_SIZE
    }

    fn serialize_data(&self, out: &mut Vec<u8>) {
        put_node_name(out, &self.new_node_name);
        put_name(out, &self.new_port_name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(v1: u64, v2: u64) -> PortName {
        PortName::new(v1, v2)
    }

    #[test]
    fn header_round_trip_for_port_accepted() {
        let event = Event::PortAccepted(PortAcceptedEvent::new(name(1, 2), name(3, 4), 5));
        let bytes = event.serialize();
        assert_eq!(bytes.len(), HEADER_SIZE);
        assert_eq!(bytes.len(), event.serialized_size());
        let parsed = Event::deserialize(&bytes).expect("valid event");
        assert_eq!(parsed.event_type(), EventType::PortAccepted);
        assert_eq!(parsed.port_name(), name(1, 2));
        assert_eq!(parsed.from_port(), name(3, 4));
        assert_eq!(parsed.control_sequence_num(), 5);
    }

    #[test]
    fn short_or_unknown_buffers_are_rejected() {
        assert!(Event::deserialize(&[0u8; HEADER_SIZE - 1]).is_none());
        let mut bytes =
            Event::PortAccepted(PortAcceptedEvent::new(name(1, 2), name(3, 4), 5)).serialize();
        bytes[0] = 200;
        assert!(Event::deserialize(&bytes).is_none());
    }

    #[test]
    fn truncated_user_message_is_rejected() {
        let mut event = UserMessageEvent::new(2);
        event.set_sequence_num(9);
        let bytes = Event::UserMessage(event).serialize();
        assert!(Event::deserialize(&bytes[..bytes.len() - 1]).is_none());
        assert!(Event::deserialize(&bytes).is_some());
    }

    #[test]
    fn port_count_larger_than_buffer_is_rejected() {
        let event = Event::UserMessage(UserMessageEvent::new(0));
        let mut bytes = event.serialize();
        // The port count is the first u32 after the 8-byte sequence number.
        let count_at = HEADER_SIZE + 8;
        bytes[count_at..count_at + 4].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(Event::deserialize(&bytes).is_none());
    }

    #[test]
    fn only_observe_proxy_broadcasts_and_only_without_port() {
        let broadcast = Event::ObserveProxy(ObserveProxyEvent::new(
            INVALID_PORT_NAME,
            name(1, 1),
            7,
            NodeName::new(1, 2),
            name(3, 4),
            NodeName::new(5, 6),
            name(7, 8),
        ));
        assert!(broadcast.clone_for_broadcast().is_some());
        let targeted = Event::ObserveProxy(ObserveProxyEvent::new(
            name(9, 9),
            name(1, 1),
            7,
            NodeName::new(1, 2),
            name(3, 4),
            NodeName::new(5, 6),
            name(7, 8),
        ));
        assert!(targeted.clone_for_broadcast().is_none());
        let ack = Event::ObserveProxyAck(ObserveProxyAckEvent::new(name(1, 1), name(2, 2), 3, 4));
        assert!(ack.clone_for_broadcast().is_none());
    }

    #[test]
    fn cast_returns_event_when_type_differs() {
        let event: ScopedEvent = Box::new(Event::PortAccepted(PortAcceptedEvent::new(
            name(1, 2),
            name(3, 4),
            5,
        )));
        let event = Event::cast::<UserMessageEvent>(event)
            .err()
            .expect("wrong type");
        assert!(Event::cast::<PortAcceptedEvent>(event).is_ok());
    }

    #[test]
    fn merge_port_round_trip_keeps_descriptor_padding() {
        let descriptor = PortDescriptor {
            peer_closed: true,
            padding: [1, 2, 3, 4, 5, 6, 7],
            ..PortDescriptor::default()
        };
        let event = Event::MergePort(MergePortEvent::new(
            name(1, 2),
            name(3, 4),
            5,
            name(6, 7),
            descriptor,
        ));
        let bytes = event.serialize();
        let parsed = Event::deserialize(&bytes).expect("valid event");
        match *parsed {
            Event::MergePort(merge) => {
                assert_eq!(merge.new_port_name(), name(6, 7));
                assert_eq!(*merge.new_port_descriptor(), descriptor);
            }
            _ => panic!("wrong type"),
        }
    }
}
