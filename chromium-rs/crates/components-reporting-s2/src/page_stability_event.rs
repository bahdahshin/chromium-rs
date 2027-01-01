// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/page_content_annotations/core/page_stability_event.h`.
//!
//! The C++ `std::variant` is the enum [`PageStabilityEvent`]. Each event is
//! also a struct of its own, as in C++, and converts into the enum with
//! `From`.

use chromium_base::time::TimeDelta;
use ui_base_s1::page_transition_types::PageTransition;

/// `PageStabilityMonitorStartEvent`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PageStabilityMonitorStartEvent;

/// `PageStabilityMonitorStartDelayEvent`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PageStabilityMonitorStartDelayEvent {
    /// The delay before the monitor starts.
    pub delay: TimeDelta,
}

/// `PageStabilityMonitorStopEvent`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PageStabilityMonitorStopEvent;

/// `PageStabilityMonitorTearDownEvent`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PageStabilityMonitorTearDownEvent;

/// The data of an [`InteractionContentfulPaintEvent`]: `InteractionContentfulPaintEvent::Data`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InteractionContentfulPaintEventData {
    /// The painted area of the page so far.
    pub total_painted_area: u64,
    /// The painted area added since the last event.
    pub new_painted_area: u64,
    /// Whether the paint stability was reached.
    pub was_stability_reached: bool,
}

/// `InteractionContentfulPaintEvent`. The paint stability monitor may be still
/// actively monitoring for interaction effects after the stability was
/// reached. The event may still be invoked to record metrics after the
/// stability was reached, but the data would be unset.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InteractionContentfulPaintEvent {
    /// The data, unset after the stability was reached.
    pub data: Option<InteractionContentfulPaintEventData>,
}

/// `PaintStabilityMonitorStartedEvent`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PaintStabilityMonitorStartedEvent {
    /// The painted area when the monitor started.
    pub initial_painted_area: u64,
}

/// `PaintStabilityDetectedEvent`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PaintStabilityDetectedEvent {
    /// The painted area so far.
    pub total_painted_area: u64,
    /// Whether the monitor is waiting for the paint to become stable.
    pub is_waiting_for_stable: bool,
}

/// `PaintStabilityReachedEvent`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PaintStabilityReachedEvent;

/// `NetworkIdleEvent`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NetworkIdleEvent;

/// `MainThreadIdleEvent`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MainThreadIdleEvent;

/// `NetworkAndMainThreadIdleEvent`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NetworkAndMainThreadIdleEvent;

/// `DidCommitProvisionalLoadEvent`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DidCommitProvisionalLoadEvent {
    /// The transition of the committed load.
    pub transition: PageTransition,
}

/// `DidFailProvisionalLoadEvent`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DidFailProvisionalLoadEvent;

/// `DidSetPageLifecycleStateEvent`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DidSetPageLifecycleStateEvent;

/// `NetworkAndMainThreadStabilityMonitorCreatedEvent`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NetworkAndMainThreadStabilityMonitorCreatedEvent {
    /// The number of requests when the monitor was created.
    pub starting_request_count: usize,
}

/// `NetworkAndMainThreadStabilityMonitorStartedEvent`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NetworkAndMainThreadStabilityMonitorStartedEvent {
    /// The number of requests when the monitor started.
    pub after_request_count: usize,
}

/// `PageStabilityEvent`: every event emitted by the stability monitors. This
/// event-based system allows the PageStabilityMonitorDelegate to observe
/// fine-grained internal details without the monitors needing to know about
/// the delegate's specific logging requirements.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageStabilityEvent {
    /// [`PageStabilityMonitorStartEvent`].
    MonitorStart(PageStabilityMonitorStartEvent),
    /// [`PageStabilityMonitorStartDelayEvent`].
    MonitorStartDelay(PageStabilityMonitorStartDelayEvent),
    /// [`PageStabilityMonitorStopEvent`].
    MonitorStop(PageStabilityMonitorStopEvent),
    /// [`PageStabilityMonitorTearDownEvent`].
    MonitorTearDown(PageStabilityMonitorTearDownEvent),
    /// [`InteractionContentfulPaintEvent`].
    InteractionContentfulPaint(InteractionContentfulPaintEvent),
    /// [`PaintStabilityMonitorStartedEvent`].
    PaintStabilityMonitorStarted(PaintStabilityMonitorStartedEvent),
    /// [`PaintStabilityDetectedEvent`].
    PaintStabilityDetected(PaintStabilityDetectedEvent),
    /// [`PaintStabilityReachedEvent`].
    PaintStabilityReached(PaintStabilityReachedEvent),
    /// [`NetworkIdleEvent`].
    NetworkIdle(NetworkIdleEvent),
    /// [`MainThreadIdleEvent`].
    MainThreadIdle(MainThreadIdleEvent),
    /// [`NetworkAndMainThreadIdleEvent`].
    NetworkAndMainThreadIdle(NetworkAndMainThreadIdleEvent),
    /// [`DidCommitProvisionalLoadEvent`].
    DidCommitProvisionalLoad(DidCommitProvisionalLoadEvent),
    /// [`DidFailProvisionalLoadEvent`].
    DidFailProvisionalLoad(DidFailProvisionalLoadEvent),
    /// [`DidSetPageLifecycleStateEvent`].
    DidSetPageLifecycleState(DidSetPageLifecycleStateEvent),
    /// [`NetworkAndMainThreadStabilityMonitorCreatedEvent`].
    NetworkAndMainThreadStabilityMonitorCreated(NetworkAndMainThreadStabilityMonitorCreatedEvent),
    /// [`NetworkAndMainThreadStabilityMonitorStartedEvent`].
    NetworkAndMainThreadStabilityMonitorStarted(NetworkAndMainThreadStabilityMonitorStartedEvent),
}

macro_rules! impl_from_event {
    ($($event:ident => $variant:ident),* $(,)?) => {
        $(
            impl From<$event> for PageStabilityEvent {
                fn from(event: $event) -> Self {
                    PageStabilityEvent::$variant(event)
                }
            }
        )*
    };
}

impl_from_event!(
    PageStabilityMonitorStartEvent => MonitorStart,
    PageStabilityMonitorStartDelayEvent => MonitorStartDelay,
    PageStabilityMonitorStopEvent => MonitorStop,
    PageStabilityMonitorTearDownEvent => MonitorTearDown,
    InteractionContentfulPaintEvent => InteractionContentfulPaint,
    PaintStabilityMonitorStartedEvent => PaintStabilityMonitorStarted,
    PaintStabilityDetectedEvent => PaintStabilityDetected,
    PaintStabilityReachedEvent => PaintStabilityReached,
    NetworkIdleEvent => NetworkIdle,
    MainThreadIdleEvent => MainThreadIdle,
    NetworkAndMainThreadIdleEvent => NetworkAndMainThreadIdle,
    DidCommitProvisionalLoadEvent => DidCommitProvisionalLoad,
    DidFailProvisionalLoadEvent => DidFailProvisionalLoad,
    DidSetPageLifecycleStateEvent => DidSetPageLifecycleState,
    NetworkAndMainThreadStabilityMonitorCreatedEvent => NetworkAndMainThreadStabilityMonitorCreated,
    NetworkAndMainThreadStabilityMonitorStartedEvent => NetworkAndMainThreadStabilityMonitorStarted,
);
