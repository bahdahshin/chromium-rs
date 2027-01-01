// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chrome/browser/ash/kerberos/data_pipe_utils.{h,cc}`: a read end of a pipe
//! that holds some data, for the Kerberos tools that read from a file
//! descriptor.
//!
//! The pipe and the write are operating system calls, so they are the
//! [`LocalPipe`] trait. [`UnixSocketPipe`] is the implementation for Linux.
//!
//! ## Differences from the C++
//! - `UnixSocketPipe` is a non-blocking socket pair, not a pipe: the standard
//!   library has no non-blocking pipe. Its buffer is larger than a pipe's, so
//!   data between the capacity of a pipe and that of a socket is accepted
//!   here, where the C++ pipe refuses it.
//! - `DLOG` messages are not logged.

use std::io::Write;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::os::unix::net::UnixStream;

/// The two operating system calls of `data_pipe_utils.cc`.
pub trait LocalPipe {
    /// `base::CreateLocalNonBlockingPipe`: the read end and the write end.
    fn create_local_nonblocking_pipe(&self) -> Option<(OwnedFd, OwnedFd)>;

    /// `base::WriteFileDescriptor`: writes all of `data`, or reports false.
    fn write_file_descriptor(&self, fd: BorrowedFd<'_>, data: &[u8]) -> bool;
}

/// A non-blocking socket pair, used as the pipe of `LocalPipe` on Linux.
pub struct UnixSocketPipe;

impl LocalPipe for UnixSocketPipe {
    fn create_local_nonblocking_pipe(&self) -> Option<(OwnedFd, OwnedFd)> {
        let (read_end, write_end) = UnixStream::pair().ok()?;
        write_end.set_nonblocking(true).ok()?;
        read_end.set_nonblocking(true).ok()?;
        Some((OwnedFd::from(read_end), OwnedFd::from(write_end)))
    }

    fn write_file_descriptor(&self, fd: BorrowedFd<'_>, data: &[u8]) -> bool {
        let Ok(mut stream) = fd.try_clone_to_owned().map(UnixStream::from) else {
            return false;
        };
        stream.write_all(data).is_ok()
    }
}

/// `GetDataReadPipe`: a read end that yields `data`, or `None` if the pipe
/// cannot be created or the data cannot be written to it.
pub fn get_data_read_pipe(pipe: &dyn LocalPipe, data: &[u8]) -> Option<OwnedFd> {
    let Some((pipe_read_end, pipe_write_end)) = pipe.create_local_nonblocking_pipe() else {
        // Failed to create pipe.
        return None;
    };

    if !pipe.write_file_descriptor(pipe_write_end.as_fd(), data) {
        // Failed to write to pipe. Both ends are closed on return.
        return None;
    }
    Some(pipe_read_end)
}

#[cfg(test)]
mod tests {
    use std::io::Read;

    use super::*;

    /// A pipe that cannot be created.
    struct NoPipe;

    impl LocalPipe for NoPipe {
        fn create_local_nonblocking_pipe(&self) -> Option<(OwnedFd, OwnedFd)> {
            None
        }

        fn write_file_descriptor(&self, _fd: BorrowedFd<'_>, _data: &[u8]) -> bool {
            unreachable!("no pipe is written to")
        }
    }

    fn read_all(fd: OwnedFd) -> Vec<u8> {
        let mut stream = UnixStream::from(fd);
        let mut out = Vec::new();
        stream.read_to_end(&mut out).expect("read");
        out
    }

    #[test]
    fn reads_back_the_data() {
        let fd = get_data_read_pipe(&UnixSocketPipe, b"ticket bytes\x00\xff").expect("pipe");
        assert_eq!(read_all(fd), b"ticket bytes\x00\xff".to_vec());
    }

    #[test]
    fn empty_data_gives_an_empty_read_end() {
        let fd = get_data_read_pipe(&UnixSocketPipe, b"").expect("pipe");
        assert_eq!(read_all(fd), Vec::<u8>::new());
    }

    #[test]
    fn data_that_does_not_fit_is_refused() {
        // A non-blocking write of this size does not complete.
        let data = vec![b'x'; 16 << 20];
        assert!(get_data_read_pipe(&UnixSocketPipe, &data).is_none());
    }

    #[test]
    fn no_pipe_gives_none() {
        assert!(get_data_read_pipe(&NoPipe, b"data").is_none());
    }
}
