// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/glic/actor/glic_actor_metrics.{h,cc}`.
//!
//! The histograms are thread-local, as in the other ports of `metrics`. Read
//! them with [`histograms()`].

use std::cell::RefCell;

use chromium_base::metrics::Histograms;

/// `GlicActorTaskIdMismatchMethod`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GlicActorTaskIdMismatchMethod {
    PerformActions = 0,
    CancelActions = 1,
    StopActorTask = 2,
    PauseActorTask = 3,
    ResumeActorTask = 4,
    InterruptActorTask = 5,
    UninterruptActorTask = 6,
    UpdateActorTaskStepProgress = 7,
    CreateActorTab = 8,
}

impl GlicActorTaskIdMismatchMethod {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::CreateActorTab;

    /// `ToString(GlicActorTaskIdMismatchMethod)`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::PerformActions => "PerformActions",
            Self::CancelActions => "CancelActions",
            Self::StopActorTask => "StopActorTask",
            Self::PauseActorTask => "PauseActorTask",
            Self::ResumeActorTask => "ResumeActorTask",
            Self::InterruptActorTask => "InterruptActorTask",
            Self::UninterruptActorTask => "UninterruptActorTask",
            Self::UpdateActorTaskStepProgress => "UpdateActorTaskStepProgress",
            Self::CreateActorTab => "CreateActorTab",
        }
    }
}

/// `GlicActorTaskIdMismatchReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GlicActorTaskIdMismatchReason {
    /// Session has no active task, but client provided a non-null task ID.
    NoCurrentTask = 0,
    /// Session has an active task, but client provided a null or empty task ID.
    ProvidedTaskIdNull = 1,
    /// Session has an active task, but client provided a different task ID.
    TaskIdMismatch = 2,
    /// Neither the session nor the client specified a valid task ID.
    BothNull = 3,
}

impl GlicActorTaskIdMismatchReason {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::BothNull;

    /// `ToString(GlicActorTaskIdMismatchReason)`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NoCurrentTask => "NoCurrentTask",
            Self::ProvidedTaskIdNull => "ProvidedTaskIdNull",
            Self::TaskIdMismatch => "TaskIdMismatch",
            Self::BothNull => "BothNull",
        }
    }
}

thread_local! {
    static HISTOGRAMS: RefCell<Histograms> = RefCell::new(Histograms::default());
}

/// The histogram samples that this thread has recorded. The clone shares the
/// same samples.
pub fn histograms() -> Histograms {
    HISTOGRAMS.with(|histograms| histograms.borrow().clone())
}

/// `RecordTaskIdMatchesCurrent`.
pub fn record_task_id_matches_current(matches: bool) {
    HISTOGRAMS.with(|histograms| {
        histograms
            .borrow()
            .record("Glic.Actor.TaskIdMatchesCurrent", i64::from(matches))
    });
}

/// `RecordTaskIdMismatch`.
pub fn record_task_id_mismatch(
    method: GlicActorTaskIdMismatchMethod,
    reason: GlicActorTaskIdMismatchReason,
) {
    HISTOGRAMS.with(|histograms| {
        let histograms = histograms.borrow();
        histograms.record("Glic.Actor.TaskIdMismatch.Method", method as i64);
        histograms.record("Glic.Actor.TaskIdMismatch.Reason", reason as i64);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_match_the_cpp_strings() {
        assert_eq!(
            GlicActorTaskIdMismatchMethod::PerformActions.as_str(),
            "PerformActions"
        );
        assert_eq!(
            GlicActorTaskIdMismatchMethod::CreateActorTab.as_str(),
            "CreateActorTab"
        );
        assert_eq!(
            GlicActorTaskIdMismatchReason::NoCurrentTask.as_str(),
            "NoCurrentTask"
        );
        assert_eq!(GlicActorTaskIdMismatchReason::BothNull.as_str(), "BothNull");
    }

    #[test]
    fn records_the_enum_values() {
        record_task_id_matches_current(true);
        record_task_id_mismatch(
            GlicActorTaskIdMismatchMethod::StopActorTask,
            GlicActorTaskIdMismatchReason::TaskIdMismatch,
        );
        let h = histograms();
        assert_eq!(h.samples("Glic.Actor.TaskIdMatchesCurrent"), vec![1]);
        assert_eq!(h.samples("Glic.Actor.TaskIdMismatch.Method"), vec![2]);
        assert_eq!(h.samples("Glic.Actor.TaskIdMismatch.Reason"), vec![2]);
    }
}
