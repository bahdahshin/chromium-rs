// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/fusebox/fusebox_errno.{h,cc}`.
//!
//! Maps file and net errors to the errno values that FUSE returns. The errno
//! values are the Linux ones from `asm-generic/errno-base.h` and `errno.h`.

use chromium_mojom::mojo::public::mojom::base::file_error::FileError;
use net_base_s2::net_error_list::Error as NetError;
use storage_browser_s1::file_system_util::net_error_to_file_error;

const EFAULT: i32 = 14;
const EBUSY: i32 = 16;
const EEXIST: i32 = 17;
const ENOENT: i32 = 2;
const EACCES: i32 = 13;
const EMFILE: i32 = 24;
const ENOMEM: i32 = 12;
const ENOSPC: i32 = 28;
const ENOTDIR: i32 = 20;
const ENOTSUP: i32 = 95;
const EINVAL: i32 = 22;
const ENOTEMPTY: i32 = 39;
const EIO: i32 = 5;

/// Returns the errno value of a file error. `FILE_OK` gives 0.
pub fn file_error_to_errno(error: FileError) -> i32 {
    match error {
        FileError::OK => 0,
        FileError::FAILED => EFAULT,
        FileError::IN_USE => EBUSY,
        FileError::EXISTS => EEXIST,
        FileError::NOT_FOUND => ENOENT,
        FileError::ACCESS_DENIED => EACCES,
        FileError::TOO_MANY_OPENED => EMFILE,
        FileError::NO_MEMORY => ENOMEM,
        FileError::NO_SPACE => ENOSPC,
        FileError::NOT_A_DIRECTORY => ENOTDIR,
        FileError::INVALID_OPERATION => ENOTSUP,
        FileError::SECURITY => EACCES,
        FileError::ABORT => ENOTSUP,
        FileError::NOT_A_FILE => EINVAL,
        FileError::NOT_EMPTY => ENOTEMPTY,
        FileError::INVALID_URL => EINVAL,
        FileError::IO => EIO,
    }
}

/// Returns the errno value of a net error: the file error of
/// `storage::NetErrorToFileError`, then [`file_error_to_errno`].
pub fn net_error_to_errno(error: NetError) -> i32 {
    file_error_to_errno(net_error_to_file_error(error))
}

#[cfg(test)]
mod tests {
    use super::*;
    use net_base_s2::net_error_list::{ERR_ACCESS_DENIED, ERR_FILE_NOT_FOUND, ERR_INVALID_URL, OK};

    #[test]
    fn file_error_to_errno_maps_values() {
        assert_eq!(0, file_error_to_errno(FileError::OK));
        assert_eq!(ENOENT, file_error_to_errno(FileError::NOT_FOUND));
        assert_eq!(EACCES, file_error_to_errno(FileError::SECURITY));
        assert_eq!(EIO, file_error_to_errno(FileError::IO));
    }

    #[test]
    fn net_error_to_errno_maps_values() {
        assert_eq!(0, net_error_to_errno(OK));
        assert_eq!(ENOENT, net_error_to_errno(ERR_FILE_NOT_FOUND));
        assert_eq!(EACCES, net_error_to_errno(ERR_ACCESS_DENIED));
        assert_eq!(EINVAL, net_error_to_errno(ERR_INVALID_URL));
    }
}
