// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/export/export_progress_status.h`.

/// `password_manager::ExportProgressStatus`: the state of a password export.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ExportProgressStatus {
    NotStarted,
    InProgress,
    Succeeded,
    FailedCancelled,
    FailedWrite,
}
