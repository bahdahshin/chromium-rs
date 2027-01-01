// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/file_system_access_write_item.h` and `.cc`.

use std::rc::Weak;

use content_public_s1::global_routing_id::GlobalRenderFrameHostId;
use net_base_s6::file_path::FilePath;
use url_s2::gurl::GURL;

use crate::stand_ins::{BrowserContextRef, WebContentsRef};

/// `content::FileSystemAccessWriteItem`: the state of a closed
/// `FileSystemAccessFileWriter`, with what a Safe Browsing download check needs.
#[derive(Debug, Default)]
pub struct FileSystemAccessWriteItem {
    /// The path on disk where the data will eventually end up.
    pub target_file_path: FilePath,
    /// The path on disk where the data was written. If the check completes,
    /// the file here is moved to `target_file_path`.
    pub full_path: FilePath,
    /// SHA-256 hash of the file contents. Binary, so it is bytes.
    pub sha256_hash: Vec<u8>,
    /// Size of the file in bytes.
    pub size: i64,
    /// URL of the frame in which the write operation took place.
    pub frame_url: GURL,
    /// ID of the outermost main frame in which the write took place.
    pub outermost_main_frame_id: GlobalRenderFrameHostId,
    /// ID of the frame in which the write took place.
    pub initiating_frame_id: GlobalRenderFrameHostId,
    /// True if the frame had a transient user activation when the writer was
    /// created.
    pub has_user_gesture: bool,
    /// The web contents the writer is for. Not owned. `None` when the caller
    /// passes no web contents, which
    /// `FileSystemAccessPermissionContext::perform_after_write_checks` fills in.
    pub web_contents: Option<Weak<dyn WebContentsRef>>,
    /// The browser context the writer is for. Not owned. `None` as for
    /// `web_contents`.
    pub browser_context: Option<Weak<dyn BrowserContextRef>>,
}
