// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gl/progress_reporter.h`: reports forward progress to the GPU watchdog.

/// Used by the context group and the GL interface to report when they make
/// forward progress, which delays the watchdog timeout. It has only a pure
/// virtual method, so it is a trait.
pub trait ProgressReporter {
    fn report_progress(&self);
}

/// Reports progress when it is created and when it is dropped. It does nothing
/// when there is no reporter.
pub struct ScopedProgressReporter<'a> {
    progress_reporter: Option<&'a dyn ProgressReporter>,
}

impl<'a> ScopedProgressReporter<'a> {
    pub fn new(progress_reporter: Option<&'a dyn ProgressReporter>) -> Self {
        if let Some(reporter) = progress_reporter {
            reporter.report_progress();
        }
        Self { progress_reporter }
    }
}

impl Drop for ScopedProgressReporter<'_> {
    fn drop(&mut self) {
        if let Some(reporter) = self.progress_reporter {
            reporter.report_progress();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[derive(Default)]
    struct Counter(Cell<u32>);

    impl ProgressReporter for Counter {
        fn report_progress(&self) {
            self.0.set(self.0.get() + 1);
        }
    }

    #[test]
    fn scoped_reporter_reports_on_creation_and_drop() {
        let counter = Counter::default();
        {
            let _scoped = ScopedProgressReporter::new(Some(&counter));
            assert_eq!(counter.0.get(), 1);
        }
        assert_eq!(counter.0.get(), 2);
    }

    #[test]
    fn scoped_reporter_without_reporter_does_nothing() {
        let _scoped = ScopedProgressReporter::new(None);
    }
}
