// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `sandbox/linux/syscall_broker/broker_simple_message.h` and
//! `broker_simple_message.cc`: a simple, fixed-size message for the broker
//! channel. The message holds entries of two kinds, a byte string with its
//! length and an `int`, and it can be sent with one file descriptor or with
//! several.
//!
//! The system calls `sendmsg`, `recvmsg` and `socketpair` are not in safe
//! std. They are the trait [`MessageSockets`], which the caller supplies. The
//! descriptors are the trait [`ScopedFd`]. Everything else, including the
//! reading of the control messages, is the code of this module.
//!
//! Errors that the C++ reports with `errno` are reported here only as the
//! return value `-1`, or `false` and `None`.

use std::mem::size_of;

/// `base::UnixDomainSocket::kMaxFileDescriptors`: the most descriptors that
/// one message carries.
pub const MAX_FILE_DESCRIPTORS: usize = 16;

/// `MSG_NOSIGNAL` of `<sys/socket.h>`.
pub const MSG_NOSIGNAL: i32 = 0x4000;

/// `MSG_TRUNC` of `<sys/socket.h>`: the datagram was longer than the buffer.
pub const MSG_TRUNC: i32 = 0x20;

/// `MSG_CTRUNC` of `<sys/socket.h>`: control data was lost.
pub const MSG_CTRUNC: i32 = 0x08;

/// A file descriptor that the caller owns. Dropping it closes the descriptor,
/// as `base::ScopedFD` does.
pub trait ScopedFd {
    /// The descriptor, `ScopedFD::get`.
    fn get(&self) -> i32;
}

/// One control message of a received datagram, with the payloads that the
/// port reads.
pub enum ControlMessage {
    /// `SOL_SOCKET` with `SCM_RIGHTS`: the descriptors that came with the
    /// message, in order.
    Rights(Vec<Box<dyn ScopedFd>>),
    /// `SOL_SOCKET` with `SCM_CREDENTIALS`: the `pid` of `struct ucred`.
    Credentials { pid: i32 },
    /// Any other control message. It is not used.
    Other,
}

/// The result of `recvmsg`.
pub struct ReceivedMessage {
    /// The number of bytes of the datagram, or -1 on error. The number is the
    /// full length of the datagram, also when it is longer than the buffer.
    pub len: isize,
    /// `msg_flags` after the call.
    pub msg_flags: i32,
    /// The control messages, in the order that the kernel gives them.
    pub control: Vec<ControlMessage>,
}

/// The system calls that the message uses.
pub trait MessageSockets {
    /// `base::CreateSocketPair`: a `SOCK_SEQPACKET` pair of unix sockets. The
    /// first end is the receiving end, the second is the sending end. Returns
    /// `None` on failure.
    fn create_socket_pair(&mut self) -> Option<(Box<dyn ScopedFd>, Box<dyn ScopedFd>)>;

    /// `sendmsg(fd, ...)` with `data` as the bytes and `fds` as the
    /// descriptors of `SCM_RIGHTS`, with `flags`. Returns the number of bytes
    /// sent, or -1 on error.
    fn sendmsg(&mut self, fd: i32, data: &[u8], fds: &[i32], flags: i32) -> isize;

    /// `recvmsg(fd, ...)` with `flags`, into `buf`. The control buffer has room
    /// for [`MAX_FILE_DESCRIPTORS`] descriptors and one `struct ucred`.
    fn recvmsg(&mut self, fd: i32, buf: &mut [u8], flags: i32) -> ReceivedMessage;
}

/// The kind of an entry, as written in the message.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EntryType {
    Data = 0xBDBD_BD80,
    Int = 0xBDBD_BD81,
}

/// A message of at most [`BrokerSimpleMessage::MAX_MESSAGE_LENGTH`] bytes.
pub struct BrokerSimpleMessage {
    /// Set once a message is read from. It may never be written to then.
    read_only: bool,
    /// Set once a message is written to. It may never be read from then.
    write_only: bool,
    /// Set when an operation fails, so that all later operations fail.
    broken: bool,
    /// The length of the contents of `message`.
    length: usize,
    /// The buffer of the message.
    message: [u8; BrokerSimpleMessage::MAX_MESSAGE_LENGTH],
    /// The next index to read from.
    read_next_offset: usize,
    /// The next index to write to.
    write_next_offset: usize,
}

impl Default for BrokerSimpleMessage {
    fn default() -> Self {
        Self::new()
    }
}

impl BrokerSimpleMessage {
    /// The maximum length of a message in the fixed size buffer.
    pub const MAX_MESSAGE_LENGTH: usize = 4096;

    /// An empty message (`BrokerSimpleMessage()`).
    pub const fn new() -> Self {
        Self {
            read_only: false,
            write_only: false,
            broken: false,
            length: 0,
            message: [0; Self::MAX_MESSAGE_LENGTH],
            read_next_offset: 0,
            write_next_offset: 0,
        }
    }

    /// `SendRecvMsgWithFlags`: a synchronous send of this message over `fd`,
    /// then a wait for the reply on a temporary socket. The temporary socket
    /// is sent as the first descriptor. The reply is read into `reply`, and
    /// its descriptor, if any, is stored in `result_fd`.
    ///
    /// Returns the length of the reply, or -1.
    pub fn send_recv_msg_with_flags(
        &self,
        sys: &mut dyn MessageSockets,
        fd: i32,
        recvmsg_flags: i32,
        result_fd: &mut Option<Box<dyn ScopedFd>>,
        reply: &mut BrokerSimpleMessage,
    ) -> isize {
        self.send_recv_msg_with_flags_multiple_fds(
            sys,
            fd,
            recvmsg_flags,
            &[],
            std::slice::from_mut(result_fd),
            reply,
        )
    }

    /// `SendRecvMsgWithFlagsMultipleFds`: as [`Self::send_recv_msg_with_flags`],
    /// with any number of descriptors in `send_fds`, sent after the temporary
    /// socket. The reply's descriptors are stored in `result_fds`.
    ///
    /// # Panics
    ///
    /// Panics if more than [`MAX_FILE_DESCRIPTORS`] - 1 descriptors are sent.
    pub fn send_recv_msg_with_flags_multiple_fds(
        &self,
        sys: &mut dyn MessageSockets,
        fd: i32,
        recvmsg_flags: i32,
        send_fds: &[i32],
        result_fds: &mut [Option<Box<dyn ScopedFd>>],
        reply: &mut BrokerSimpleMessage,
    ) -> isize {
        assert!(send_fds.len() < MAX_FILE_DESCRIPTORS);

        // This socket pair is only used for the reply and is closed before
        // the function returns.
        let Some((recv_sock, send_sock)) = sys.create_socket_pair() else {
            return -1;
        };

        let mut fds_with_reply_socket = Vec::with_capacity(send_fds.len() + 1);
        fds_with_reply_socket.push(send_sock.get());
        fds_with_reply_socket.extend_from_slice(send_fds);
        if !self.send_msg_multiple_fds(sys, fd, &fds_with_reply_socket) {
            return -1;
        }

        // Close the sending end right away, so that if the peer closes its end
        // before it replies, the receive returns end of file and does not wait.
        drop(send_sock);

        let reply_len =
            reply.recv_msg_with_flags_multiple_fds(sys, recv_sock.get(), recvmsg_flags, result_fds);
        drop(recv_sock);
        if reply_len == -1 {
            return -1;
        }
        reply_len
    }

    /// `SendMsg`: sends this message over `fd`, with `send_fd` if it is not -1.
    /// Returns whether all of the message was sent.
    pub fn send_msg(&self, sys: &mut dyn MessageSockets, fd: i32, send_fd: i32) -> bool {
        let send_fds: &[i32] = if send_fd == -1 {
            &[]
        } else {
            std::slice::from_ref(&send_fd)
        };
        self.send_msg_multiple_fds(sys, fd, send_fds)
    }

    /// `SendMsgMultipleFds`: sends this message over `fd`, with all of
    /// `send_fds`. Returns whether all of the message was sent. A negative
    /// descriptor makes the send fail before anything is sent.
    ///
    /// # Panics
    ///
    /// Panics if more than [`MAX_FILE_DESCRIPTORS`] descriptors are sent.
    pub fn send_msg_multiple_fds(
        &self,
        sys: &mut dyn MessageSockets,
        fd: i32,
        send_fds: &[i32],
    ) -> bool {
        if self.broken {
            return false;
        }
        assert!(send_fds.len() <= MAX_FILE_DESCRIPTORS);
        if send_fds.iter().any(|&send_fd| send_fd < 0) {
            return false;
        }

        // Avoid a SIGPIPE if the other end breaks the connection.
        let r = sys.sendmsg(fd, &self.message[..self.length], send_fds, MSG_NOSIGNAL);
        isize::try_from(self.length).is_ok_and(|length| length == r)
    }

    /// `RecvMsgWithFlags`: receives a message over `fd` into this message, with
    /// at most one descriptor, which is stored in `return_fd`.
    ///
    /// Returns the length of the message, or -1.
    pub fn recv_msg_with_flags(
        &mut self,
        sys: &mut dyn MessageSockets,
        fd: i32,
        flags: i32,
        return_fd: &mut Option<Box<dyn ScopedFd>>,
    ) -> isize {
        self.recv_msg_with_flags_multiple_fds(sys, fd, flags, std::slice::from_mut(return_fd))
    }

    /// `RecvMsgWithFlagsMultipleFds`: receives a message over `fd` into this
    /// message. The descriptors are stored in `return_fds`, in order. A message
    /// with more descriptors than there is room for is refused, and its
    /// descriptors are closed.
    ///
    /// Returns the length of the message, or -1.
    ///
    /// # Panics
    ///
    /// Panics if this message was already read or written, or if more than
    /// [`MAX_FILE_DESCRIPTORS`] descriptors are requested.
    pub fn recv_msg_with_flags_multiple_fds(
        &mut self,
        sys: &mut dyn MessageSockets,
        fd: i32,
        flags: i32,
        return_fds: &mut [Option<Box<dyn ScopedFd>>],
    ) -> isize {
        // The message must be fresh and unused.
        assert!(!self.read_only && !self.write_only);
        assert!(return_fds.len() <= MAX_FILE_DESCRIPTORS);
        // The message should not be written to again.
        self.read_only = true;

        let received = sys.recvmsg(fd, &mut self.message, flags);
        if received.len == -1 {
            return -1;
        }

        // The last descriptors of the control messages are the ones that are
        // kept. The port does not use the sender's process id.
        let mut wire_fds: Option<Vec<Box<dyn ScopedFd>>> = None;
        for control in received.control {
            match control {
                ControlMessage::Rights(fds) => wire_fds = Some(fds),
                ControlMessage::Credentials { pid: _ } | ControlMessage::Other => {}
            }
        }

        if received.msg_flags & (MSG_TRUNC | MSG_CTRUNC) != 0 {
            // The descriptors are closed when they are dropped, and the
            // message is refused.
            return -1;
        }
        let Some(length) = usize::try_from(received.len)
            .ok()
            .filter(|&length| length <= self.message.len())
        else {
            return -1;
        };

        if let Some(wire_fds) = wire_fds {
            // The number of descriptors is limited to the room of return_fds.
            // If there are more, they are closed and the message is refused.
            if wire_fds.len() > return_fds.len() {
                return -1;
            }
            for (slot, wire_fd) in return_fds.iter_mut().zip(wire_fds) {
                *slot = Some(wire_fd);
            }
        }

        self.length = length;
        received.len
    }

    /// `AddStringToMessage`: adds the bytes of `string` up to its first NUL
    /// byte, as `strlen` counts them, with a NUL byte after them. Returns
    /// whether the message has room for it.
    pub fn add_string_to_message(&mut self, string: &[u8]) -> bool {
        let text_len = string
            .iter()
            .position(|&byte| byte == 0)
            .unwrap_or(string.len());
        let mut data = Vec::with_capacity(text_len + 1);
        data.extend_from_slice(&string[..text_len]);
        data.push(0);
        self.add_data_to_message(&data)
    }

    /// `AddDataToMessage`: adds a raw buffer to the message. A string must
    /// include its NUL byte in `data`. Returns whether the message has room
    /// for the data.
    pub fn add_data_to_message(&mut self, data: &[u8]) -> bool {
        if self.read_only || self.broken {
            return false;
        }
        // Message should only be written to going forward.
        self.write_only = true;

        let needed = self
            .length
            .checked_add(size_of::<EntryType>())
            .and_then(|sum| sum.checked_add(size_of::<usize>()))
            .and_then(|sum| sum.checked_add(data.len()));
        if needed.is_none_or(|needed| needed > self.message.len()) {
            self.broken = true;
            return false;
        }

        self.write_bytes(&(EntryType::Data as u32).to_ne_bytes());
        self.write_bytes(&data.len().to_ne_bytes());
        self.write_bytes(data);
        true
    }

    /// `AddIntToMessage`: adds an `int` to the message. Returns whether the
    /// message has room for it.
    pub fn add_int_to_message(&mut self, data: i32) -> bool {
        if self.read_only || self.broken {
            return false;
        }
        // Message should only be written to going forward.
        self.write_only = true;

        let needed = self
            .length
            .checked_add(size_of::<EntryType>())
            .and_then(|sum| sum.checked_add(size_of::<i32>()));
        if needed.is_none_or(|needed| needed > self.message.len()) {
            self.broken = true;
            return false;
        }

        self.write_bytes(&(EntryType::Int as u32).to_ne_bytes());
        self.write_bytes(&data.to_ne_bytes());
        true
    }

    /// `ReadString`: reads the next entry, which must be a string. Returns its
    /// bytes, including the NUL byte at the end. Returns `None` when the entry
    /// is not a string, or when it has no NUL byte at its end.
    pub fn read_string(&mut self) -> Option<&[u8]> {
        let data = self.read_data()?;
        match data.last() {
            Some(0) => Some(data),
            _ => None,
        }
    }

    /// `ReadData`: reads the next entry, which must be a data buffer. Returns
    /// its bytes. Returns `None` when the entry is not a data buffer, or when
    /// the message is broken.
    pub fn read_data(&mut self) -> Option<&[u8]> {
        if self.write_only || self.broken {
            return None;
        }
        // Message should not be written to.
        self.read_only = true;
        if self.read_next_offset > self.length {
            self.broken = true;
            return None;
        }
        if !self.validate_type(EntryType::Data) {
            self.broken = true;
            return None;
        }

        // The length of the data buffer, which is in the message.
        let mut length_bytes = [0u8; size_of::<usize>()];
        if self.read_next_offset + length_bytes.len() > self.length {
            self.broken = true;
            return None;
        }
        self.read_bytes(&mut length_bytes);
        let data_len = usize::from_ne_bytes(length_bytes);

        // The data buffer itself.
        let start = self.read_next_offset;
        let Some(end) = start
            .checked_add(data_len)
            .filter(|&end| end <= self.length)
        else {
            self.broken = true;
            return None;
        };
        self.read_next_offset = end;
        Some(&self.message[start..end])
    }

    /// `ReadInt`: reads the next entry, which must be an `int`. Returns `None`
    /// when the entry is not an `int`, or when the message is broken.
    pub fn read_int(&mut self) -> Option<i32> {
        if self.write_only || self.broken {
            return None;
        }
        // Message should not be written to.
        self.read_only = true;
        if self.read_next_offset > self.length {
            self.broken = true;
            return None;
        }
        if !self.validate_type(EntryType::Int) {
            self.broken = true;
            return None;
        }

        if self.read_next_offset + size_of::<i32>() > self.length {
            self.broken = true;
            return None;
        }
        let mut bytes = [0u8; size_of::<i32>()];
        self.read_bytes(&mut bytes);
        Some(i32::from_ne_bytes(bytes))
    }

    /// `ReadBytes`: copies the next `dest.len()` bytes of the message into
    /// `dest`. The caller has checked that they are in the message.
    fn read_bytes(&mut self, dest: &mut [u8]) {
        let start = self.read_next_offset;
        let end = start + dest.len();
        dest.copy_from_slice(&self.message[start..end]);
        self.read_next_offset = end;
    }

    /// `ValidateType`: reads the next entry type and returns whether it is
    /// `expected_type`.
    fn validate_type(&mut self, expected_type: EntryType) -> bool {
        let mut type_bytes = [0u8; size_of::<EntryType>()];
        if self.read_next_offset + type_bytes.len() > self.length {
            return false;
        }
        self.read_bytes(&mut type_bytes);
        u32::from_ne_bytes(type_bytes) == expected_type as u32
    }

    /// `WriteBytes`: appends `bytes` to the message. The caller has checked
    /// that they fit.
    fn write_bytes(&mut self, bytes: &[u8]) {
        let start = self.write_next_offset;
        let end = start + bytes.len();
        self.message[start..end].copy_from_slice(bytes);
        self.write_next_offset = end;
        self.length = end;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::{HashMap, VecDeque};
    use std::rc::Rc;

    const STDIN_FILENO: i32 = 0;
    const STDOUT_FILENO: i32 = 1;

    /// A descriptor of the fake system. It records its number when it is
    /// dropped, so that the closing can be seen.
    struct FakeDesc {
        fd: i32,
        closed: Rc<RefCell<Vec<i32>>>,
    }

    impl ScopedFd for FakeDesc {
        fn get(&self) -> i32 {
            self.fd
        }
    }

    impl Drop for FakeDesc {
        fn drop(&mut self) {
            self.closed.borrow_mut().push(self.fd);
        }
    }

    /// A datagram in flight: its bytes, and the open files that it passes.
    struct Datagram {
        data: Vec<u8>,
        descs: Vec<u64>,
    }

    /// One end of a socket pair: the other end, and the datagrams it has
    /// received.
    struct Socket {
        peer: u64,
        inbox: VecDeque<Datagram>,
    }

    /// A fake of the system calls. The descriptors are numbers. A file (open
    /// description) is a number too, so `kcmp` is a comparison of these. The
    /// socket pairs are in memory, and `hook` runs after each send, which
    /// lets a test play the peer of a synchronous exchange.
    type Hook = Box<dyn FnMut(&mut FakeSockets)>;

    struct FakeSockets {
        /// The channel ends of the tests. They stay open until the end.
        channels: Vec<Box<dyn ScopedFd>>,
        next_fd: i32,
        next_desc: u64,
        fds: HashMap<i32, u64>,
        sockets: HashMap<u64, Socket>,
        closed: Rc<RefCell<Vec<i32>>>,
        hook: Option<Hook>,
    }

    impl FakeSockets {
        fn new() -> Self {
            // The standard streams are files with the numbers 0, 1 and 2.
            let fds = [(0, 0), (1, 1), (2, 2)].into_iter().collect();
            Self {
                channels: Vec::new(),
                next_fd: 100,
                next_desc: 10,
                fds,
                sockets: HashMap::new(),
                closed: Rc::new(RefCell::new(Vec::new())),
                hook: None,
            }
        }

        fn new_fd(&mut self, desc: u64) -> i32 {
            let fd = self.next_fd;
            self.next_fd += 1;
            self.fds.insert(fd, desc);
            fd
        }

        fn desc(&self, fd: i32) -> Option<u64> {
            self.fds.get(&fd).copied()
        }

        fn fake_fd(&self, fd: i32) -> Box<dyn ScopedFd> {
            Box::new(FakeDesc {
                fd,
                closed: Rc::clone(&self.closed),
            })
        }

        /// `BrokerChannel::CreatePair` with the socket pair of the fake. Returns
        /// the reading end and the writing end.
        fn create_channel(&mut self) -> (i32, i32) {
            let (reader, writer) = self.create_socket_pair().expect("socket pair");
            let fds = (reader.get(), writer.get());
            self.channels.push(reader);
            self.channels.push(writer);
            fds
        }

        /// `kcmp(KCMP_FILE)` of two descriptors, as `CheckKcmpResult` uses it.
        fn same_file(&self, fd1: i32, fd2: i32) -> bool {
            match (self.desc(fd1), self.desc(fd2)) {
                (Some(a), Some(b)) => a == b,
                _ => false,
            }
        }
    }

    impl MessageSockets for FakeSockets {
        fn create_socket_pair(&mut self) -> Option<(Box<dyn ScopedFd>, Box<dyn ScopedFd>)> {
            let first = self.next_desc;
            let second = self.next_desc + 1;
            self.next_desc += 2;
            self.sockets.insert(
                first,
                Socket {
                    peer: second,
                    inbox: VecDeque::new(),
                },
            );
            self.sockets.insert(
                second,
                Socket {
                    peer: first,
                    inbox: VecDeque::new(),
                },
            );
            let recv_fd = self.new_fd(first);
            let send_fd = self.new_fd(second);
            Some((self.fake_fd(recv_fd), self.fake_fd(send_fd)))
        }

        fn sendmsg(&mut self, fd: i32, data: &[u8], fds: &[i32], flags: i32) -> isize {
            assert_eq!(flags, MSG_NOSIGNAL, "the port sends with MSG_NOSIGNAL");
            let Some(desc) = self.desc(fd) else {
                return -1;
            };
            let Some(peer) = self.sockets.get(&desc).map(|socket| socket.peer) else {
                return -1;
            };
            let mut descs = Vec::with_capacity(fds.len());
            for &passed in fds {
                let Some(passed_desc) = self.desc(passed) else {
                    return -1;
                };
                descs.push(passed_desc);
            }
            let Some(peer_socket) = self.sockets.get_mut(&peer) else {
                return -1;
            };
            peer_socket.inbox.push_back(Datagram {
                data: data.to_vec(),
                descs,
            });
            let sent = isize::try_from(data.len()).unwrap_or(-1);
            if let Some(mut hook) = self.hook.take() {
                hook(self);
                self.hook = Some(hook);
            }
            sent
        }

        fn recvmsg(&mut self, fd: i32, buf: &mut [u8], flags: i32) -> ReceivedMessage {
            assert_eq!(flags, 0, "the tests use no recvmsg flags");
            let failed = ReceivedMessage {
                len: -1,
                msg_flags: 0,
                control: Vec::new(),
            };
            let Some(desc) = self.desc(fd) else {
                return failed;
            };
            let Some(socket) = self.sockets.get_mut(&desc) else {
                return failed;
            };
            let Some(datagram) = socket.inbox.pop_front() else {
                return failed;
            };
            let copied = datagram.data.len().min(buf.len());
            buf[..copied].copy_from_slice(&datagram.data[..copied]);
            let msg_flags = if datagram.data.len() > buf.len() {
                MSG_TRUNC
            } else {
                0
            };
            let mut control = Vec::new();
            if !datagram.descs.is_empty() {
                let mut received: Vec<Box<dyn ScopedFd>> = Vec::new();
                for file in datagram.descs {
                    let new_fd = self.new_fd(file);
                    received.push(self.fake_fd(new_fd));
                }
                control.push(ControlMessage::Rights(received));
            }
            ReceivedMessage {
                len: isize::try_from(datagram.data.len()).unwrap_or(-1),
                msg_flags,
                control,
            }
        }
    }

    /// An entry that a test expects to read, as `ExpectedResultValue`.
    #[derive(Clone)]
    enum Expected {
        Data(Vec<u8>),
        Int(i32),
    }

    impl Expected {
        /// The size of the entry in the message.
        fn size(&self) -> usize {
            match self {
                Expected::Data(data) => size_of::<usize>() + data.len() + size_of::<u32>(),
                Expected::Int(_) => size_of::<i32>() + size_of::<u32>(),
            }
        }

        /// Reads the next entry of `message` and returns whether it is this one.
        fn next_message_piece_matches(&self, message: &mut BrokerSimpleMessage) -> bool {
            match self {
                Expected::Data(expected) => match message.read_data() {
                    Some(next) => next.len() == expected.len() && next == expected.as_slice(),
                    None => false,
                },
                Expected::Int(value) => message.read_int() == Some(*value),
            }
        }
    }

    /// The bytes of a data entry, as `WriteDataType` and the length write them.
    fn data_entry(data: &[u8]) -> Vec<u8> {
        let mut entry = (EntryType::Data as u32).to_ne_bytes().to_vec();
        entry.extend_from_slice(&data.len().to_ne_bytes());
        entry.extend_from_slice(data);
        entry
    }

    /// The bytes of an int entry, as `WriteIntType` writes them.
    fn int_entry(value: i32) -> Vec<u8> {
        let mut entry = (EntryType::Int as u32).to_ne_bytes().to_vec();
        entry.extend_from_slice(&value.to_ne_bytes());
        entry
    }

    /// `MessageContentMatches`: the message holds exactly `content`.
    fn message_content_matches(message: &BrokerSimpleMessage, content: &[u8]) -> bool {
        message.message[..message.length] == *content
    }

    /// `SendMsg` of the helper. The check compares the result with -1, as the
    /// C++ does.
    fn send_msg_checked(
        sys: &mut FakeSockets,
        message: &BrokerSimpleMessage,
        fd: i32,
        send_fd: i32,
    ) {
        let sent = message.send_msg(sys, fd, send_fd);
        assert_ne!(-1, i32::from(sent));
    }

    /// The descriptor of a result, or -1 when it holds none.
    fn fd_of(fd: &Option<Box<dyn ScopedFd>>) -> i32 {
        fd.as_ref().map_or(-1, |fd| fd.get())
    }

    /// `RecvMsg` of the helper: receives one message and checks each entry.
    fn recv_msg(sys: &mut FakeSockets, reader: i32, expected: &[Expected]) {
        let mut return_fd = None;
        let mut message = BrokerSimpleMessage::new();
        let len = message.recv_msg_with_flags(sys, reader, 0, &mut return_fd);
        assert!(len >= 0, "RecvMsgWithFlags response invalid");

        let mut expected_message_size = 0;
        for value in expected {
            assert!(value.next_message_piece_matches(&mut message));
            expected_message_size += value.size();
        }
        assert_eq!(expected_message_size as isize, len);
    }

    /// `RecvMsgAndReply` of the helper, run by the peer. It checks the entries,
    /// then replies with `response` over the descriptor that the message passed.
    fn recv_msg_and_reply(
        sys: &mut FakeSockets,
        reader: i32,
        expected: &[Expected],
        response: &[u8],
    ) {
        let mut return_fd = None;
        let mut message = BrokerSimpleMessage::new();
        let len = message.recv_msg_with_flags(sys, reader, 0, &mut return_fd);
        assert!(len > 0);

        let mut expected_message_size = 0;
        for value in expected {
            assert!(value.next_message_piece_matches(&mut message));
            expected_message_size += value.size();
        }
        assert_eq!(expected_message_size, usize::try_from(len).unwrap_or(0));

        let mut response_message = BrokerSimpleMessage::new();
        assert!(response_message.add_string_to_message(response));
        send_msg_checked(sys, &response_message, fd_of(&return_fd), -1);
    }

    /// `RecvMsgBadRead` of the helper, run by the peer.
    fn recv_msg_bad_read(sys: &mut FakeSockets, reader: i32) {
        let mut return_fd = None;
        let mut message = BrokerSimpleMessage::new();
        let len = message.recv_msg_with_flags(sys, reader, 0, &mut return_fd);
        assert!(len >= 0, "RecvMSgWithFlags response invalid");

        // Try to read a string instead of the int.
        assert!(message.read_string().is_none());

        // Now try to read the int. The message is broken at this point.
        assert!(message.read_int().is_none());

        // Now try to read the actual string.
        assert!(message.read_string().is_none());

        let response_message = BrokerSimpleMessage::new();
        send_msg_checked(sys, &response_message, fd_of(&return_fd), -1);
    }

    /// `CheckKcmpResult`: both descriptors are valid, and they are the same
    /// file.
    fn check_kcmp_result(sys: &FakeSockets, fd1: i32, fd2: i32) -> bool {
        if fd1 < 0 || fd2 < 0 {
            return false;
        }
        sys.same_file(fd1, fd2)
    }

    /// Installs the peer of a synchronous exchange: after each send, the peer
    /// receives the message on `reader` and replies.
    fn install_reply_peer(
        sys: &mut FakeSockets,
        reader: i32,
        expected: Vec<Expected>,
        response: &'static [u8],
    ) {
        sys.hook = Some(Box::new(move |sys: &mut FakeSockets| {
            recv_msg_and_reply(sys, reader, &expected, response);
        }));
    }

    #[test]
    fn add_data() {
        let data1 = b"hello, world";
        let data2 = b"foobar";
        let int1 = 42;
        let int2 = 24;

        // Simple string.
        {
            let mut message = BrokerSimpleMessage::new();
            assert!(message.add_data_to_message(data1));
            assert!(message_content_matches(&message, &data_entry(data1)));
        }

        // Simple int.
        {
            let mut message = BrokerSimpleMessage::new();
            assert!(message.add_int_to_message(int1));
            assert!(message_content_matches(&message, &int_entry(int1)));
        }

        // String then int.
        {
            let mut message = BrokerSimpleMessage::new();
            assert!(message.add_data_to_message(data1));
            assert!(message.add_int_to_message(int1));
            let mut expected = data_entry(data1);
            expected.extend(int_entry(int1));
            assert!(message_content_matches(&message, &expected));
        }

        // Int then string.
        {
            let mut message = BrokerSimpleMessage::new();
            assert!(message.add_int_to_message(int1));
            assert!(message.add_data_to_message(data1));
            let mut expected = int_entry(int1);
            expected.extend(data_entry(data1));
            assert!(message_content_matches(&message, &expected));
        }

        // String int string int.
        {
            let mut message = BrokerSimpleMessage::new();
            assert!(message.add_data_to_message(data1));
            assert!(message.add_int_to_message(int1));
            assert!(message.add_data_to_message(data2));
            assert!(message.add_int_to_message(int2));
            let mut expected = data_entry(data1);
            expected.extend(int_entry(int1));
            expected.extend(data_entry(data2));
            expected.extend(int_entry(int2));
            assert!(message_content_matches(&message, &expected));
        }

        // Add too much data.
        {
            let mut message = BrokerSimpleMessage::new();
            let foo = [b'x'; 8192];
            assert!(!message.add_data_to_message(&foo));
        }
    }

    // Regression test for crbug.com/508092637: a data entry whose type, length
    // field and payload exactly fill the message buffer is in bounds and must be
    // accepted, consistent with the bounds check in AddDataToMessage() and with
    // the DCHECK in ReadBytes().
    #[test]
    fn add_data_exactly_fills_message() {
        let payload_size =
            BrokerSimpleMessage::MAX_MESSAGE_LENGTH - size_of::<u32>() - size_of::<usize>();

        let mut filled_message = BrokerSimpleMessage::new();
        let payload = vec![b'x'; payload_size];
        assert!(filled_message.add_data_to_message(&payload));

        // One more byte no longer fits.
        let mut overfull_message = BrokerSimpleMessage::new();
        let too_large = vec![b'x'; payload_size + 1];
        assert!(!overfull_message.add_data_to_message(&too_large));
    }

    #[test]
    fn send_and_recv_msg() {
        let data1 = b"hello, world\0";
        let data2 = b"foobar\0";
        let int1 = 42;
        let int2 = 24;

        // Empty message case.
        {
            let mut sys = FakeSockets::new();
            let (reader, writer) = sys.create_channel();
            let send_message = BrokerSimpleMessage::new();
            send_msg_checked(&mut sys, &send_message, writer, -1);
            recv_msg(&mut sys, reader, &[]);
        }

        // Simple string case.
        {
            let mut sys = FakeSockets::new();
            let (reader, writer) = sys.create_channel();
            let mut send_message = BrokerSimpleMessage::new();
            assert!(send_message.add_data_to_message(data1));
            send_msg_checked(&mut sys, &send_message, writer, -1);
            recv_msg(&mut sys, reader, &[Expected::Data(data1.to_vec())]);
        }

        // Simple int case.
        {
            let mut sys = FakeSockets::new();
            let (reader, writer) = sys.create_channel();
            let mut send_message = BrokerSimpleMessage::new();
            assert!(send_message.add_int_to_message(int1));
            send_msg_checked(&mut sys, &send_message, writer, -1);
            recv_msg(&mut sys, reader, &[Expected::Int(int1)]);
        }

        // Mixed message 1.
        {
            let mut sys = FakeSockets::new();
            let (reader, writer) = sys.create_channel();
            let mut send_message = BrokerSimpleMessage::new();
            assert!(send_message.add_data_to_message(data1));
            assert!(send_message.add_int_to_message(int1));
            send_msg_checked(&mut sys, &send_message, writer, -1);
            recv_msg(
                &mut sys,
                reader,
                &[Expected::Data(data1.to_vec()), Expected::Int(int1)],
            );
        }

        // Mixed message 2.
        {
            let mut sys = FakeSockets::new();
            let (reader, writer) = sys.create_channel();
            let mut send_message = BrokerSimpleMessage::new();
            assert!(send_message.add_int_to_message(int1));
            assert!(send_message.add_data_to_message(data1));
            assert!(send_message.add_data_to_message(data2));
            assert!(send_message.add_int_to_message(int2));
            send_msg_checked(&mut sys, &send_message, writer, -1);
            recv_msg(
                &mut sys,
                reader,
                &[
                    Expected::Int(int1),
                    Expected::Data(data1.to_vec()),
                    Expected::Data(data2.to_vec()),
                    Expected::Int(int2),
                ],
            );
        }
    }

    #[test]
    fn send_recv_msg_synchronous() {
        let data1 = b"hello, world\0";
        let int1 = 42;
        let reply_data1 = b"baz\0";

        // Simple string case.
        {
            let mut sys = FakeSockets::new();
            let (reader, writer) = sys.create_channel();
            install_reply_peer(
                &mut sys,
                reader,
                vec![Expected::Data(data1.to_vec())],
                reply_data1,
            );

            let mut send_message = BrokerSimpleMessage::new();
            assert!(send_message.add_data_to_message(data1));
            let mut reply_message = BrokerSimpleMessage::new();
            let mut returned_fd = None;
            let len = send_message.send_recv_msg_with_flags(
                &mut sys,
                writer,
                0,
                &mut returned_fd,
                &mut reply_message,
            );

            let response_value = Expected::Data(reply_data1.to_vec());
            assert!(response_value.next_message_piece_matches(&mut reply_message));
            assert_eq!(len, response_value.size() as isize);
        }

        // Simple int case.
        {
            let mut sys = FakeSockets::new();
            let (reader, writer) = sys.create_channel();
            install_reply_peer(&mut sys, reader, vec![Expected::Int(int1)], reply_data1);

            let mut send_message = BrokerSimpleMessage::new();
            assert!(send_message.add_int_to_message(int1));
            let mut reply_message = BrokerSimpleMessage::new();
            let mut returned_fd = None;
            let len = send_message.send_recv_msg_with_flags(
                &mut sys,
                writer,
                0,
                &mut returned_fd,
                &mut reply_message,
            );

            let response_value = Expected::Data(reply_data1.to_vec());
            assert!(response_value.next_message_piece_matches(&mut reply_message));
            assert_eq!(len, response_value.size() as isize);
        }

        // Mixed message 1.
        {
            let mut sys = FakeSockets::new();
            let (reader, writer) = sys.create_channel();
            install_reply_peer(
                &mut sys,
                reader,
                vec![Expected::Data(data1.to_vec()), Expected::Int(int1)],
                reply_data1,
            );

            let mut send_message = BrokerSimpleMessage::new();
            assert!(send_message.add_data_to_message(data1));
            assert!(send_message.add_int_to_message(int1));
            let mut reply_message = BrokerSimpleMessage::new();
            let mut returned_fd = None;
            let len = send_message.send_recv_msg_with_flags(
                &mut sys,
                writer,
                0,
                &mut returned_fd,
                &mut reply_message,
            );

            let response_value = Expected::Data(reply_data1.to_vec());
            assert!(response_value.next_message_piece_matches(&mut reply_message));
            assert_eq!(len, response_value.size() as isize);
        }

        // Mixed message 2.
        {
            let mut sys = FakeSockets::new();
            let (reader, writer) = sys.create_channel();
            install_reply_peer(
                &mut sys,
                reader,
                vec![
                    Expected::Data(data1.to_vec()),
                    Expected::Int(int1),
                    Expected::Int(24),
                    Expected::Data(b"foobar\0".to_vec()),
                ],
                reply_data1,
            );

            let mut send_message = BrokerSimpleMessage::new();
            assert!(send_message.add_data_to_message(data1));
            assert!(send_message.add_int_to_message(int1));
            assert!(send_message.add_int_to_message(24));
            assert!(send_message.add_data_to_message(b"foobar\0"));
            let mut reply_message = BrokerSimpleMessage::new();
            let mut returned_fd = None;
            let len = send_message.send_recv_msg_with_flags(
                &mut sys,
                writer,
                0,
                &mut returned_fd,
                &mut reply_message,
            );

            let response_value = Expected::Data(reply_data1.to_vec());
            assert!(response_value.next_message_piece_matches(&mut reply_message));
            assert_eq!(len, response_value.size() as isize);
        }

        // Bad read case.
        {
            let mut sys = FakeSockets::new();
            let (reader, writer) = sys.create_channel();
            sys.hook = Some(Box::new(move |sys: &mut FakeSockets| {
                recv_msg_bad_read(sys, reader);
            }));

            let mut send_message = BrokerSimpleMessage::new();
            assert!(send_message.add_int_to_message(5));
            assert!(send_message.add_string_to_message(b"test"));
            let mut reply_message = BrokerSimpleMessage::new();
            let mut returned_fd = None;
            let len = send_message.send_recv_msg_with_flags(
                &mut sys,
                writer,
                0,
                &mut returned_fd,
                &mut reply_message,
            );

            assert!(len >= 0);
        }
    }

    /// `ReceiveStdoutDupFd`: receives one descriptor, which must be stdout.
    fn receive_stdout_dup_fd(sys: &mut FakeSockets, reader: i32) {
        let mut recv_fd = None;
        let mut msg = BrokerSimpleMessage::new();
        let len = msg.recv_msg_with_flags(sys, reader, 0, &mut recv_fd);
        assert!(len >= 0, "Error on RecvMsgWithFlags");
        assert!(check_kcmp_result(sys, STDOUT_FILENO, fd_of(&recv_fd)));
    }

    /// `ReceiveTwoDupFds`: receives two descriptors, stdout and stdin.
    fn receive_two_dup_fds(sys: &mut FakeSockets, reader: i32) {
        let mut msg = BrokerSimpleMessage::new();
        let mut recv_fds: [Option<Box<dyn ScopedFd>>; 2] = [None, None];
        let len = msg.recv_msg_with_flags_multiple_fds(sys, reader, 0, &mut recv_fds);
        assert!(len >= 0, "Error on RecvMsgWithFlags");

        assert!(check_kcmp_result(sys, STDOUT_FILENO, fd_of(&recv_fds[0])));
        assert!(check_kcmp_result(sys, STDIN_FILENO, fd_of(&recv_fds[1])));
    }

    #[test]
    fn pass_one_fd() {
        let mut sys = FakeSockets::new();
        let (reader, writer) = sys.create_channel();

        // The C++ runs the receiver on the thread pool. The fake runs it after
        // the send, which is the same order of the messages.
        let mut msg = BrokerSimpleMessage::new();
        assert!(msg.add_int_to_message(0));
        assert!(msg.send_msg(&mut sys, writer, STDOUT_FILENO));
        receive_stdout_dup_fd(&mut sys, reader);
    }

    #[test]
    fn pass_two_fds() {
        let mut sys = FakeSockets::new();
        let (reader, writer) = sys.create_channel();

        let mut msg = BrokerSimpleMessage::new();
        assert!(msg.add_int_to_message(0));
        let send_fds = [STDOUT_FILENO, STDIN_FILENO];
        assert!(msg.send_msg_multiple_fds(&mut sys, writer, &send_fds));
        receive_two_dup_fds(&mut sys, reader);
    }

    #[test]
    fn synchronous_pass_two_fds() {
        let mut sys = FakeSockets::new();
        let (reader, writer) = sys.create_channel();

        // `ReceiveThreeFdsSendTwoBack`, run by the peer: it receives the reply
        // socket and the two descriptors, and sends the two back.
        sys.hook = Some(Box::new(move |sys: &mut FakeSockets| {
            let mut msg = BrokerSimpleMessage::new();
            let mut recv_fds: [Option<Box<dyn ScopedFd>>; 3] = [None, None, None];
            let len = msg.recv_msg_with_flags_multiple_fds(sys, reader, 0, &mut recv_fds);
            assert!(len >= 0, "Error on RecvMsgWithFlags");
            assert!(recv_fds[0].is_some());

            if !check_kcmp_result(sys, STDOUT_FILENO, fd_of(&recv_fds[1]))
                || !check_kcmp_result(sys, STDIN_FILENO, fd_of(&recv_fds[2]))
            {
                return;
            }

            let mut resp = BrokerSimpleMessage::new();
            let send_fds = [fd_of(&recv_fds[1]), fd_of(&recv_fds[2])];
            assert!(resp.add_int_to_message(0));
            assert!(resp.send_msg_multiple_fds(sys, fd_of(&recv_fds[0]), &send_fds));
        }));

        let mut msg = BrokerSimpleMessage::new();
        let mut reply = BrokerSimpleMessage::new();
        assert!(msg.add_int_to_message(0));
        let send_fds = [STDOUT_FILENO, STDIN_FILENO];
        let mut result_fds: [Option<Box<dyn ScopedFd>>; 2] = [None, None];
        msg.send_recv_msg_with_flags_multiple_fds(
            &mut sys,
            writer,
            0,
            &send_fds,
            &mut result_fds,
            &mut reply,
        );

        assert!(check_kcmp_result(
            &sys,
            STDOUT_FILENO,
            fd_of(&result_fds[0])
        ));
        assert!(check_kcmp_result(&sys, STDIN_FILENO, fd_of(&result_fds[1])));
    }

    #[test]
    fn received_descriptors_are_closed_when_refused() {
        // A message with two descriptors, received into room for one, is
        // refused, and both of its descriptors are closed.
        let mut sys = FakeSockets::new();
        let (reader, writer) = sys.create_channel();
        let mut msg = BrokerSimpleMessage::new();
        assert!(msg.add_int_to_message(0));
        assert!(msg.send_msg_multiple_fds(&mut sys, writer, &[STDOUT_FILENO, STDIN_FILENO]));

        let before = sys.closed.borrow().len();
        let mut recv = BrokerSimpleMessage::new();
        let mut recv_fds: [Option<Box<dyn ScopedFd>>; 1] = [None];
        assert_eq!(
            recv.recv_msg_with_flags_multiple_fds(&mut sys, reader, 0, &mut recv_fds),
            -1
        );
        assert!(recv_fds[0].is_none());
        assert_eq!(sys.closed.borrow().len() - before, 2);
    }
}
