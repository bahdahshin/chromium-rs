// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `NavigationMonitor`, from
//! `components/download/public/background_service/navigation_monitor.h`.
//!
//! This is the interface only. `NavigationMonitor` is a `KeyedService`.

use chromium_base::time::TimeDelta;
use components_feature_engagement_s1::keyed_service::KeyedService;
use std::rc::Weak;

/// `NavigationEvent`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavigationEvent {
    StartNavigation = 0,
    NavigationComplete = 1,
}

/// `NavigationMonitor::Observer`.
pub trait NavigationMonitorObserver {
    /// Called when a navigation event happens.
    fn on_navigation_event(&self);

    /// Called immediately when all tracked navigations finish, before the
    /// navigation completion delay elapses.
    fn on_navigation_completed(&self);
}

/// Propagates the navigation events to the download service.
pub trait NavigationMonitor: KeyedService {
    /// Starts to listen to navigation events. `None` stops the observer.
    fn set_observer(&mut self, observer: Option<Weak<dyn NavigationMonitorObserver>>);

    /// Called when a navigation event happens.
    fn on_navigation_event(&mut self, event: NavigationEvent);

    /// Whether the system is busy with navigations, rather than idle.
    fn is_navigation_in_progress(&self) -> bool;

    /// Configures the delays before the observers are notified.
    /// `navigation_completion_delay` is the time without navigation activity
    /// after which the system is considered idle. `navigation_timeout_delay` is
    /// the longest time from the start of a navigation after which the
    /// navigation is considered lost, so that the download service can resume.
    fn configure(
        &mut self,
        navigation_completion_delay: TimeDelta,
        navigation_timeout_delay: TimeDelta,
    );

    /// A weak reference to the monitor. It is invalidated on shutdown or when
    /// the monitor is dropped.
    fn get_weak_ptr(&self) -> Weak<dyn NavigationMonitor>;
}
