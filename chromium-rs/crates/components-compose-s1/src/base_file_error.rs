// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `base::File::Error` from `base/files/file.h`. No crate has that header, so
//! the enum is ported here: the values are those of the C++ enum, without
//! `FILE_ERROR_MAX`, which is only a count of them.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BaseFileError {
    Ok = 0,
    Failed = -1,
    InUse = -2,
    Exists = -3,
    NotFound = -4,
    AccessDenied = -5,
    TooManyOpened = -6,
    NoMemory = -7,
    NoSpace = -8,
    NotADirectory = -9,
    InvalidOperation = -10,
    Security = -11,
    Abort = -12,
    NotAFile = -13,
    NotEmpty = -14,
    InvalidUrl = -15,
    Io = -16,
}
