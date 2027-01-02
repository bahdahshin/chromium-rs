// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/browser/field_trial_recorder`: the browser end of the
//! `content::mojom::FieldTrialRecorder` interface. A renderer reports the field
//! trials that it activated, and the browser activates the same trials.
//!
//! The interface is a trait here, since the generated bindings of
//! `chromium-mojom` do not have `content/common/field_trial_recorder.mojom`.

use std::cell::Cell;
use std::rc::Rc;
use std::thread::{self, ThreadId};

use chromium_mojom::bindings::PendingReceiver;
use components_variations_s2::field_trial::FieldTrialList;
use media_base_s11::self_owned::make_self_owned;

/// The `content::mojom::FieldTrialRecorder` interface.
pub trait FieldTrialRecorderInterface {
    /// `FieldTrialActivated(string trial_name)`.
    fn field_trial_activated(&self, trial_name: String);
}

/// `content::FieldTrialRecorder`. Its calls must come on the thread that created
/// it, as the C++ `ThreadChecker` requires.
pub struct FieldTrialRecorder {
    /// The thread that the recorder was created on.
    thread: ThreadId,
    /// The trials that have been activated, counted, for the tests.
    activated: Cell<usize>,
}

impl Default for FieldTrialRecorder {
    fn default() -> Self {
        Self::new()
    }
}

impl FieldTrialRecorder {
    /// `FieldTrialRecorder::FieldTrialRecorder()`: binds the recorder to the
    /// current thread.
    pub fn new() -> Self {
        Self {
            thread: thread::current().id(),
            activated: Cell::new(0),
        }
    }

    /// `FieldTrialRecorder::Create`: serves `receiver` with a new recorder, which
    /// lives until the remote end is dropped.
    pub fn create(receiver: PendingReceiver<dyn FieldTrialRecorderInterface>) {
        make_self_owned(receiver, Rc::new(Self::new()));
    }

    /// The number of trials that this recorder has activated.
    pub fn activated_count(&self) -> usize {
        self.activated.get()
    }
}

impl FieldTrialRecorderInterface for FieldTrialRecorder {
    /// `FieldTrialRecorder::FieldTrialActivated`: finds the full name of the trial,
    /// which finalizes its group and activates it in the browser process.
    ///
    /// # Panics
    ///
    /// Panics when it is called on a thread other than the one that created the
    /// recorder, as the C++ `CHECK` does.
    fn field_trial_activated(&self, trial_name: String) {
        assert!(
            thread::current().id() == self.thread,
            "FieldTrialActivated must be called on the thread that created the recorder"
        );
        self.activated.set(self.activated.get() + 1);
        // The group is chosen and the trial is activated by the lookup.
        let _ = FieldTrialList::find_full_name(&trial_name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn activation_counts_the_trial() {
        let recorder = FieldTrialRecorder::new();
        recorder.field_trial_activated("SomeTrial".to_string());
        assert_eq!(1, recorder.activated_count());
    }

    #[test]
    fn activation_on_another_thread_panics() {
        let recorder = FieldTrialRecorder::new();
        // The recorder is moved to another thread, which then activates a trial.
        let result = std::thread::spawn(move || {
            recorder.field_trial_activated("SomeTrial".to_string());
        })
        .join();
        assert!(result.is_err());
    }
}
