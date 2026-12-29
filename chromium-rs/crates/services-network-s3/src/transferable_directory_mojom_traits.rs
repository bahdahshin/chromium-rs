// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of services/network/public/cpp/transferable_directory_mojom_traits.{h,cc}.
//!
//! The C++ `UnionTraits` is `to_mojom` (`GetTag`, `path` and `handle_for_ipc`)
//! and `from_mojom` (`Read`). The Rust mojom `Handle` is a number that the
//! caller assigns, not an operating system handle, so the handle branch goes
//! through the trait [`HandleTransfer`], which the caller supplies.

use std::os::fd::OwnedFd;
use std::path::PathBuf;

use chromium_mojom::bindings::Handle;
use chromium_mojom::mojo::public::mojom::base::file_path::FilePath as wire_file_path;
use chromium_mojom::services::network::public::mojom::transferable_directory as wire;

use crate::transferable_directory::TransferableDirectory;

/// Moves operating system handles through the Mojo message. The caller gives
/// the implementation, as the C++ takes `mojo::PlatformHandle` from the
/// message pipe. Ports of the handle branch need this, since the Rust `Handle`
/// is only a number.
pub trait HandleTransfer {
    /// `handle_for_ipc`: gives `fd` to the message, and returns its number.
    fn send_handle(&mut self, fd: OwnedFd) -> Handle;

    /// `TakeHandleForIpc()` on the read side: takes the handle with the number
    /// `handle` out of the message. `None` if there is no such handle.
    fn receive_handle(&mut self, handle: Handle) -> Option<OwnedFd>;
}

/// `UnionTraits::GetTag` and the getters `path` and `handle_for_ipc`.
///
/// The handle is taken out of `dir` when it has one, as the C++ getter
/// `TakeHandle()` does. Returns `None` if the path is not valid UTF-8, since
/// the mojom `FilePath` holds a string.
pub fn to_mojom(
    dir: &mut TransferableDirectory,
    handles: &mut dyn HandleTransfer,
) -> Option<wire::TransferableDirectory> {
    if dir.has_valid_handle() {
        let fd = dir.take_handle()?;
        Some(wire::TransferableDirectory::HandleForIpc(
            handles.send_handle(fd),
        ))
    } else {
        let path = dir.path().to_str()?.to_owned();
        Some(wire::TransferableDirectory::Path(wire_file_path { path }))
    }
}

/// `UnionTraits::Read`. The C++ returns false only when reading the path fails.
/// The mojom path is a string here, which is always valid, so this cannot fail.
/// A handle that the message does not have gives a directory without a handle,
/// as C++ does with an invalid `PlatformHandle`.
pub fn from_mojom(
    input: wire::TransferableDirectory,
    handles: &mut dyn HandleTransfer,
) -> TransferableDirectory {
    match input {
        wire::TransferableDirectory::HandleForIpc(handle) => match handles.receive_handle(handle) {
            Some(fd) => TransferableDirectory::from_platform_handle(fd),
            None => TransferableDirectory::new(),
        },
        wire::TransferableDirectory::Path(path) => {
            TransferableDirectory::from_path(PathBuf::from(path.path))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const kDirPath: &str = "/some/directory";

    /// Handles are not used by the path test. A call to them is a failure.
    struct NoHandles;

    impl HandleTransfer for NoHandles {
        fn send_handle(&mut self, _fd: OwnedFd) -> Handle {
            panic!("no handle is sent in this test");
        }

        fn receive_handle(&mut self, _handle: Handle) -> Option<OwnedFd> {
            panic!("no handle is received in this test");
        }
    }

    /// `TransferableDirectoryTest.MojoTraitsWithPath`: the path survives a round
    /// trip through the mojom form.
    #[test]
    fn mojo_traits_with_path() {
        let mut dir = TransferableDirectory::from_path(PathBuf::from(kDirPath));
        let wire_dir = to_mojom(&mut dir, &mut NoHandles);
        let Some(wire_dir) = wire_dir else {
            panic!("the path is valid UTF-8, so it converts");
        };
        let roundtripped = from_mojom(wire_dir, &mut NoHandles);

        assert_eq!(dir.path(), roundtripped.path());
    }
}
