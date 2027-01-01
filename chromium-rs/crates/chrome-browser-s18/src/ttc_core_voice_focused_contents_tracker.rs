// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ttc/core/voice_focused_contents_tracker.h` and
//! `voice_focused_contents_tracker.cc`.
//!
//! The base class of the C++ tracker is [`VoiceFocusedContentsTracker`]. It
//! holds the observers, posts the first notification, and notifies the
//! observers when the active contents change. The platform part is the trait
//! [`ActiveTabSource`] (`GetActiveWebContents` and `GetActiveBrowserWindow` of
//! the C++ subclasses). The C++ `Create()` picks the desktop or Android
//! subclass, so it is not here: see the crate documentation.
//!
//! Differences from the C++:
//!
//! - The C++ posts the first notification to the current sequence. Here the
//!   caller gives the [`TaskQueue`] to use.
//! - `base::WeakPtrFactory::InvalidateWeakPtrs()` is a generation counter. The
//!   posted first notification carries the generation it was posted with, and
//!   does nothing when the counter has changed.
//! - Observers are held weakly, as `chromium_base::observers::ObserverList`
//!   holds them.

use std::cell::Cell;
use std::rc::{Rc, Weak};

use chromium_base::observers::ObserverList;
use chromium_base::task::TaskQueue;

/// `VoiceFocusedContentsTracker::Observer`. The method has an empty default, as
/// in the C++ class. `web_contents` is `None` when there is no active tab.
pub trait VoiceFocusedContentsObserver<W: ?Sized> {
    /// Called asynchronously after construction with the initial active
    /// contents, and whenever the active contents change later.
    fn on_voice_focused_contents_changed(&self, _web_contents: Option<&W>) {}
}

/// The platform part of `VoiceFocusedContentsTracker`: `GetActiveWebContents`
/// and `GetActiveBrowserWindow`, which the desktop and Android subclasses
/// implement.
pub trait ActiveTabSource {
    /// `content::WebContents`.
    type WebContents: ?Sized;
    /// `BrowserWindowInterface`.
    type BrowserWindow: ?Sized;

    /// The contents of the active tab across the profile's browser windows, or
    /// `None` when there is no active tab.
    fn get_active_web_contents(&self) -> Option<Rc<Self::WebContents>>;

    /// The browser window that the tracker is bound to, or `None` when the
    /// profile has no browser window.
    fn get_active_browser_window(&self) -> Option<Rc<Self::BrowserWindow>>;
}

/// `ttc::VoiceFocusedContentsTracker`: tracks the active contents and notifies
/// observers when they change. `S` is the platform part.
pub struct VoiceFocusedContentsTracker<S: ActiveTabSource> {
    source: S,
    /// `observers_`.
    observers: ObserverList<dyn VoiceFocusedContentsObserver<S::WebContents>>,
    /// Counts the `InvalidateWeakPtrs()` calls. The first notification checks
    /// it.
    generation: Cell<u64>,
}

impl<S: ActiveTabSource + 'static> VoiceFocusedContentsTracker<S> {
    /// The base constructor. It posts the first notification to `queue`, so
    /// that observers get the initial contents asynchronously.
    pub fn new(source: S, queue: &TaskQueue) -> Rc<Self> {
        Rc::new_cyclic(|weak: &Weak<Self>| {
            let weak = weak.clone();
            // The posted task holds only a `Weak`, as the C++ `WeakPtr`.
            let _ = queue.post(move || {
                if let Some(tracker) = weak.upgrade() {
                    tracker.notify_if_current(0);
                }
            });
            Self {
                source,
                observers: ObserverList::default(),
                generation: Cell::new(0),
            }
        })
    }

    /// `AddObserver(Observer*)`.
    pub fn add_observer(&self, observer: &Rc<dyn VoiceFocusedContentsObserver<S::WebContents>>) {
        self.observers.add(observer);
    }

    /// `RemoveObserver(Observer*)`.
    pub fn remove_observer(&self, observer: &Rc<dyn VoiceFocusedContentsObserver<S::WebContents>>) {
        self.observers.remove(observer);
    }

    /// `GetActiveWebContents()`: the contents of the active tab, or `None`.
    pub fn get_active_web_contents(&self) -> Option<Rc<S::WebContents>> {
        self.source.get_active_web_contents()
    }

    /// `GetActiveBrowserWindow()`: the browser window the tracker is bound to,
    /// or `None`.
    pub fn get_active_browser_window(&self) -> Option<Rc<S::BrowserWindow>> {
        self.source.get_active_browser_window()
    }

    /// `NotifyVoiceFocusedContentsChanged()`. Does nothing without observers.
    /// Otherwise it cancels a first notification that is still pending, and
    /// calls every observer with the active contents.
    pub fn notify_voice_focused_contents_changed(&self) {
        if self.observers.is_empty() {
            return;
        }
        self.generation.set(self.generation.get().wrapping_add(1));
        let web_contents = self.get_active_web_contents();
        self.observers
            .notify(|observer| observer.on_voice_focused_contents_changed(web_contents.as_deref()));
    }

    /// Runs the notification that was posted with `expected`, unless it was
    /// invalidated since.
    fn notify_if_current(&self, expected: u64) {
        if self.generation.get() == expected {
            self.notify_voice_focused_contents_changed();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// A fake active tab: its contents can be changed by the test.
    struct FakeSource {
        active: Rc<RefCell<Option<Rc<u32>>>>,
    }

    impl ActiveTabSource for FakeSource {
        type WebContents = u32;
        type BrowserWindow = ();

        fn get_active_web_contents(&self) -> Option<Rc<u32>> {
            self.active.borrow().clone()
        }

        fn get_active_browser_window(&self) -> Option<Rc<()>> {
            None
        }
    }

    /// Records every notification it gets.
    #[derive(Default)]
    struct Recorder {
        calls: RefCell<Vec<Option<u32>>>,
    }

    impl VoiceFocusedContentsObserver<u32> for Recorder {
        fn on_voice_focused_contents_changed(&self, web_contents: Option<&u32>) {
            self.calls.borrow_mut().push(web_contents.copied());
        }
    }

    type ActiveTab = Rc<RefCell<Option<Rc<u32>>>>;
    type Tracker = Rc<VoiceFocusedContentsTracker<FakeSource>>;

    fn setup(initial: Option<u32>) -> (TaskQueue, ActiveTab, Tracker) {
        let queue = TaskQueue::default();
        let active = Rc::new(RefCell::new(initial.map(Rc::new)));
        let tracker = VoiceFocusedContentsTracker::new(
            FakeSource {
                active: Rc::clone(&active),
            },
            &queue,
        );
        (queue, active, tracker)
    }

    #[test]
    fn observer_gets_the_initial_contents_asynchronously() {
        let (queue, _active, tracker) = setup(Some(7));
        let recorder = Rc::new(Recorder::default());
        let observer: Rc<dyn VoiceFocusedContentsObserver<u32>> = recorder.clone();
        tracker.add_observer(&observer);
        // Nothing is delivered before the queue runs.
        assert!(recorder.calls.borrow().is_empty());
        queue.run_until_idle();
        assert_eq!(*recorder.calls.borrow(), vec![Some(7)]);
    }

    #[test]
    fn initial_notification_without_observers_does_nothing() {
        let (queue, _active, tracker) = setup(Some(7));
        queue.run_until_idle();
        // The notification ran with no observers, so it did not invalidate
        // anything: a later observer still gets the contents when the change
        // is notified.
        let recorder = Rc::new(Recorder::default());
        let observer: Rc<dyn VoiceFocusedContentsObserver<u32>> = recorder.clone();
        tracker.add_observer(&observer);
        tracker.notify_voice_focused_contents_changed();
        assert_eq!(*recorder.calls.borrow(), vec![Some(7)]);
    }

    #[test]
    fn a_change_cancels_the_pending_initial_notification() {
        let (queue, active, tracker) = setup(Some(7));
        let recorder = Rc::new(Recorder::default());
        let observer: Rc<dyn VoiceFocusedContentsObserver<u32>> = recorder.clone();
        tracker.add_observer(&observer);
        *active.borrow_mut() = Some(Rc::new(9));
        tracker.notify_voice_focused_contents_changed();
        queue.run_until_idle();
        // Only the change is delivered: the posted first notification was
        // invalidated, as the C++ InvalidateWeakPtrs() does.
        assert_eq!(*recorder.calls.borrow(), vec![Some(9)]);
    }

    #[test]
    fn no_active_tab_is_reported_as_none() {
        let (queue, _active, tracker) = setup(None);
        let recorder = Rc::new(Recorder::default());
        let observer: Rc<dyn VoiceFocusedContentsObserver<u32>> = recorder.clone();
        tracker.add_observer(&observer);
        queue.run_until_idle();
        assert_eq!(*recorder.calls.borrow(), vec![None]);
    }

    #[test]
    fn removed_observer_gets_nothing() {
        let (queue, _active, tracker) = setup(Some(7));
        let recorder = Rc::new(Recorder::default());
        let observer: Rc<dyn VoiceFocusedContentsObserver<u32>> = recorder.clone();
        tracker.add_observer(&observer);
        tracker.remove_observer(&observer);
        queue.run_until_idle();
        tracker.notify_voice_focused_contents_changed();
        assert!(recorder.calls.borrow().is_empty());
    }
}
