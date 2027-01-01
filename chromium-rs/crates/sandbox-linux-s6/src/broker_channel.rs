// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `sandbox/linux/syscall_broker/broker_channel.{h,cc}`.
//!
//! The channel is a `SOCK_SEQPACKET` unix socket pair. The C++ code calls
//! `socketpair` and `shutdown` on raw descriptors, which safe Rust cannot do
//! without `unsafe`. Those calls are the trait [`SocketPairs`], which the
//! caller supplies. The ends are the trait [`ScopedFd`].

use std::io;
use std::net::Shutdown;

use crate::setuid_sandbox_host::ScopedFd;

/// The system calls of the channel: `socketpair` with `AF_UNIX` and
/// `SOCK_SEQPACKET`, and `shutdown`.
pub trait SocketPairs {
    /// `socketpair(AF_UNIX, SOCK_SEQPACKET, 0, socket_pair)`. Returns the two
    /// ends, which the caller owns.
    fn socket_pair_seqpacket(&mut self) -> io::Result<(Box<dyn ScopedFd>, Box<dyn ScopedFd>)>;

    /// `shutdown(fd, how)`.
    fn shutdown(&mut self, fd: &dyn ScopedFd, how: Shutdown) -> io::Result<()>;
}

/// `BrokerChannel::CreatePair`: creates the two ends of a channel. The first
/// end is the reader, which only receives, and the second is the writer,
/// which only sends.
///
/// The reader has its writing side shut down, and the writer has its reading
/// side shut down. `SOCK_SEQPACKET` keeps the message boundaries, and a read
/// returns when the other end has closed.
///
/// # Panics
///
/// Panics when a system call fails (`PCHECK`).
#[must_use]
pub fn create_pair(sockets: &mut dyn SocketPairs) -> (Box<dyn ScopedFd>, Box<dyn ScopedFd>) {
    let (reader, writer) = match sockets.socket_pair_seqpacket() {
        Ok(ends) => ends,
        Err(error) => panic!("PCHECK(socketpair) failed: {error}"),
    };
    if let Err(error) = sockets.shutdown(reader.as_ref(), Shutdown::Write) {
        panic!("PCHECK(shutdown(reader)) failed: {error}");
    }
    if let Err(error) = sockets.shutdown(writer.as_ref(), Shutdown::Read) {
        panic!("PCHECK(shutdown(writer)) failed: {error}");
    }
    (reader, writer)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeFd(i32);

    impl ScopedFd for FakeFd {
        fn get(&self) -> i32 {
            self.0
        }
    }

    /// Records the calls. `fail_shutdown_on` names the descriptor whose
    /// shutdown fails.
    #[derive(Default)]
    struct FakeSockets {
        calls: Vec<(i32, Shutdown)>,
        fail_shutdown_on: Option<i32>,
    }

    impl SocketPairs for FakeSockets {
        fn socket_pair_seqpacket(&mut self) -> io::Result<(Box<dyn ScopedFd>, Box<dyn ScopedFd>)> {
            Ok((Box::new(FakeFd(10)), Box::new(FakeFd(11))))
        }

        fn shutdown(&mut self, fd: &dyn ScopedFd, how: Shutdown) -> io::Result<()> {
            self.calls.push((fd.get(), how));
            if self.fail_shutdown_on == Some(fd.get()) {
                return Err(io::Error::from(io::ErrorKind::Other));
            }
            Ok(())
        }
    }

    #[test]
    fn reader_can_only_receive_and_writer_can_only_send() {
        let mut sockets = FakeSockets::default();
        let (reader, writer) = create_pair(&mut sockets);
        assert_eq!(reader.get(), 10);
        assert_eq!(writer.get(), 11);
        assert_eq!(
            sockets.calls,
            vec![(10, Shutdown::Write), (11, Shutdown::Read)]
        );
    }

    #[test]
    #[should_panic(expected = "PCHECK(shutdown(reader)) failed")]
    fn failing_shutdown_of_the_reader_is_a_panic() {
        let mut sockets = FakeSockets {
            calls: Vec::new(),
            fail_shutdown_on: Some(10),
        };
        let _ = create_pair(&mut sockets);
    }
}
