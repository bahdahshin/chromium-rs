// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/crash/core/app/shared_memory_user_stream_args.h` and `.cc`,
//! for Linux and ChromeOS.
//!
//! The regions are passed to the Crashpad handler as command-line arguments
//! `--user-stream-region=<fd>,<size>`. The C++ code calls `fcntl()` to check a
//! descriptor and takes ownership of it with `ScopedFD`. Safe Rust cannot do
//! either, so the caller supplies them as `SharedMemoryHandles`. The parsing,
//! the argument list and the rewriting of `argv` are ported here.
//!
//! `chromium_base::shared_memory::UnsafeSharedMemoryRegion` stands for
//! `base::ReadOnlySharedMemoryRegion`. It has no read-only mode, so the
//! `SharedMemoryHandles` implementation must make sure the region is read only.

use std::collections::BTreeSet;

use chromium_base::shared_memory::UnsafeSharedMemoryRegion;

/// The switch that carries one shared memory region.
pub const USER_STREAM_REGION_SWITCH: &str = "--user-stream-region=";

/// The operating system calls that the port cannot make in safe Rust.
pub trait SharedMemoryHandles {
    /// Returns the file descriptor of `region` (`GetPlatformHandle().fd`), or
    /// None if it has none.
    fn platform_handle(&self, region: &UnsafeSharedMemoryRegion) -> Option<i32>;

    /// Returns true if `fd` is an open file descriptor (`fcntl(fd, F_GETFD)` does
    /// not fail).
    fn is_open_fd(&self, fd: i32) -> bool;

    /// Takes ownership of the open descriptor `fd` as a read-only region of
    /// `size` bytes. Returns None if it is not a shared memory region of that
    /// size. In that case the implementation closes the descriptor.
    fn take_region(&self, fd: i32, size: usize) -> Option<UnsafeSharedMemoryRegion>;
}

/// For each region, appends `--user-stream-region=<fd>,<size>` to
/// `command_line_arguments`, and adds the descriptor to `preserve_handles`, so
/// that it is inherited by the Crashpad process. The caller keeps the regions
/// alive until the handler is started.
pub fn append_shared_memory_user_stream_args(
    regions: &[UnsafeSharedMemoryRegion],
    handles: &dyn SharedMemoryHandles,
    command_line_arguments: &mut Vec<String>,
    preserve_handles: &mut BTreeSet<i32>,
) {
    for region in regions {
        if !region.is_valid() {
            continue;
        }
        let Some(handle) = handles.platform_handle(region) else {
            continue;
        };
        command_line_arguments.push(format!(
            "{}{},{}",
            USER_STREAM_REGION_SWITCH,
            handle,
            region.size()
        ));
        preserve_handles.insert(handle);
    }
}

/// Parses a decimal `size_t` the way `base::StringToSizeT()` does for the
/// argument values: digits only, with an optional leading '+'.
fn parse_size_t(text: &[u8]) -> Option<usize> {
    let text = std::str::from_utf8(text).ok()?;
    if text.starts_with('-') || text.trim() != text {
        return None;
    }
    text.parse::<usize>().ok()
}

/// Parses `<handle>,<size>` and returns the region it names, or None if the
/// text, the descriptor or the region is not valid.
fn deserialize_shared_memory_user_stream_argument(
    handle_and_size: &[u8],
    handles: &dyn SharedMemoryHandles,
) -> Option<UnsafeSharedMemoryRegion> {
    let comma_pos = handle_and_size.iter().position(|&byte| byte == b',')?;
    let handle_str = handle_and_size.get(..comma_pos)?;
    let size_str = handle_and_size.get(comma_pos + 1..)?;

    let handle_value = parse_size_t(handle_str)?;
    let size = parse_size_t(size_str)?;

    // The descriptor must fit in an `int`.
    let fd = i32::try_from(handle_value).ok()?;
    if !handles.is_open_fd(fd) {
        return None;
    }

    handles.take_region(fd, size)
}

/// Removes every `--user-stream-region=` argument from `args`, and returns the
/// regions that they name. The first argument, the program name, is kept. An
/// argument that does not name a valid region is removed too.
///
/// The C++ takes `argc` and `argv`. `args` holds the arguments, so an empty
/// `args` plays the role of `argc <= 0`.
pub fn extract_shared_memory_user_stream_args(
    args: &mut Vec<Vec<u8>>,
    handles: &dyn SharedMemoryHandles,
) -> Vec<UnsafeSharedMemoryRegion> {
    let mut regions = Vec::new();
    if args.is_empty() {
        return regions;
    }

    let switch = USER_STREAM_REGION_SWITCH.as_bytes();
    let mut kept: Vec<Vec<u8>> = Vec::with_capacity(args.len());
    for (index, arg) in args.iter().enumerate() {
        if index == 0 {
            kept.push(arg.clone());
        } else if let Some(payload) = arg.strip_prefix(switch) {
            if let Some(region) = deserialize_shared_memory_user_stream_argument(payload, handles) {
                regions.push(region);
            }
        } else {
            kept.push(arg.clone());
        }
    }
    *args = kept;

    regions
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::os::fd::{AsRawFd, OwnedFd};

    /// Descriptors that are open in the test, and the regions that they can
    /// become. The descriptors are the write ends of pipes, which are real
    /// descriptors that are not shared memory.
    struct FakeHandles {
        open: BTreeMap<i32, usize>,
        shared_memory_fds: BTreeSet<i32>,
    }

    impl SharedMemoryHandles for FakeHandles {
        fn platform_handle(&self, region: &UnsafeSharedMemoryRegion) -> Option<i32> {
            self.open
                .iter()
                .find(|(_, size)| **size == region.size())
                .map(|(fd, _)| *fd)
        }

        fn is_open_fd(&self, fd: i32) -> bool {
            self.open.contains_key(&fd)
        }

        fn take_region(&self, fd: i32, size: usize) -> Option<UnsafeSharedMemoryRegion> {
            if !self.shared_memory_fds.contains(&fd) || self.open.get(&fd) != Some(&size) {
                return None;
            }
            let (_reader, writer) = std::io::pipe().ok()?;
            let owned: OwnedFd = writer.into();
            Some(UnsafeSharedMemoryRegion::new(
                owned,
                size,
                chromium_base::token::Token { high: 1, low: 1 },
            ))
        }
    }

    /// Creates a region of `size` bytes, backed by a pipe that the test owns.
    fn region_of_size(size: usize) -> (UnsafeSharedMemoryRegion, i32) {
        let (_reader, writer) = std::io::pipe().expect("pipe");
        let owned: OwnedFd = writer.into();
        let fd = owned.as_raw_fd();
        let region = UnsafeSharedMemoryRegion::new(
            owned,
            size,
            chromium_base::token::Token { high: 1, low: 1 },
        );
        (region, fd)
    }

    fn bytes(args: &[&str]) -> Vec<Vec<u8>> {
        args.iter().map(|arg| arg.as_bytes().to_vec()).collect()
    }

    #[test]
    fn append_and_extract_valid_regions() {
        let (region1, fd1) = region_of_size(128);
        let (region2, fd2) = region_of_size(256);
        let handles = FakeHandles {
            open: BTreeMap::from([(fd1, 128), (fd2, 256)]),
            shared_memory_fds: BTreeSet::from([fd1, fd2]),
        };
        let regions = vec![region1, region2];

        let mut args = Vec::new();
        let mut preserve = BTreeSet::new();
        append_shared_memory_user_stream_args(&regions, &handles, &mut args, &mut preserve);
        assert_eq!(args.len(), 2);
        assert_eq!(preserve.len(), 2);

        let mut argv = vec![b"handler_name".to_vec()];
        argv.extend(args.iter().map(|arg| arg.as_bytes().to_vec()));
        argv.push(b"--other-arg".to_vec());

        let extracted = extract_shared_memory_user_stream_args(&mut argv, &handles);
        assert_eq!(argv, bytes(&["handler_name", "--other-arg"]));
        assert_eq!(extracted.len(), 2);
        assert_eq!(extracted.first().map(|region| region.size()), Some(128));
        assert_eq!(extracted.get(1).map(|region| region.size()), Some(256));
    }

    #[test]
    fn extract_ignores_invalid_args() {
        let handles = FakeHandles {
            open: BTreeMap::new(),
            shared_memory_fds: BTreeSet::new(),
        };
        let mut argv = bytes(&[
            "handler_name",
            "--user-stream-region=invalid_format",
            "--user-stream-region=999999,999999",
            "--user-stream-region=999998,abc",
            "--other-arg",
        ]);
        let extracted = extract_shared_memory_user_stream_args(&mut argv, &handles);
        assert_eq!(argv, bytes(&["handler_name", "--other-arg"]));
        assert!(extracted.is_empty());
    }

    #[test]
    fn append_ignores_invalid_regions() {
        let handles = FakeHandles {
            open: BTreeMap::new(),
            shared_memory_fds: BTreeSet::new(),
        };
        let regions = vec![UnsafeSharedMemoryRegion::default()];
        let mut args = Vec::new();
        let mut preserve = BTreeSet::new();
        append_shared_memory_user_stream_args(&regions, &handles, &mut args, &mut preserve);
        assert!(args.is_empty());
        assert!(preserve.is_empty());
    }

    #[test]
    fn extract_ignores_empty_args() {
        let handles = FakeHandles {
            open: BTreeMap::new(),
            shared_memory_fds: BTreeSet::new(),
        };
        let mut args: Vec<Vec<u8>> = Vec::new();
        let extracted = extract_shared_memory_user_stream_args(&mut args, &handles);
        assert!(extracted.is_empty());
        assert!(args.is_empty());
    }

    #[test]
    fn extract_ignores_valid_but_non_shared_memory_fd() {
        let (_region, fd) = region_of_size(128);
        // The descriptor is open, but it is not a shared memory region.
        let handles = FakeHandles {
            open: BTreeMap::from([(fd, 128)]),
            shared_memory_fds: BTreeSet::new(),
        };
        let mut argv = bytes(&["handler_name", "--other-arg"]);
        argv.insert(1, format!("--user-stream-region={fd},128").into_bytes());
        let extracted = extract_shared_memory_user_stream_args(&mut argv, &handles);
        assert_eq!(argv, bytes(&["handler_name", "--other-arg"]));
        assert!(extracted.is_empty());
    }

    #[test]
    fn parse_size_t_rejects_bad_text() {
        assert_eq!(parse_size_t(b"42"), Some(42));
        assert_eq!(parse_size_t(b"+7"), Some(7));
        assert_eq!(parse_size_t(b""), None);
        assert_eq!(parse_size_t(b"-1"), None);
        assert_eq!(parse_size_t(b" 1"), None);
        assert_eq!(parse_size_t(b"1x"), None);
        assert_eq!(parse_size_t(&[0xff, b'1']), None);
    }
}
