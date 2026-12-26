// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/metrics_reporting/metric_reporting_controller.h`
//! and `.cc`: starts and stops reporting when a reporting setting changes.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromeos_ash_s7::reporting_settings::ReportingSettings;
use chromium_base::observers::Subscription;
use chromium_base::task::TaskQueue;

/// `reporting::MetricReportingController`. Tells the caller when the reporting
/// setting at `setting_path` is enabled or disabled.
///
/// Settings that are not trusted yet are read again on the task queue `queue`,
/// as the C++ code posts `BindPostTaskToCurrentDefault` to the current sequence.
pub struct MetricReportingController {
    inner: Rc<ControllerInner>,
}

struct ControllerInner {
    reporting_settings: Rc<dyn ReportingSettings>,
    setting_path: String,
    setting_enabled_default_value: bool,
    queue: TaskQueue,
    on_setting_enabled: RefCell<Rc<dyn Fn()>>,
    on_setting_disabled: RefCell<Rc<dyn Fn()>>,
    setting_enabled: Cell<bool>,
    // Kept only so the observer is removed when this controller is dropped.
    subscription: RefCell<Option<Subscription>>,
}

impl MetricReportingController {
    pub fn new(
        reporting_settings: Rc<dyn ReportingSettings>,
        setting_path: &str,
        setting_enabled_default_value: bool,
        queue: TaskQueue,
    ) -> Self {
        let inner = Rc::new(ControllerInner {
            reporting_settings,
            setting_path: setting_path.to_owned(),
            setting_enabled_default_value,
            queue,
            on_setting_enabled: RefCell::new(Rc::new(|| {})),
            on_setting_disabled: RefCell::new(Rc::new(|| {})),
            setting_enabled: Cell::new(false),
            subscription: RefCell::new(None),
        });
        inner.update_setting();
        let weak: Weak<ControllerInner> = Rc::downgrade(&inner);
        let subscription = inner.reporting_settings.add_settings_observer(
            &inner.setting_path,
            Box::new(move || {
                if let Some(this) = weak.upgrade() {
                    this.update_setting();
                }
            }),
        );
        *inner.subscription.borrow_mut() = Some(subscription);
        Self { inner }
    }

    /// Whether reporting is currently enabled.
    pub fn is_enabled(&self) -> bool {
        self.inner.setting_enabled.get()
    }

    /// `SetSettingUpdateCb`: `on_setting_enabled` runs now if the setting is
    /// enabled. Then, whenever the state changes, the matching callback runs.
    /// `on_setting_disabled` defaults to nothing in C++; pass a no-op closure for
    /// that.
    pub fn set_setting_update_cb(
        &self,
        on_setting_enabled: Rc<dyn Fn()>,
        on_setting_disabled: Rc<dyn Fn()>,
    ) {
        *self.inner.on_setting_enabled.borrow_mut() = Rc::clone(&on_setting_enabled);
        *self.inner.on_setting_disabled.borrow_mut() = on_setting_disabled;
        if self.inner.setting_enabled.get() {
            on_setting_enabled();
        }
    }
}

impl ControllerInner {
    /// `UpdateSetting`: reads the setting and runs the callbacks if it changed.
    fn update_setting(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        let queue = self.queue.clone();
        let trusted = self
            .reporting_settings
            .prepare_trusted_values(Box::new(move || {
                // Runs on the queue, as BindPostTaskToCurrentDefault does in C++.
                queue.post(move || {
                    if let Some(this) = weak.upgrade() {
                        this.update_setting();
                    }
                });
            }));
        if !trusted {
            return;
        }
        let mut new_setting_enabled = self.setting_enabled_default_value;
        self.reporting_settings
            .get_reporting_enabled(&self.setting_path, &mut new_setting_enabled);
        if self.setting_enabled.get() == new_setting_enabled {
            return;
        }
        self.setting_enabled.set(new_setting_enabled);
        // The callback is cloned out first, so that a callback that sets new
        // callbacks does not find the cell borrowed.
        let callback = if new_setting_enabled {
            Rc::clone(&self.on_setting_enabled.borrow())
        } else {
            Rc::clone(&self.on_setting_disabled.borrow())
        };
        callback();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::FakeReportingSettings;
    use chromium_base::task::TaskQueue;
    use std::cell::Cell;

    const SETTING_PATH: &str = "path";

    struct Fixture {
        settings: Rc<FakeReportingSettings>,
        queue: TaskQueue,
        enable_count: Rc<Cell<i32>>,
        disable_count: Rc<Cell<i32>>,
    }

    fn fixture() -> Fixture {
        Fixture {
            settings: Rc::new(FakeReportingSettings::default()),
            queue: TaskQueue::default(),
            enable_count: Rc::new(Cell::new(0)),
            disable_count: Rc::new(Cell::new(0)),
        }
    }

    impl Fixture {
        fn controller(&self, path: &str, default: bool) -> MetricReportingController {
            MetricReportingController::new(
                Rc::clone(&self.settings) as Rc<dyn ReportingSettings>,
                path,
                default,
                self.queue.clone(),
            )
        }

        fn set_callbacks(&self, controller: &MetricReportingController) {
            let enable = Rc::clone(&self.enable_count);
            let disable = Rc::clone(&self.disable_count);
            controller.set_setting_update_cb(
                Rc::new(move || enable.set(enable.get() + 1)),
                Rc::new(move || disable.set(disable.get() + 1)),
            );
        }
    }

    #[test]
    fn invalid_path_default_disabled() {
        let f = fixture();
        let controller = f.controller("invalid/path", false);
        f.set_callbacks(&controller);
        assert_eq!(f.enable_count.get(), 0);
        assert_eq!(f.disable_count.get(), 0);
    }

    #[test]
    fn invalid_path_default_enabled() {
        let f = fixture();
        let controller = f.controller("invalid/path", true);
        f.set_callbacks(&controller);
        assert_eq!(f.enable_count.get(), 1);
        assert_eq!(f.disable_count.get(), 0);
    }

    #[test]
    fn trusted_check() {
        let f = fixture();
        f.settings.set_reporting_enabled(SETTING_PATH, true);
        f.settings.set_is_trusted(false);
        let controller = f.controller(SETTING_PATH, false);
        f.set_callbacks(&controller);
        assert_eq!(f.enable_count.get(), 0);
        assert_eq!(f.disable_count.get(), 0);
        // The values are trusted now, so the setting is read when the posted
        // update runs.
        f.settings.set_is_trusted(true);
        f.queue.run_until_idle();
        assert_eq!(f.enable_count.get(), 1);
        assert_eq!(f.disable_count.get(), 0);
    }

    #[test]
    fn initially_enabled() {
        let f = fixture();
        f.settings.set_reporting_enabled(SETTING_PATH, true);
        let controller = f.controller(SETTING_PATH, false);
        f.set_callbacks(&controller);
        assert_eq!(f.enable_count.get(), 1);
        assert_eq!(f.disable_count.get(), 0);
        f.settings.set_reporting_enabled(SETTING_PATH, false);
        assert_eq!(f.enable_count.get(), 1);
        assert_eq!(f.disable_count.get(), 1);
        f.settings.set_reporting_enabled(SETTING_PATH, true);
        assert_eq!(f.enable_count.get(), 2);
        assert_eq!(f.disable_count.get(), 1);
        assert!(controller.is_enabled());
    }

    #[test]
    fn initially_disabled() {
        let f = fixture();
        f.settings.set_reporting_enabled(SETTING_PATH, false);
        let controller = f.controller(SETTING_PATH, false);
        f.set_callbacks(&controller);
        assert_eq!(f.enable_count.get(), 0);
        assert_eq!(f.disable_count.get(), 0);
        f.settings.set_reporting_enabled(SETTING_PATH, true);
        assert_eq!(f.enable_count.get(), 1);
        assert_eq!(f.disable_count.get(), 0);
        f.settings.set_reporting_enabled(SETTING_PATH, false);
        assert_eq!(f.enable_count.get(), 1);
        assert_eq!(f.disable_count.get(), 1);
        assert!(!controller.is_enabled());
    }

    #[test]
    fn set_callback_after_enable() {
        let f = fixture();
        f.settings.set_reporting_enabled(SETTING_PATH, false);
        let controller = f.controller(SETTING_PATH, false);
        // Change to enable.
        f.settings.set_reporting_enabled(SETTING_PATH, true);
        f.set_callbacks(&controller);
        // Only the enable callback runs.
        assert_eq!(f.enable_count.get(), 1);
        assert_eq!(f.disable_count.get(), 0);
        // Change to disable.
        f.settings.set_reporting_enabled(SETTING_PATH, false);
        assert_eq!(f.enable_count.get(), 1);
        assert_eq!(f.disable_count.get(), 1);
    }

    #[test]
    fn set_callback_after_disable() {
        let f = fixture();
        f.settings.set_reporting_enabled(SETTING_PATH, true);
        let controller = f.controller(SETTING_PATH, false);
        // Change to disable.
        f.settings.set_reporting_enabled(SETTING_PATH, false);
        f.set_callbacks(&controller);
        // No callbacks run.
        assert_eq!(f.enable_count.get(), 0);
        assert_eq!(f.disable_count.get(), 0);
        // Change to enable.
        f.settings.set_reporting_enabled(SETTING_PATH, true);
        assert_eq!(f.enable_count.get(), 1);
        assert_eq!(f.disable_count.get(), 0);
    }
}
