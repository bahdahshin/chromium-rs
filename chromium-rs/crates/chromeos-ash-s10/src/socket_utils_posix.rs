// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/mojo_proxy/mojo_core/public/cpp/platform/
//! socket_utils_posix.h` and `.cc`: socket helpers that send and receive file
//! descriptors, and accept connections from clients of the same user.
//!
//! The system calls (`send`, `sendmsg`, `recvmsg`, `accept`, `getsockopt` with
//! `SO_PEERCRED`, `geteuid`, `fcntl`) are not in std. They are the methods of
//! [`SocketOs`], which the caller supplies. The logic around them is ported here.
//! The implementation of [`SocketOs`] keeps the `MSG_NOSIGNAL` flag, the `EINTR`
//! retries that the C++ code makes (all but `send`), and the control-message
//! framing of the C++ code.

use std::os::fd::{AsRawFd, OwnedFd, RawFd};

/// `mojo_legacy::kMaxSendmsgHandles`: the most descriptors that one `sendmsg` sends.
pub const MAX_SENDMSG_HANDLES: usize = 128;

/// The errno values that `IsRecoverableError` checks. These are the Linux values
/// (ECONNABORTED 103, EMFILE 24, ENFILE 23, ENOMEM 12, ENOBUFS 105). They were not
/// compared with the errno headers of the source tree.
pub const ECONNABORTED: i32 = 103;
pub const EMFILE: i32 = 24;
pub const ENFILE: i32 = 23;
pub const ENOMEM: i32 = 12;
pub const ENOBUFS: i32 = 105;

/// The result of `recvmsg`, as far as the port uses it.
#[derive(Debug)]
pub struct RecvMsgResult {
    /// The bytes received, or -1 on error, as `recvmsg` returns.
    pub result: isize,
    /// The length of the control data received. 0 means there was none.
    pub control_len: usize,
    /// The descriptors of the `SCM_RIGHTS` control messages, in order.
    pub descriptors: Vec<OwnedFd>,
}

/// The system calls that the socket helpers use. `errno` values are returned as the
/// `Err` of the call.
pub trait SocketOs {
    /// `send(socket, bytes, num_bytes, MSG_NOSIGNAL)`. Unlike the other calls, the
    /// C++ `SocketWrite` does not retry on `EINTR`, so this does not either.
    fn send(&self, socket: RawFd, bytes: &[u8]) -> isize;

    /// `sendmsg` with `MSG_NOSIGNAL`, retried on `EINTR`. The implementation frames
    /// `fds` as one `SCM_RIGHTS` control message. Returns -1 on error.
    fn sendmsg_with_fds(&self, socket: RawFd, iov: &[&[u8]], fds: &[RawFd]) -> isize;

    /// `recvmsg` into `buf`, retried on `EINTR`. Without `block`, the call does not
    /// wait (`MSG_DONTWAIT`). The implementation parses the `SCM_RIGHTS` control
    /// messages into `descriptors`.
    fn recvmsg_with_fds(&self, socket: RawFd, buf: &mut [u8], block: bool) -> RecvMsgResult;

    /// `getsockopt(fd, SOL_SOCKET, SO_PEERCRED)`: the effective uid of the peer, or
    /// the errno.
    fn peer_euid(&self, fd: RawFd) -> Result<u32, i32>;

    /// `geteuid()`.
    fn euid(&self) -> u32;

    /// `accept(server_fd, nullptr, 0)`, retried on `EINTR`.
    fn accept(&self, server_fd: RawFd) -> Result<OwnedFd, i32>;

    /// `base::SetNonBlocking(fd)`.
    fn set_non_blocking(&self, fd: RawFd) -> bool;
}

/// `IsRecoverableError`, for the given errno: a client that went away, or resources
/// that ran out. The server keeps going after these.
fn is_recoverable_error(errno: i32) -> bool {
    errno == ECONNABORTED
        || errno == EMFILE
        || errno == ENFILE
        || errno == ENOMEM
        || errno == ENOBUFS
}

/// `IsPeerAuthorized`: the peer must run as the same effective user as the server.
fn is_peer_authorized(os: &dyn SocketOs, fd: RawFd) -> bool {
    match os.peer_euid(fd) {
        Ok(peer_euid) => {
            if peer_euid != os.euid() {
                // The C++ code logs "Client euid is not authorized" here.
                return false;
            }
            true
        }
        Err(_) => false,
    }
}

/// `SocketWrite`: like `write()`, but handles `EINTR` and never raises `SIGPIPE`.
pub fn socket_write(os: &dyn SocketOs, socket: RawFd, bytes: &[u8]) -> isize {
    os.send(socket, bytes)
}

/// `SendmsgWithHandles`: sends `iov` with the file descriptors `descriptors` attached.
/// Returns the same value as `sendmsg`: -1 on error, otherwise the bytes sent, which
/// may be fewer than the total of `iov`. The descriptors are not closed.
///
/// # Panics
///
/// C++ `CHECK`s that there are at most [`MAX_SENDMSG_HANDLES`] descriptors. The
/// C++ DCHECKs for a non-empty `iov` and `descriptors` are `debug_assert!`s.
pub fn sendmsg_with_handles(
    os: &dyn SocketOs,
    socket: RawFd,
    iov: &[&[u8]],
    descriptors: &[OwnedFd],
) -> isize {
    debug_assert!(!iov.is_empty());
    debug_assert!(!descriptors.is_empty());
    assert!(
        descriptors.len() <= MAX_SENDMSG_HANDLES,
        "too many descriptors for one sendmsg"
    );
    let fds: Vec<RawFd> = descriptors.iter().map(AsRawFd::as_raw_fd).collect();
    debug_assert!(fds.iter().all(|fd| *fd >= 0));
    os.sendmsg_with_fds(socket, iov, &fds)
}

/// `SocketRecvmsg`: receives into `buf`, and fills `descriptors` with the descriptors
/// that arrive. The descriptors are cleared only when there was a control message.
pub fn socket_recvmsg(
    os: &dyn SocketOs,
    socket: RawFd,
    buf: &mut [u8],
    descriptors: &mut Vec<OwnedFd>,
    block: bool,
) -> isize {
    let received = os.recvmsg_with_fds(socket, buf, block);
    if received.result < 0 {
        return received.result;
    }
    if received.control_len == 0 {
        return received.result;
    }
    descriptors.clear();
    descriptors.extend(received.descriptors);
    received.result
}

/// `AcceptSocketConnection`: accepts a connection on `server_fd`. Returns `false` on an
/// unrecoverable error. If no connection was made but the server is still fine, this
/// returns `true` and `connection_fd` is left empty. If `check_peer_user` is set,
/// clients of another user are rejected, and the call returns `true` with no
/// connection.
pub fn accept_socket_connection(
    os: &dyn SocketOs,
    server_fd: RawFd,
    connection_fd: &mut Option<OwnedFd>,
    check_peer_user: bool,
) -> bool {
    *connection_fd = None;
    let accepted = match os.accept(server_fd) {
        Ok(fd) => fd,
        Err(errno) => return is_recoverable_error(errno),
    };
    if check_peer_user && !is_peer_authorized(os, accepted.as_raw_fd()) {
        return true;
    }
    if !os.set_non_blocking(accepted.as_raw_fd()) {
        // The C++ code logs the failure here.
        return true;
    }
    *connection_fd = Some(accepted);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The test double of the system calls. Each call returns what the test set.
    #[derive(Default)]
    struct FakeOs {
        peer_euid: Option<Result<u32, i32>>,
        euid: u32,
        set_non_blocking_ok: bool,
        accept_error: Option<i32>,
        sent_fds: std::cell::RefCell<Vec<RawFd>>,
    }

    impl SocketOs for FakeOs {
        fn send(&self, _socket: RawFd, bytes: &[u8]) -> isize {
            isize::try_from(bytes.len()).unwrap_or(-1)
        }
        fn sendmsg_with_fds(&self, _socket: RawFd, iov: &[&[u8]], fds: &[RawFd]) -> isize {
            *self.sent_fds.borrow_mut() = fds.to_vec();
            iov.iter().map(|part| part.len() as isize).sum()
        }
        fn recvmsg_with_fds(&self, _socket: RawFd, _buf: &mut [u8], _block: bool) -> RecvMsgResult {
            RecvMsgResult {
                result: -1,
                control_len: 0,
                descriptors: Vec::new(),
            }
        }
        fn peer_euid(&self, _fd: RawFd) -> Result<u32, i32> {
            self.peer_euid.unwrap_or(Err(22))
        }
        fn euid(&self) -> u32 {
            self.euid
        }
        fn accept(&self, _server_fd: RawFd) -> Result<OwnedFd, i32> {
            Err(self.accept_error.unwrap_or(ECONNABORTED))
        }
        fn set_non_blocking(&self, _fd: RawFd) -> bool {
            self.set_non_blocking_ok
        }
    }

    #[test]
    fn recoverable_errors() {
        assert!(is_recoverable_error(ECONNABORTED));
        assert!(is_recoverable_error(EMFILE));
        assert!(is_recoverable_error(ENFILE));
        assert!(is_recoverable_error(ENOMEM));
        assert!(is_recoverable_error(ENOBUFS));
        assert!(!is_recoverable_error(22));
    }

    #[test]
    fn accept_returns_true_on_recoverable_error_only() {
        let os = FakeOs {
            accept_error: Some(EMFILE),
            ..FakeOs::default()
        };
        let mut connection = None;
        assert!(accept_socket_connection(&os, 0, &mut connection, true));
        assert!(connection.is_none());

        let os = FakeOs {
            accept_error: Some(22),
            ..FakeOs::default()
        };
        assert!(!accept_socket_connection(&os, 0, &mut connection, true));
    }
}
