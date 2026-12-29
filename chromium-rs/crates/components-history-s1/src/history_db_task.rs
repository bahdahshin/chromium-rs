// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/history/core/browser/history_db_task.h`.
//!
//! `HistoryBackend` and `HistoryDatabase` are not ported yet. The task is
//! generic over them, so that the caller chooses the types.

/// `history::HistoryDBTask`.
pub trait HistoryDBTask<Backend: ?Sized, Db: ?Sized> {
    /// Invoked on the database thread. Returns true when the task is done.
    /// Returning false means it runs again after other tasks had a turn.
    fn run_on_db_thread(&mut self, backend: &mut Backend, db: &mut Db) -> bool;

    /// Invoked on the main thread once `run_on_db_thread` has returned true.
    /// The caller invokes it only if the request was not canceled.
    fn done_run_on_main_thread(&mut self);
}
