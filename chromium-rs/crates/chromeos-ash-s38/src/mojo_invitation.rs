// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The part of `mojo::OutgoingInvitation` that this crate uses.
//!
//! The C++ attaches message pipes to an invitation, and sends the invitation to
//! another process over a platform handle. Chromium's mojo core is not in this
//! tree, so the caller supplies an implementation of this trait.

use std::os::fd::OwnedFd;

use chromium_mojom::bindings::PendingRemote;

/// `mojo::OutgoingInvitation`.
pub trait OutgoingInvitation {
    /// `AttachMessagePipe(attachment)`: the remote end of a new message pipe,
    /// which the other process receives under the numbered attachment. `None` if
    /// the pipe is not valid.
    fn attach_message_pipe_by_id<T: ?Sized + 'static>(
        &mut self,
        attachment: u64,
    ) -> Option<PendingRemote<T>>;

    /// `AttachMessagePipe(name)`: as above, under a name.
    fn attach_message_pipe_by_name<T: ?Sized + 'static>(
        &mut self,
        name: &str,
    ) -> Option<PendingRemote<T>>;

    /// `OutgoingInvitation::Send`: sends the invitation over the channel of
    /// `handle`. `share_broker` is the `MOJO_SEND_INVITATION_FLAG_SHARE_BROKER` flag.
    fn send(self, handle: OwnedFd, share_broker: bool);
}
