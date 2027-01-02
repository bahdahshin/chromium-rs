// Copyright 2011 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/net_errors_posix.cc`: `net::MapSystemError`.
//!
//! The errno values are those of the generic Linux numbering, which x86-64 and
//! AArch64 use. They were compared with `asm-generic/errno*.h` of the build
//! machine. Other architectures have other numbers for some of them, and they
//! are not checked here.
//!
//! The C++ logs the errno with `DVLOG(2)`, and it logs an unknown errno with
//! `LOG(WARNING)`. This port logs nothing. The `EIO` case of Fuchsia is not
//! ported, since it is compiled for another system only.

use net_base_s2::net_error_list::{
    Error, ERR_ABORTED, ERR_ACCESS_DENIED, ERR_ADDRESS_INVALID, ERR_ADDRESS_IN_USE,
    ERR_ADDRESS_UNREACHABLE, ERR_CONNECTION_ABORTED, ERR_CONNECTION_REFUSED, ERR_CONNECTION_RESET,
    ERR_FAILED, ERR_FILE_EXISTS, ERR_FILE_NOT_FOUND, ERR_FILE_NO_SPACE, ERR_FILE_PATH_TOO_LONG,
    ERR_FILE_TOO_BIG, ERR_INSUFFICIENT_RESOURCES, ERR_INTERNET_DISCONNECTED, ERR_INVALID_ARGUMENT,
    ERR_INVALID_HANDLE, ERR_IO_PENDING, ERR_MSG_TOO_BIG, ERR_NOT_IMPLEMENTED, ERR_NO_BUFFER_SPACE,
    ERR_OUT_OF_MEMORY, ERR_SOCKET_IS_CONNECTED, ERR_SOCKET_NOT_CONNECTED, ERR_TIMED_OUT, OK,
};

// errno values of the generic Linux numbering.
const EPERM: i32 = 1;
const ENOENT: i32 = 2;
const E2BIG: i32 = 7;
const EBADF: i32 = 9;
const EAGAIN: i32 = 11;
const ENOMEM: i32 = 12;
const EACCES: i32 = 13;
const EFAULT: i32 = 14;
const EBUSY: i32 = 16;
const EEXIST: i32 = 17;
const ENODEV: i32 = 19;
const ENOTDIR: i32 = 20;
const EISDIR: i32 = 21;
const EINVAL: i32 = 22;
const ENFILE: i32 = 23;
const EMFILE: i32 = 24;
const ETXTBSY: i32 = 26;
const EFBIG: i32 = 27;
const ENOSPC: i32 = 28;
const EROFS: i32 = 30;
const EPIPE: i32 = 32;
const EDEADLK: i32 = 35;
const ENAMETOOLONG: i32 = 36;
const ENOLCK: i32 = 37;
const ENOSYS: i32 = 38;
const EUSERS: i32 = 87;
const EMSGSIZE: i32 = 90;
const ENOPROTOOPT: i32 = 92;
/// `ENOTSUP` is `EOPNOTSUPP` in glibc.
const ENOTSUP: i32 = 95;
const EAFNOSUPPORT: i32 = 97;
const EADDRINUSE: i32 = 98;
const EADDRNOTAVAIL: i32 = 99;
const ENETDOWN: i32 = 100;
const ENETUNREACH: i32 = 101;
const ENETRESET: i32 = 102;
const ECONNABORTED: i32 = 103;
const ECONNRESET: i32 = 104;
const ENOBUFS: i32 = 105;
const EISCONN: i32 = 106;
const ENOTCONN: i32 = 107;
const ETIMEDOUT: i32 = 110;
const ECONNREFUSED: i32 = 111;
const EHOSTDOWN: i32 = 112;
const EHOSTUNREACH: i32 = 113;
const EDQUOT: i32 = 122;
const ECANCELED: i32 = 125;

/// `EWOULDBLOCK` is the same value as `EAGAIN` on Linux, so the C++ does not
/// need a second case for it.
#[cfg(test)]
const EWOULDBLOCK: i32 = EAGAIN;

/// `net::MapSystemError`: the net error for an errno value. 0 is `OK`, and a
/// value that is not in the list is `ERR_FAILED`.
pub fn map_system_error(os_error: i32) -> Error {
    match os_error {
        // EWOULDBLOCK has the value of EAGAIN on Linux.
        EAGAIN => ERR_IO_PENDING,
        EACCES => ERR_ACCESS_DENIED,
        ENETDOWN => ERR_INTERNET_DISCONNECTED,
        ETIMEDOUT => ERR_TIMED_OUT,
        // ENETRESET is related to keep-alive.
        ECONNRESET | ENETRESET | EPIPE => ERR_CONNECTION_RESET,
        ECONNABORTED => ERR_CONNECTION_ABORTED,
        ECONNREFUSED => ERR_CONNECTION_REFUSED,
        EHOSTUNREACH | EHOSTDOWN | ENETUNREACH | EAFNOSUPPORT => ERR_ADDRESS_UNREACHABLE,
        EADDRNOTAVAIL => ERR_ADDRESS_INVALID,
        EMSGSIZE => ERR_MSG_TOO_BIG,
        ENOTCONN => ERR_SOCKET_NOT_CONNECTED,
        EISCONN => ERR_SOCKET_IS_CONNECTED,
        EINVAL => ERR_INVALID_ARGUMENT,
        EADDRINUSE => ERR_ADDRESS_IN_USE,
        // Argument list too long.
        E2BIG => ERR_INVALID_ARGUMENT,
        // Bad file descriptor.
        EBADF => ERR_INVALID_HANDLE,
        // Device or resource busy.
        EBUSY => ERR_INSUFFICIENT_RESOURCES,
        // Operation canceled.
        ECANCELED => ERR_ABORTED,
        // Resource deadlock avoided.
        EDEADLK => ERR_INSUFFICIENT_RESOURCES,
        // Disk quota exceeded.
        EDQUOT => ERR_FILE_NO_SPACE,
        // File exists.
        EEXIST => ERR_FILE_EXISTS,
        // Bad address.
        EFAULT => ERR_INVALID_ARGUMENT,
        // File too large.
        EFBIG => ERR_FILE_TOO_BIG,
        // Operation not allowed for a directory.
        EISDIR => ERR_ACCESS_DENIED,
        // Filename too long.
        ENAMETOOLONG => ERR_FILE_PATH_TOO_LONG,
        // Too many open files in system.
        ENFILE => ERR_INSUFFICIENT_RESOURCES,
        // No buffer space available.
        ENOBUFS => ERR_NO_BUFFER_SPACE,
        // No such device.
        ENODEV => ERR_INVALID_ARGUMENT,
        // No such file or directory.
        ENOENT => ERR_FILE_NOT_FOUND,
        // No locks available.
        ENOLCK => ERR_INSUFFICIENT_RESOURCES,
        // Not enough space.
        ENOMEM => ERR_OUT_OF_MEMORY,
        // No space left on device.
        ENOSPC => ERR_FILE_NO_SPACE,
        // Function not implemented.
        ENOSYS => ERR_NOT_IMPLEMENTED,
        // Not a directory.
        ENOTDIR => ERR_FILE_NOT_FOUND,
        // Operation not supported.
        ENOTSUP => ERR_NOT_IMPLEMENTED,
        // Operation not permitted.
        EPERM => ERR_ACCESS_DENIED,
        // Read-only file system.
        EROFS => ERR_ACCESS_DENIED,
        // Text file busy.
        ETXTBSY => ERR_ACCESS_DENIED,
        // Too many users.
        EUSERS => ERR_INSUFFICIENT_RESOURCES,
        // Too many open files.
        EMFILE => ERR_INSUFFICIENT_RESOURCES,
        // Protocol option not supported.
        ENOPROTOOPT => ERR_NOT_IMPLEMENTED,
        0 => OK,
        _ => ERR_FAILED,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_is_ok() {
        assert_eq!(map_system_error(0), OK);
    }

    #[test]
    fn would_block_is_io_pending() {
        assert_eq!(map_system_error(EAGAIN), ERR_IO_PENDING);
        assert_eq!(map_system_error(EWOULDBLOCK), ERR_IO_PENDING);
    }

    #[test]
    fn connection_errors() {
        assert_eq!(map_system_error(ECONNRESET), ERR_CONNECTION_RESET);
        assert_eq!(map_system_error(ENETRESET), ERR_CONNECTION_RESET);
        assert_eq!(map_system_error(EPIPE), ERR_CONNECTION_RESET);
        assert_eq!(map_system_error(ECONNABORTED), ERR_CONNECTION_ABORTED);
        assert_eq!(map_system_error(ECONNREFUSED), ERR_CONNECTION_REFUSED);
        assert_eq!(map_system_error(ETIMEDOUT), ERR_TIMED_OUT);
        assert_eq!(map_system_error(ENETDOWN), ERR_INTERNET_DISCONNECTED);
    }

    #[test]
    fn address_errors() {
        assert_eq!(map_system_error(EHOSTUNREACH), ERR_ADDRESS_UNREACHABLE);
        assert_eq!(map_system_error(EHOSTDOWN), ERR_ADDRESS_UNREACHABLE);
        assert_eq!(map_system_error(ENETUNREACH), ERR_ADDRESS_UNREACHABLE);
        assert_eq!(map_system_error(EAFNOSUPPORT), ERR_ADDRESS_UNREACHABLE);
        assert_eq!(map_system_error(EADDRNOTAVAIL), ERR_ADDRESS_INVALID);
        assert_eq!(map_system_error(EADDRINUSE), ERR_ADDRESS_IN_USE);
    }

    #[test]
    fn file_errors() {
        assert_eq!(map_system_error(ENOENT), ERR_FILE_NOT_FOUND);
        assert_eq!(map_system_error(ENOTDIR), ERR_FILE_NOT_FOUND);
        assert_eq!(map_system_error(EISDIR), ERR_ACCESS_DENIED);
        assert_eq!(map_system_error(EPERM), ERR_ACCESS_DENIED);
        assert_eq!(map_system_error(EROFS), ERR_ACCESS_DENIED);
        assert_eq!(map_system_error(ETXTBSY), ERR_ACCESS_DENIED);
        assert_eq!(map_system_error(EEXIST), ERR_FILE_EXISTS);
        assert_eq!(map_system_error(ENOSPC), ERR_FILE_NO_SPACE);
        assert_eq!(map_system_error(EDQUOT), ERR_FILE_NO_SPACE);
        assert_eq!(map_system_error(EFBIG), ERR_FILE_TOO_BIG);
        assert_eq!(map_system_error(ENAMETOOLONG), ERR_FILE_PATH_TOO_LONG);
    }

    #[test]
    fn resource_and_argument_errors() {
        assert_eq!(map_system_error(ENOMEM), ERR_OUT_OF_MEMORY);
        assert_eq!(map_system_error(ENOBUFS), ERR_NO_BUFFER_SPACE);
        assert_eq!(map_system_error(EMFILE), ERR_INSUFFICIENT_RESOURCES);
        assert_eq!(map_system_error(ENFILE), ERR_INSUFFICIENT_RESOURCES);
        assert_eq!(map_system_error(EBUSY), ERR_INSUFFICIENT_RESOURCES);
        assert_eq!(map_system_error(E2BIG), ERR_INVALID_ARGUMENT);
        assert_eq!(map_system_error(EFAULT), ERR_INVALID_ARGUMENT);
        assert_eq!(map_system_error(ENODEV), ERR_INVALID_ARGUMENT);
        assert_eq!(map_system_error(EINVAL), ERR_INVALID_ARGUMENT);
        assert_eq!(map_system_error(EBADF), ERR_INVALID_HANDLE);
        assert_eq!(map_system_error(ECANCELED), ERR_ABORTED);
        assert_eq!(map_system_error(EMSGSIZE), ERR_MSG_TOO_BIG);
        assert_eq!(map_system_error(ENOTCONN), ERR_SOCKET_NOT_CONNECTED);
        assert_eq!(map_system_error(EISCONN), ERR_SOCKET_IS_CONNECTED);
        assert_eq!(map_system_error(ENOSYS), ERR_NOT_IMPLEMENTED);
        assert_eq!(map_system_error(ENOTSUP), ERR_NOT_IMPLEMENTED);
        assert_eq!(map_system_error(ENOPROTOOPT), ERR_NOT_IMPLEMENTED);
    }

    #[test]
    fn unknown_errno_is_failed() {
        assert_eq!(map_system_error(EPERM + 1000), ERR_FAILED);
        assert_eq!(map_system_error(-1), ERR_FAILED);
    }
}
