// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/common/in_process_child_thread_params.h` and `.cc`.
//!
//! `InProcessChildThreadParams` tells `ChildThreadImpl` to run in the
//! in-process mode. The task runner type and the Mojo invitation type are
//! parameters, because neither has a crate in this slice's dependencies.

use std::rc::Rc;

/// `content::InProcessChildThreadParams`.
///
/// `T` is the type of `base::SingleThreadTaskRunner` and `I` is the type of
/// `mojo::OutgoingInvitation`. The C++ keeps the invitation by raw pointer, so
/// the Rust value borrows it.
pub struct InProcessChildThreadParams<'a, T, I> {
    io_runner: Rc<T>,
    mojo_invitation: &'a I,
    child_io_runner: Option<Rc<T>>,
}

impl<T, I> Clone for InProcessChildThreadParams<'_, T, I> {
    /// The copy constructor: copies the task runner handles and the invitation
    /// pointer, not the objects they refer to.
    fn clone(&self) -> Self {
        Self {
            io_runner: Rc::clone(&self.io_runner),
            mojo_invitation: self.mojo_invitation,
            child_io_runner: self.child_io_runner.clone(),
        }
    }
}

impl<'a, T, I> InProcessChildThreadParams<'a, T, I> {
    /// `child_io_runner` is optional. It is `nullptr` in C++ when not given.
    pub fn new(io_runner: Rc<T>, mojo_invitation: &'a I, child_io_runner: Option<Rc<T>>) -> Self {
        Self {
            io_runner,
            mojo_invitation,
            child_io_runner,
        }
    }

    pub fn io_runner(&self) -> &Rc<T> {
        &self.io_runner
    }

    pub fn child_io_runner(&self) -> Option<&Rc<T>> {
        self.child_io_runner.as_ref()
    }

    pub fn mojo_invitation(&self) -> &'a I {
        self.mojo_invitation
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_share_the_task_runners_and_the_invitation() {
        let invitation = 7u32;
        let io_runner = Rc::new(1u32);
        let params = InProcessChildThreadParams::new(Rc::clone(&io_runner), &invitation, None);
        let copy = params.clone();
        assert!(Rc::ptr_eq(copy.io_runner(), &io_runner));
        assert_eq!(*copy.mojo_invitation(), 7);
        assert!(copy.child_io_runner().is_none());
    }
}
