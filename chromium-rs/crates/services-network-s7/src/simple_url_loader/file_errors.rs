// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The error mappings of a download to a file:
//! `base::File::OSErrorToFileError` (`base/files/file_posix.cc`) and
//! `net::MapSystemError` (`net/base/net_errors_posix.cc`).
//!
//! `net::FileErrorToNetError` is `net_base_s2::net_errors::file_error_to_net_error`.
//!
//! The errno values are the Linux values of the generic numbering, which
//! x86-64 and AArch64 use. The other architectures are not checked.

use chromium_mojom::mojo::public::mojom::base::file_error::FileError;
use net_base_s2::net_error_list::{
    Error, ERR_ABORTED, ERR_ACCESS_DENIED, ERR_ADDRESS_INVALID, ERR_ADDRESS_IN_USE,
    ERR_ADDRESS_UNREACHABLE, ERR_CONNECTION_ABORTED, ERR_CONNECTION_REFUSED, ERR_CONNECTION_RESET,
    ERR_FAILED, ERR_FILE_EXISTS, ERR_FILE_NOT_FOUND, ERR_FILE_NO_SPACE, ERR_FILE_PATH_TOO_LONG,
    ERR_FILE_TOO_BIG, ERR_INSUFFICIENT_RESOURCES, ERR_INTERNET_DISCONNECTED, ERR_INVALID_ARGUMENT,
    ERR_INVALID_HANDLE, ERR_IO_PENDING, ERR_MSG_TOO_BIG, ERR_NOT_IMPLEMENTED, ERR_NO_BUFFER_SPACE,
    ERR_OUT_OF_MEMORY, ERR_SOCKET_IS_CONNECTED, ERR_SOCKET_NOT_CONNECTED, ERR_TIMED_OUT, OK,
};

const EPERM: i32 = 1;
const ENOENT: i32 = 2;
const EIO: i32 = 5;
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
const ENOTSUP: i32 = 95;
const EMSGSIZE: i32 = 90;
const ENOPROTOOPT: i32 = 92;
const EUSERS: i32 = 87;
const EADDRINUSE: i32 = 98;
const EADDRNOTAVAIL: i32 = 99;
const EAFNOSUPPORT: i32 = 97;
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
const ECANCELED: i32 = 125;
const EDQUOT: i32 = 122;

/// `base::File::OSErrorToFileError`: the file error for an errno value.
/// Errors without a case below are `FILE_ERROR_FAILED`.
pub(crate) fn os_error_to_file_error(saved_errno: i32) -> FileError {
    match saved_errno {
        EACCES | EISDIR | EROFS | EPERM | EAGAIN => FileError::ACCESS_DENIED,
        EBUSY | ETXTBSY => FileError::IN_USE,
        EEXIST => FileError::EXISTS,
        EIO => FileError::IO,
        ENOENT => FileError::NOT_FOUND,
        ENFILE | EMFILE => FileError::TOO_MANY_OPENED,
        ENOMEM => FileError::NO_MEMORY,
        ENOSPC => FileError::NO_SPACE,
        ENOTDIR => FileError::NOT_A_DIRECTORY,
        _ => FileError::FAILED,
    }
}

/// `net::MapSystemError`: the net error for an errno value. 0 is `OK`, and an
/// unknown value is `ERR_FAILED`.
pub(crate) fn map_system_error(os_error: i32) -> Error {
    match os_error {
        EAGAIN => ERR_IO_PENDING,
        EACCES => ERR_ACCESS_DENIED,
        ENETDOWN => ERR_INTERNET_DISCONNECTED,
        ETIMEDOUT => ERR_TIMED_OUT,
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
        E2BIG => ERR_INVALID_ARGUMENT,
        EBADF => ERR_INVALID_HANDLE,
        EBUSY => ERR_INSUFFICIENT_RESOURCES,
        ECANCELED => ERR_ABORTED,
        EDEADLK => ERR_INSUFFICIENT_RESOURCES,
        EDQUOT => ERR_FILE_NO_SPACE,
        EEXIST => ERR_FILE_EXISTS,
        EFAULT => ERR_INVALID_ARGUMENT,
        EFBIG => ERR_FILE_TOO_BIG,
        EISDIR => ERR_ACCESS_DENIED,
        ENAMETOOLONG => ERR_FILE_PATH_TOO_LONG,
        ENFILE => ERR_INSUFFICIENT_RESOURCES,
        ENOBUFS => ERR_NO_BUFFER_SPACE,
        ENODEV => ERR_INVALID_ARGUMENT,
        ENOENT => ERR_FILE_NOT_FOUND,
        ENOLCK => ERR_INSUFFICIENT_RESOURCES,
        ENOMEM => ERR_OUT_OF_MEMORY,
        ENOSPC => ERR_FILE_NO_SPACE,
        ENOSYS => ERR_NOT_IMPLEMENTED,
        ENOTDIR => ERR_FILE_NOT_FOUND,
        ENOTSUP => ERR_NOT_IMPLEMENTED,
        EPERM => ERR_ACCESS_DENIED,
        EROFS => ERR_ACCESS_DENIED,
        ETXTBSY => ERR_ACCESS_DENIED,
        EUSERS => ERR_INSUFFICIENT_RESOURCES,
        EMFILE => ERR_INSUFFICIENT_RESOURCES,
        ENOPROTOOPT => ERR_NOT_IMPLEMENTED,
        0 => OK,
        _ => ERR_FAILED,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `ELOOP`, which `O_NOFOLLOW` gives for a symbolic link.
    const ELOOP: i32 = 40;

    #[test]
    fn os_errors_map_to_file_errors() {
        assert_eq!(os_error_to_file_error(EISDIR), FileError::ACCESS_DENIED);
        assert_eq!(os_error_to_file_error(ENOENT), FileError::NOT_FOUND);
        assert_eq!(os_error_to_file_error(ELOOP), FileError::FAILED);
        assert_eq!(os_error_to_file_error(ENOSPC), FileError::NO_SPACE);
    }

    #[test]
    fn system_errors_map_to_net_errors() {
        assert_eq!(map_system_error(0), OK);
        assert_eq!(map_system_error(EISDIR), ERR_ACCESS_DENIED);
        assert_eq!(map_system_error(ENOENT), ERR_FILE_NOT_FOUND);
        assert_eq!(map_system_error(ELOOP), ERR_FAILED);
        assert_eq!(map_system_error(EAGAIN), ERR_IO_PENDING);
    }
}
