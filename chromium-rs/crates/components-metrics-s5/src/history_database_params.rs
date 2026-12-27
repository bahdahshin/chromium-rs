// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/history/core/browser/history_database_params.{h,cc}`.

use std::path::PathBuf;

use components_variations_s2::channel::Channel;

use crate::download_types::DownloadInterruptReason;

/// `history::HistoryDatabaseParams`: the parameters of the `HistoryDatabase`
/// constructor and `Init` methods, so that `HistoryService` and
/// `HistoryBackend` can pass them around.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryDatabaseParams {
    /// The directory of the history files (`base::FilePath`).
    pub history_dir: PathBuf,
    /// The interrupt reason for downloads that are not interrupted.
    pub download_interrupt_reason_none: DownloadInterruptReason,
    /// The interrupt reason for downloads that were interrupted by a crash.
    pub download_interrupt_reason_crash: DownloadInterruptReason,
    /// The release channel.
    pub channel: Channel,
}

impl Default for HistoryDatabaseParams {
    /// The C++ default constructor: an empty directory, zero reasons, and the
    /// `UNKNOWN` channel.
    fn default() -> Self {
        Self {
            history_dir: PathBuf::new(),
            download_interrupt_reason_none: 0,
            download_interrupt_reason_crash: 0,
            channel: Channel::Unknown,
        }
    }
}

impl HistoryDatabaseParams {
    /// `HistoryDatabaseParams(history_dir, none, crash, channel)`.
    pub fn new(
        history_dir: PathBuf,
        download_interrupt_reason_none: DownloadInterruptReason,
        download_interrupt_reason_crash: DownloadInterruptReason,
        channel: Channel,
    ) -> Self {
        Self {
            history_dir,
            download_interrupt_reason_none,
            download_interrupt_reason_crash,
            channel,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_params() {
        let params = HistoryDatabaseParams::default();
        assert!(params.history_dir.as_os_str().is_empty());
        assert_eq!(params.download_interrupt_reason_none, 0);
        assert_eq!(params.download_interrupt_reason_crash, 0);
        assert_eq!(params.channel, Channel::Unknown);
    }

    #[test]
    fn new_keeps_every_field() {
        let params = HistoryDatabaseParams::new(PathBuf::from("/tmp/h"), 1, 2, Channel::Dev);
        assert_eq!(params.history_dir, PathBuf::from("/tmp/h"));
        assert_eq!(params.download_interrupt_reason_none, 1);
        assert_eq!(params.download_interrupt_reason_crash, 2);
        assert_eq!(params.channel, Channel::Dev);
    }
}
