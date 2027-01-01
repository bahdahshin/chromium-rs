// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/webshare/prepare_subdirectory_task.{h,cc}`.
//!
//! [`PrepareSubDirectoryTask`] creates the parent directories of the files of
//! a share. C++ runs the creation on the thread pool and replies on the UI
//! thread. Here the task runs on the calling thread, and the callback is
//! called before [`PrepareSubDirectoryTask::start`] returns.

use std::fs;
use std::path::PathBuf;

use chrome_browser_s30::store_file_task::{ShareCallback, ShareError};

/// `webshare::PrepareSubDirectoryTask`.
pub struct PrepareSubDirectoryTask {
    subdirectories: Vec<PathBuf>,
    callback: Option<ShareCallback>,
}

impl PrepareSubDirectoryTask {
    /// `PrepareSubDirectoryTask(subdirectories, callback)`.
    pub fn new(subdirectories: Vec<PathBuf>, callback: ShareCallback) -> Self {
        Self {
            subdirectories,
            callback: Some(callback),
        }
    }

    /// `Start()`: creates the directories, then runs the callback once. The
    /// task is consumed, as the C++ task is deleted by its owner after the reply.
    pub fn start(mut self) {
        let result = Self::prepare_sub_directories(&self.subdirectories);
        self.on_prepare_sub_directories(result);
    }

    /// `PrepareSubDirectories`: creates the parent directory of each file, and
    /// stops at the first failure.
    fn prepare_sub_directories(subdirectories: &[PathBuf]) -> std::io::Result<()> {
        for subdirectory in subdirectories {
            let parent = subdirectory.parent().unwrap_or_else(|| "".as_ref());
            fs::create_dir_all(parent)?;
        }
        Ok(())
    }

    /// `OnPrepareSubDirectories`: maps the result to the share error.
    fn on_prepare_sub_directories(&mut self, result: std::io::Result<()>) {
        let error = match result {
            Ok(()) => ShareError::Ok,
            Err(_) => ShareError::PermissionDenied,
        };
        if let Some(callback) = self.callback.take() {
            callback(error);
        }
    }
}
