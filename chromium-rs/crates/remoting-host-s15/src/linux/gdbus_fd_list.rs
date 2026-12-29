// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/gdbus_fd_list.h` and `.cc`.
//!
//! [`GDBusFdList`] is a list of file descriptors that a D-Bus method call sends
//! or receives. A call refers to a descriptor by its [`Handle`], which is an
//! index into the list. [`SparseFdList`] is the same list after the
//! descriptors have been moved into it, where individual ones can be taken out.
//!
//! The GLib list `GUnixFDList` is not in the port. Its counterpart is
//! `remoting_host_s9::linux::gdbus_connection_ref::GDBusFdList`, a list of
//! `OwnedFd` that the backend of the connection converts. The conversions
//! `IntoGUnixFDList()` and `StealFromGUnixFDList()` move the descriptors to and
//! from that type.
//!
//! See the crate documentation for the differences from the C++.

use std::os::fd::{AsRawFd, BorrowedFd, OwnedFd, RawFd};

use remoting_base_s1::from_here;
use remoting_base_s1::loggable::Loggable;
use remoting_host_s9::linux::gdbus_connection_ref::GDBusFdList as GUnixFdList;

/// A list of file descriptors that are sent or received as part of a D-Bus
/// method call.
///
/// The list owns its descriptors. Dropping it closes them, and so does moving
/// it onto a new value and replacing the old one.
#[derive(Debug, Default)]
pub struct GDBusFdList {
    fds: Vec<OwnedFd>,
}

/// A handle to a file descriptor stored in a file-descriptor list. It is the
/// `h` of a GVariant, in C++ `GDBusFdList::Handle`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Handle {
    pub index: i32,
}

impl GDBusFdList {
    /// Takes ownership of `fd`, stores it in the list, and returns the handle.
    ///
    /// The C++ sets `FD_CLOEXEC` on the descriptor, since GUnixFDList requires
    /// it. Safe Rust has no call for that flag, so the port stores a duplicate
    /// made with `F_DUPFD_CLOEXEC`, which is close-on-exec, and closes the
    /// original. If the duplicate cannot be made, the original is kept, as the
    /// C++ keeps it when its `fcntl()` fails.
    pub fn insert(&mut self, fd: OwnedFd) -> Handle {
        let fd = fd.try_clone().unwrap_or(fd);
        self.push(fd)
    }

    /// Duplicates `fd` and stores the duplicate. The caller keeps the
    /// original. The error message is returned if the duplication fails.
    pub fn insert_dup(&mut self, fd: BorrowedFd<'_>) -> Result<Handle, Loggable> {
        match fd.try_clone_to_owned() {
            Ok(dup) => Ok(self.push(dup)),
            Err(error) => Err(Loggable::new(
                from_here!(),
                format!("Error duplicating file descriptor: {error}"),
            )),
        }
    }

    /// Returns the file descriptor for `handle`, or `None` if there is no such
    /// descriptor in the list. The list keeps ownership of it.
    pub fn get(&self, handle: Handle) -> Option<RawFd> {
        usize::try_from(handle.index)
            .ok()
            .and_then(|index| self.fds.get(index))
            .map(AsRawFd::as_raw_fd)
    }

    /// Converts to a [`SparseFdList`] with the same descriptors and handles.
    pub fn make_sparse(self) -> SparseFdList {
        SparseFdList {
            fds: self.fds.into_iter().map(Some).collect(),
        }
    }

    /// Moves the descriptors into a list of the `GUnixFDList` kind, leaving this
    /// list empty.
    pub fn into_gunix_fd_list(self) -> GUnixFdList {
        GUnixFdList::new(self.fds)
    }

    /// Creates a list from the descriptors of a `GUnixFDList`, leaving that list
    /// empty.
    pub fn steal_from_gunix_fd_list(fd_list: GUnixFdList) -> Self {
        Self {
            fds: fd_list.into_fds(),
        }
    }

    /// Stores `fd` as it is, and returns its handle.
    fn push(&mut self, fd: OwnedFd) -> Handle {
        let next_index = self.fds.len();
        self.fds.push(fd);
        Handle {
            index: next_index as i32,
        }
    }
}

/// A list of file descriptors that may not be contiguous. It allows the
/// ownership of single descriptors to be taken out, but it cannot be sent over
/// D-Bus.
#[derive(Debug, Default)]
pub struct SparseFdList {
    /// `None` is a descriptor that has been taken out, C++ `kInvalidFd`.
    fds: Vec<Option<OwnedFd>>,
}

impl SparseFdList {
    /// Returns the file descriptor for `handle`, or `None` if there is no such
    /// descriptor. The list keeps ownership of it.
    pub fn get(&self, handle: Handle) -> Option<RawFd> {
        usize::try_from(handle.index)
            .ok()
            .and_then(|index| self.fds.get(index))
            .and_then(Option::as_ref)
            .map(AsRawFd::as_raw_fd)
    }

    /// Removes the file descriptor for `handle` and returns it, so that the
    /// caller owns it. Returns `None` if there is no such descriptor. The C++
    /// returns an invalid `ScopedFD` in that case.
    pub fn extract(&mut self, handle: Handle) -> Option<OwnedFd> {
        let index = usize::try_from(handle.index).ok()?;
        self.fds.get_mut(index)?.take()
    }
}
