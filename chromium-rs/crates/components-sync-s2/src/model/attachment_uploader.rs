// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/model/attachment_uploader.h`.

use std::path::Path;

use url_s2::gurl::GURL;

/// `AttachmentUploadError`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AttachmentUploadError {
    TransientError,
    PermanentError,
}

/// Called once the initial upload handshake succeeds with a valid resumable
/// session URL. If the server returns a missing or malformed URL, the
/// completion callback is called with an error instead.
pub type UploadUrlCallback = Box<dyn FnOnce(&GURL)>;

/// Called when the upload finishes: with the server-assigned temporary blob id on
/// success, or with an error on failure.
pub type CompletionCallback = Box<dyn FnOnce(Result<String, AttachmentUploadError>)>;

/// `AttachmentUploader`: interface for starting and resuming blob attachment
/// uploads. It is reference-counted, and used on a single sequence, so the
/// implementation is shared through an `Rc`. The callbacks run on that sequence.
pub trait AttachmentUploader {
    /// Starts a new upload of the local file at `file_path`. The callbacks are
    /// never called synchronously during this call. Returns a closure that
    /// cancels the upload that is in flight.
    #[must_use]
    fn start_upload(
        &self,
        file_path: &Path,
        upload_url_callback: UploadUrlCallback,
        completion_callback: CompletionCallback,
    ) -> Box<dyn FnOnce()>;

    /// Resumes an interrupted upload session at `upload_url` for the local file
    /// at `file_path`. The callback is never called synchronously during this
    /// call. Returns a closure that cancels the upload that is in flight.
    #[must_use]
    fn resume_upload(
        &self,
        file_path: &Path,
        upload_url: &GURL,
        completion_callback: CompletionCallback,
    ) -> Box<dyn FnOnce()>;
}
