// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/x/ref_counted_fd.h` and `.cc`: a file descriptor that many owners
//! share. It is closed when the last owner drops it.

use std::os::fd::{AsRawFd, OwnedFd};
use std::rc::Rc;

/// The shared part: the descriptor that is closed with the last owner.
struct Impl {
    fd: OwnedFd,
}

impl Impl {
    /// `RefCountedFD::Impl::Impl(base::ScopedFD)`.
    fn new(fd: OwnedFd) -> Self {
        Self { fd }
    }

    /// `RefCountedFD::Impl::fd()`.
    fn fd(&self) -> &OwnedFd {
        &self.fd
    }
}

/// `x11::RefCountedFD`. Copies share the descriptor.
#[derive(Clone, Default)]
pub struct RefCountedFD {
    impl_: Option<Rc<Impl>>,
}

impl RefCountedFD {
    /// `RefCountedFD(base::ScopedFD)`: takes ownership of `fd`.
    pub fn new(fd: OwnedFd) -> Self {
        Self {
            impl_: Some(Rc::new(Impl::new(fd))),
        }
    }

    /// `RefCountedFD::get()`: the descriptor, or -1 when there is none.
    pub fn get(&self) -> i32 {
        self.impl_
            .as_ref()
            .map_or(-1, |shared| shared.fd().as_raw_fd())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_has_no_descriptor() {
        assert_eq!(-1, RefCountedFD::default().get());
    }

    #[test]
    fn copies_share_the_descriptor() {
        let (reader, writer) = std::io::pipe().expect("pipe");
        let read_fd: OwnedFd = reader.into();
        let fd_value = read_fd.as_raw_fd();
        let shared = RefCountedFD::new(read_fd);
        let copy = shared.clone();
        assert_eq!(fd_value, shared.get());
        assert_eq!(fd_value, copy.get());
        drop(shared);
        assert_eq!(fd_value, copy.get());
        drop(writer);
    }
}
