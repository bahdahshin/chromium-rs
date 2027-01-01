// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui::AXEventRecorder`: keeps a log of the accessibility events that a
//! platform fires, and passes each event to one listener. Port of
//! `ui/accessibility/platform/inspect/ax_event_recorder.{h,cc}`.
//!
//! The C++ class is thread-safe: events may be recorded from any thread, and
//! the listener may change from inside the listener. Here the log and the
//! listener are behind a `Mutex`. The listener is called after the lock is
//! released, so it may call back into the recorder.
//!
//! The C++ `WaitForDoneRecording` is virtual, so that a platform recorder can
//! wait for asynchronous events. The platform recorders are not in this crate:
//! here the method does nothing.

use std::sync::{Arc, Mutex};

use ui_accessibility_s1::ax_inspect::AXPropertyFilter;

/// `ui::AXEventCallback`: called with each event as it is recorded.
pub type AXEventCallback = Arc<dyn Fn(&str) + Send + Sync>;

#[derive(Default)]
struct Listener {
    event_logs: Vec<String>,
    callback: Option<AXEventCallback>,
}

/// `ui::AXEventRecorder`.
pub struct AXEventRecorder {
    only_web_events: bool,
    property_filters: Vec<AXPropertyFilter>,
    // Guarded by the lock, as `on_event_lock_` guards `event_logs_` and
    // `callback_` in C++.
    listener: Mutex<Listener>,
}

impl Default for AXEventRecorder {
    fn default() -> Self {
        Self::new()
    }
}

impl AXEventRecorder {
    /// Makes a recorder that records every event, with no property filters and
    /// no listener.
    pub fn new() -> Self {
        Self {
            only_web_events: false,
            property_filters: Vec::new(),
            listener: Mutex::new(Listener::default()),
        }
    }

    /// Whether only the events of web areas are recorded. Set with
    /// [`Self::set_only_web_events`].
    pub fn only_web_events(&self) -> bool {
        self.only_web_events
    }

    /// Scopes or unscopes the events to a web area.
    pub fn set_only_web_events(&mut self, only_web_events: bool) {
        self.only_web_events = only_web_events;
    }

    /// The filters that say which properties of the event targets are dumped.
    pub fn property_filters(&self) -> &[AXPropertyFilter] {
        &self.property_filters
    }

    /// Sets the filters that say which properties of the event targets are
    /// dumped.
    pub fn set_property_filters(&mut self, property_filters: Vec<AXPropertyFilter>) {
        self.property_filters = property_filters;
    }

    /// Sets `callback` as the listener, which is called on every event fired.
    /// The old listener is dropped after the lock is released.
    pub fn listen_to_events(&self, callback: Option<AXEventCallback>) {
        let old_callback = {
            let mut listener = self.listener_lock();
            std::mem::replace(&mut listener.callback, callback)
        };
        drop(old_callback);
    }

    /// Stops listening to events. Same as `listen_to_events(None)`.
    pub fn stop_listening_to_events(&self) {
        self.listen_to_events(None);
    }

    /// Called to ensure the recorder has finished recording asynchronous
    /// events. Does nothing in this port.
    pub fn wait_for_done_recording(&self) {}

    /// Returns the human-readable log of the events, one string per event.
    pub fn get_event_logs(&self) -> Vec<String> {
        self.listener_lock().event_logs.clone()
    }

    /// Records `event` and passes it to the listener. Called by a platform
    /// recorder for each event that it fires.
    pub fn on_event(&self, event: &str) {
        let callback = {
            let mut listener = self.listener_lock();
            listener.event_logs.push(event.to_string());
            listener.callback.clone()
        };
        if let Some(callback) = callback {
            callback(event);
        }
    }

    /// Locks the listener. A lock that a panicking thread poisoned is used as
    /// it is.
    fn listener_lock(&self) -> std::sync::MutexGuard<'_, Listener> {
        self.listener
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Mutex as StdMutex;

    #[test]
    fn stop_listening_to_events_from_callback() {
        let recorder = Arc::new(AXEventRecorder::new());
        let callback_count = Arc::new(AtomicUsize::new(0));
        let logs_seen_in_callback = Arc::new(StdMutex::new(Vec::<String>::new()));
        let weak = Arc::downgrade(&recorder);
        let count = Arc::clone(&callback_count);
        let seen = Arc::clone(&logs_seen_in_callback);
        recorder.listen_to_events(Some(Arc::new(move |_event: &str| {
            count.fetch_add(1, Ordering::SeqCst);
            if let Some(recorder) = weak.upgrade() {
                *seen.lock().unwrap() = recorder.get_event_logs();
                recorder.stop_listening_to_events();
            }
        })));
        recorder.on_event("first");
        recorder.on_event("second");
        assert_eq!(callback_count.load(Ordering::SeqCst), 1);
        assert_eq!(*logs_seen_in_callback.lock().unwrap(), vec!["first"]);
        assert_eq!(recorder.get_event_logs(), vec!["first", "second"]);
    }

    #[test]
    fn listen_to_events_from_callback() {
        let recorder = Arc::new(AXEventRecorder::new());
        let first_callback_events = Arc::new(StdMutex::new(Vec::<String>::new()));
        let second_callback_events = Arc::new(StdMutex::new(Vec::<String>::new()));
        let weak = Arc::downgrade(&recorder);
        let first = Arc::clone(&first_callback_events);
        let second = Arc::clone(&second_callback_events);
        recorder.listen_to_events(Some(Arc::new(move |event: &str| {
            first.lock().unwrap().push(event.to_string());
            if let Some(recorder) = weak.upgrade() {
                let second = Arc::clone(&second);
                recorder.listen_to_events(Some(Arc::new(move |next_event: &str| {
                    second.lock().unwrap().push(next_event.to_string());
                })));
            }
        })));
        recorder.on_event("first");
        recorder.on_event("second");
        assert_eq!(*first_callback_events.lock().unwrap(), vec!["first"]);
        assert_eq!(*second_callback_events.lock().unwrap(), vec!["second"]);
        assert_eq!(recorder.get_event_logs(), vec!["first", "second"]);
    }

    #[test]
    fn concurrent_on_event_and_callback_updates() {
        const THREAD_COUNT: usize = 4;
        const EVENTS_PER_THREAD: usize = 200;
        let recorder = Arc::new(AXEventRecorder::new());
        let callback_invocations = Arc::new(AtomicUsize::new(0));
        let threads: Vec<_> = (0..THREAD_COUNT)
            .map(|_| {
                let recorder = Arc::clone(&recorder);
                std::thread::spawn(move || {
                    for _ in 0..EVENTS_PER_THREAD {
                        recorder.on_event("event");
                    }
                })
            })
            .collect();
        for _ in 0..200 {
            let weak = Arc::downgrade(&recorder);
            let invocations = Arc::clone(&callback_invocations);
            recorder.listen_to_events(Some(Arc::new(move |_event: &str| {
                invocations.fetch_add(1, Ordering::Relaxed);
                if let Some(recorder) = weak.upgrade() {
                    recorder.stop_listening_to_events();
                }
            })));
            let snapshot = recorder.get_event_logs();
            assert!(snapshot.len() <= THREAD_COUNT * EVENTS_PER_THREAD);
            recorder.listen_to_events(Some(Arc::new(|_event: &str| {})));
            recorder.stop_listening_to_events();
        }
        for thread in threads {
            thread.join().unwrap();
        }
        assert_eq!(
            recorder.get_event_logs().len(),
            THREAD_COUNT * EVENTS_PER_THREAD
        );
    }
}
