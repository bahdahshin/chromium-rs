// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/download/internal/background_service/startup_status.h`
//! and `startup_status.cc`.

/// `download::StartupStatus`. Each component sets its flag once its
/// initialization has finished; `None` means it has not finished yet.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct StartupStatus {
    pub driver_ok: Option<bool>,
    pub model_ok: Option<bool>,
    pub file_monitor_ok: Option<bool>,
}

impl StartupStatus {
    /// Resets all startup state tracking.
    pub fn reset(&mut self) {
        self.driver_ok = None;
        self.model_ok = None;
        self.file_monitor_ok = None;
    }

    /// Whether or not all components have finished initialization. This does
    /// not mean that all of them were initialized successfully.
    pub fn complete(&self) -> bool {
        self.driver_ok.is_some() && self.model_ok.is_some() && self.file_monitor_ok.is_some()
    }

    /// Whether or not all components have initialized successfully. Should only
    /// be called once `complete()` is true.
    ///
    /// # Panics
    ///
    /// Panics if a component has not finished yet. The C++ `DCHECK` is
    /// followed by `value()` calls on empty optionals, which end the process
    /// in every build.
    pub fn ok(&self) -> bool {
        assert!(
            self.complete(),
            "StartupStatus::ok() before all components finished"
        );
        self.driver_ok == Some(true)
            && self.model_ok == Some(true)
            && self.file_monitor_ok == Some(true)
    }

    /// Whether any of the components has failed to initialize.
    pub fn failed(&self) -> bool {
        self.driver_ok == Some(false)
            || self.model_ok == Some(false)
            || self.file_monitor_ok == Some(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_status_is_incomplete_and_not_failed() {
        let status = StartupStatus::default();
        assert!(!status.complete());
        assert!(!status.failed());
    }

    #[test]
    fn complete_and_ok_when_all_succeed() {
        let status = StartupStatus {
            driver_ok: Some(true),
            model_ok: Some(true),
            file_monitor_ok: Some(true),
        };
        assert!(status.complete());
        assert!(status.ok());
        assert!(!status.failed());
    }

    #[test]
    fn failed_when_one_component_fails() {
        let status = StartupStatus {
            driver_ok: Some(true),
            model_ok: Some(false),
            file_monitor_ok: Some(true),
        };
        assert!(status.complete());
        assert!(!status.ok());
        assert!(status.failed());
    }

    #[test]
    fn failed_before_all_complete() {
        let status = StartupStatus {
            driver_ok: Some(false),
            model_ok: None,
            file_monitor_ok: None,
        };
        assert!(!status.complete());
        assert!(status.failed());
    }

    #[test]
    #[should_panic]
    fn ok_panics_before_all_components_finished() {
        let status = StartupStatus {
            driver_ok: Some(true),
            model_ok: Some(true),
            file_monitor_ok: None,
        };
        let _ = status.ok();
    }

    #[test]
    fn reset_clears_all_flags() {
        let mut status = StartupStatus {
            driver_ok: Some(true),
            model_ok: Some(false),
            file_monitor_ok: Some(true),
        };
        status.reset();
        assert_eq!(status, StartupStatus::default());
    }
}
