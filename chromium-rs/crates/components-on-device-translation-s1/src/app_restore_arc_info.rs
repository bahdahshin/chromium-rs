// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/app_restore/app_restore_arc_info.{h,cc}`.
//!
//! `AppRestoreArcInfo` is the singleton of this thread, reached through
//! [`with_instance`] in place of `GetInstance()`.

use std::rc::Rc;

use chromium_base::observers::ObserverList;

/// `AppRestoreArcInfo::Observer`. The default methods do nothing.
pub trait AppRestoreArcInfoObserver {
    /// Invoked when the task is created for an ARC app.
    fn on_task_created(&self, _app_id: &str, _task_id: i32, _session_id: i32) {}
    /// Invoked when the task is destroyed for an ARC app.
    fn on_task_destroyed(&self, _task_id: i32) {}
    /// Invoked when the ARC instance connection is ready or closed.
    fn on_arc_connection_changed(&self, _is_connection_ready: bool) {}
    /// Invoked when the task theme colors are updated for an ARC app.
    fn on_task_theme_color_updated(
        &self,
        _task_id: i32,
        _primary_color: u32,
        _status_bar_color: u32,
    ) {
    }
    /// Invoked when Google Play Store is enabled or disabled.
    fn on_arc_play_store_enabled_changed(&self, _enabled: bool) {}
}

/// `AppRestoreArcInfo`: provides information about ARC apps to its observers.
#[derive(Default)]
pub struct AppRestoreArcInfo {
    observers: ObserverList<dyn AppRestoreArcInfoObserver>,
}

thread_local! {
    static INSTANCE: AppRestoreArcInfo = AppRestoreArcInfo::new();
}

/// `AppRestoreArcInfo::GetInstance()`: runs `f` with the singleton of this
/// thread.
pub fn with_instance<R>(f: impl FnOnce(&AppRestoreArcInfo) -> R) -> R {
    INSTANCE.with(f)
}

impl AppRestoreArcInfo {
    /// The constructor.
    pub fn new() -> Self {
        Self::default()
    }

    /// `AddObserver`.
    pub fn add_observer(&self, observer: &Rc<dyn AppRestoreArcInfoObserver>) {
        self.observers.add(observer);
    }

    /// `RemoveObserver`.
    pub fn remove_observer(&self, observer: &Rc<dyn AppRestoreArcInfoObserver>) {
        self.observers.remove(observer);
    }

    /// `NotifyTaskCreated`.
    pub fn notify_task_created(&self, app_id: &str, task_id: i32, session_id: i32) {
        self.observers
            .notify(|observer| observer.on_task_created(app_id, task_id, session_id));
    }

    /// `NotifyTaskDestroyed`.
    pub fn notify_task_destroyed(&self, task_id: i32) {
        self.observers
            .notify(|observer| observer.on_task_destroyed(task_id));
    }

    /// `NotifyArcConnectionChanged`.
    pub fn notify_arc_connection_changed(&self, is_connection_ready: bool) {
        self.observers
            .notify(|observer| observer.on_arc_connection_changed(is_connection_ready));
    }

    /// `NotifyPlayStoreEnabledChanged`.
    pub fn notify_play_store_enabled_changed(&self, enabled: bool) {
        self.observers
            .notify(|observer| observer.on_arc_play_store_enabled_changed(enabled));
    }

    /// `NotifyTaskThemeColorUpdated`.
    pub fn notify_task_theme_color_updated(
        &self,
        task_id: i32,
        primary_color: u32,
        status_bar_color: u32,
    ) {
        self.observers.notify(|observer| {
            observer.on_task_theme_color_updated(task_id, primary_color, status_bar_color)
        });
    }
}
