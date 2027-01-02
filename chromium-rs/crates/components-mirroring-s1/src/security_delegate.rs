// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/exo/security_delegate.h`: the interface that controls the
//! security-sensitive features of an exo Wayland server.
//!
//! The header has no `.cc`. The interface is the trait [`SecurityDelegate`].
//! `aura::Window` is not in any crate, so the trait takes it as an associated
//! type. The header uses `ui::FileInfo` from `ui/base/clipboard/file_info.h`,
//! which no crate ports, so its two fields are here. The C++ `base::FilePath`
//! holds bytes on Linux, so the paths are `PathBuf`.

use std::path::PathBuf;
use std::rc::Rc;

use chromium_base::pickle::Pickle;
use ui_base_s3::data_transfer_endpoint::EndpointType;

/// `ui::FileInfo`: a file path with an optional display name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileInfo {
    /// `path`.
    pub path: PathBuf,
    /// `display_name`. Optional: empty when not set.
    pub display_name: PathBuf,
}

/// `SecurityDelegate::SetBoundsPolicy`: see [`SecurityDelegate::can_set_bounds`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetBoundsPolicy {
    /// By default, clients may not set window bounds. Requests are ignored.
    Ignore,
    /// Clients may set bounds, but Exo may DCHECK on requests for windows with
    /// server-side decoration.
    DcheckIfDecorated,
    /// Clients may set bounds for any window. Exo will expand the requested
    /// bounds to account for server-side decorations, if any.
    AdjustIfDecorated,
}

/// `SecurityDelegate::SendDataCallback`: receives the data that is sent. The
/// `RefCountedMemory` of the C++ is a shared, immutable byte buffer here.
pub type SendDataCallback = Box<dyn FnOnce(Rc<[u8]>)>;

/// Each wayland server managed by exo, including the default server, has a
/// single delegate that controls its security-sensitive features.
pub trait SecurityDelegate {
    /// `aura::Window`.
    type Window: ?Sized;

    /// "Self-activation" is a security sensitive windowing operation. Whether a
    /// window may self-activate is decided per subsystem.
    fn can_self_activate(&self, window: &Self::Window) -> bool;

    /// Called when a client makes a pointer lock request. True if the client can
    /// lock the pointer, false to reject the request.
    fn can_lock_pointer(&self, window: &Self::Window) -> bool;

    /// Whether clients may set their own windows' bounds is a security-relevant
    /// policy decision.
    fn can_set_bounds(&self, window: &Self::Window) -> SetBoundsPolicy;

    /// Returns true if the client can access the remote shell interface.
    fn can_access_remote_shell(&self) -> bool;

    /// Returns true if the client may supply window-restore identifiers.
    fn can_set_restore_info(&self) -> bool;

    /// Returns true if the client may make its windows system-modal.
    fn can_set_system_modal(&self) -> bool;

    /// Returns true if the client may observe host virtual desks or read or
    /// modify desk placement.
    fn can_access_desks(&self) -> bool;

    /// Reads the filenames from text/uri-list `data`, provided by the `source`
    /// endpoint. Paths are translated from the source to the host format.
    fn get_filenames(&self, source: EndpointType, data: &[u8]) -> Vec<FileInfo>;

    /// Sends the `files` to the `target` endpoint, and calls `callback` with the
    /// data.
    fn send_file_info(&self, target: EndpointType, files: &[FileInfo], callback: SendDataCallback);

    /// Takes a pickle that the web contents view made with filesystem URLs, and
    /// sends it to the `target` endpoint.
    fn send_pickle(&mut self, target: EndpointType, pickle: &Pickle, callback: SendDataCallback);
}
