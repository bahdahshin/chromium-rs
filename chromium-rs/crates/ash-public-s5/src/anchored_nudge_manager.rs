// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/public/cpp/system/anchored_nudge_manager.h` and `.cc`: shows the
//! anchored nudges.
//!
//! `AnchoredNudgeData` and `ScopedNudgePause` are defined outside this slice,
//! so the trait takes them as associated types. The singleton is not ported:
//! a thread-local slot cannot be generic over those types (see lib.rs).

use ash_constants_s3::notifier_catalogs::NudgeCatalogName;

/// `ash::AnchoredNudgeManager`.
pub trait AnchoredNudgeManager {
    /// `ash::AnchoredNudgeData`.
    type NudgeData;
    /// `ash::ScopedNudgePause`: while it is alive, no nudge is shown.
    type ScopedPause;

    /// Shows an anchored nudge with `nudge_data`. It stays until it is canceled,
    /// it times out, or its anchor is deleted or hidden. It is not created if the
    /// anchor is invisible or has no widget, or while a window is in trusted
    /// pinned mode.
    fn show(&self, nudge_data: &mut Self::NudgeData);

    /// Cancels the anchored nudge with `id`.
    fn cancel(&self, id: &str);

    /// Records the nudge "TimeToAction" metric. Does nothing if the nudge
    /// `catalog_name` was not shown before.
    fn maybe_record_nudge_action(&self, catalog_name: NudgeCatalogName);

    /// Whether the nudge with `id` is shown at the moment.
    fn is_nudge_shown(&self, id: &str) -> bool;

    /// Creates a pause that closes all nudges and prevents new ones while it
    /// is alive.
    fn create_scoped_pause(&self) -> Self::ScopedPause;

    /// Stops all nudges from showing up, until [`Self::resume`] is called. Used
    /// by `ScopedNudgePause`.
    fn pause(&self);

    /// Resumes showing nudges. Used by `ScopedNudgePause`.
    fn resume(&self);
}
