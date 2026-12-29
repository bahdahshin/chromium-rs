// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/history/core/browser/download_slice_info.{h,cc}`.

use crate::download_types::{DownloadId, K_INVALID_DOWNLOAD_ID};

/// `history::DownloadSliceInfo`: the information for each slice of data that is
/// written to the download target file. A download file can have several
/// slices, each with its own offset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DownloadSliceInfo {
    /// The id of the download in the database.
    pub download_id: DownloadId,
    /// Start position of the download request.
    pub offset: i64,
    /// The number of bytes received so far.
    pub received_bytes: i64,
    /// Whether the download stream finished successfully for this slice.
    pub finished: bool,
}

impl Default for DownloadSliceInfo {
    /// The C++ default constructor.
    fn default() -> Self {
        Self {
            download_id: K_INVALID_DOWNLOAD_ID,
            offset: 0,
            received_bytes: 0,
            finished: false,
        }
    }
}

impl DownloadSliceInfo {
    /// `DownloadSliceInfo(download_id, offset, received_bytes, finished)`.
    pub fn new(download_id: DownloadId, offset: i64, received_bytes: i64, finished: bool) -> Self {
        Self {
            download_id,
            offset,
            received_bytes,
            finished,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compare_download_slice_info() {
        let mut info1 = DownloadSliceInfo::new(1, 500, 10, false);
        let info2 = DownloadSliceInfo::new(1, 500, 1000, true);
        assert_ne!(info1, info2);

        info1.received_bytes = 1000;
        assert_ne!(info1, info2);

        info1.finished = true;
        assert_eq!(info1, info2);

        info1.offset = 1;
        assert_ne!(info1, info2);
    }

    #[test]
    fn default_is_invalid_slice() {
        let info = DownloadSliceInfo::default();
        assert_eq!(info.download_id, K_INVALID_DOWNLOAD_ID);
        assert_eq!(info.offset, 0);
        assert_eq!(info.received_bytes, 0);
        assert!(!info.finished);
    }
}
