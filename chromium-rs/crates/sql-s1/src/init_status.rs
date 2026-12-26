// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `sql/init_status.h`.

/// `sql::InitStatus`: the result of opening a database.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum InitStatus {
    /// `INIT_OK`.
    InitOk,

    /// `INIT_FAILURE`: some error, usually I/O related opening the file.
    InitFailure,

    /// `INIT_TOO_NEW`: the database is from a future version of the app and
    /// cannot be read.
    InitTooNew,

    /// `INIT_OK_WITH_DATA_LOSS`: the database was deleted and re-opened
    /// successfully.
    InitOkWithDataLoss,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_distinct() {
        let all = [
            InitStatus::InitOk,
            InitStatus::InitFailure,
            InitStatus::InitTooNew,
            InitStatus::InitOkWithDataLoss,
        ];
        for (index, status) in all.iter().enumerate() {
            for (other_index, other) in all.iter().enumerate() {
                assert_eq!(status == other, index == other_index);
            }
        }
    }
}
