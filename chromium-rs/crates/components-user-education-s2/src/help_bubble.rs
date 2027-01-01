// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/user_education/common/help_bubble/help_bubble.h` and
//! `.cc`.
//!
//! `HelpBubble` is the trait of the framework-specific bubbles. The data and
//! logic that the C++ base class keeps are in [`HelpBubbleBase`], which every
//! bubble holds. The `ui::SafeCastable` base of the C++ class is not part of
//! this trait: a bubble that needs casts implements `SafeCastable` itself.

use crate::once_callback_list::{CallbackListSubscription, OnceCallbackList};
use std::cell::RefCell;
use std::rc::{Rc, Weak};
use ui_base_s3::element_identifier::ElementContext;
use ui_gfx_s2::geometry::rect::Rect;

/// `HelpBubble::CloseReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseReason {
    ProgrammaticallyClosed,
    AnchorHidden,
    BubbleElementDestroyed,
    BubbleDestroyed,
}

/// `HelpBubble::ClosingCallback`: runs before the bubble is closed, with the
/// bubble and the reason.
pub type ClosingCallback = Box<dyn for<'a> FnOnce(&'a dyn HelpBubble, CloseReason)>;

/// `HelpBubble::ClosedCallback`: runs after the bubble is closed.
pub type ClosedCallback = Box<dyn FnOnce(CloseReason)>;

/// `HelpBubble::GetWeakPtr()`: reports whether the bubble still exists. The
/// bubble's owner holds the bubble, so this pointer only checks that it has not
/// been destroyed.
#[derive(Clone, Debug, Default)]
pub struct HelpBubbleWeakPtr(Weak<()>);

impl HelpBubbleWeakPtr {
    /// Whether the bubble that this pointer was taken from still exists.
    pub fn is_alive(&self) -> bool {
        self.0.strong_count() > 0
    }
}

/// `HelpBubble::ScopedNotifyOnClosed`: runs the closed callbacks when it is
/// dropped, with the reason that it was made with.
#[must_use]
pub struct ScopedNotifyOnClosed {
    reason: CloseReason,
    callbacks: Option<OnceCallbackList<CloseReason>>,
}

impl ScopedNotifyOnClosed {
    /// `ScopedNotifyOnClosed(const HelpBubble*, CloseReason,
    /// std::unique_ptr<ClosedCallbackList>)`. The bubble pointer is not kept,
    /// since the callbacks take only the reason.
    pub fn new(reason: CloseReason, callbacks: Option<OnceCallbackList<CloseReason>>) -> Self {
        Self { reason, callbacks }
    }

    /// `ScopedNotifyOnClosed::is_valid()`: whether there are callbacks to run.
    pub fn is_valid(&self) -> bool {
        self.callbacks.is_some()
    }
}

impl Default for ScopedNotifyOnClosed {
    /// The empty guard, which runs nothing.
    fn default() -> Self {
        Self::new(CloseReason::ProgrammaticallyClosed, None)
    }
}

impl Drop for ScopedNotifyOnClosed {
    fn drop(&mut self) {
        if let Some(callbacks) = self.callbacks.take() {
            callbacks.notify(self.reason);
        }
    }
}

/// The closing callbacks of a bubble. Each runs once, with the bubble.
#[derive(Default)]
struct ClosingCallbackList {
    next: std::cell::Cell<u64>,
    entries: Rc<RefCell<Vec<(u64, ClosingCallback)>>>,
}

impl ClosingCallbackList {
    fn add(&self, callback: ClosingCallback) -> CallbackListSubscription {
        let id = self.next.get();
        self.next.set(id + 1);
        self.entries.borrow_mut().push((id, callback));
        let entries = Rc::downgrade(&self.entries);
        CallbackListSubscription::new(Box::new(move || {
            if let Some(entries) = entries.upgrade() {
                let removed: Vec<(u64, ClosingCallback)> = {
                    let mut entries = entries.borrow_mut();
                    entries.extract_if(.., |entry| entry.0 == id).collect()
                };
                drop(removed);
            }
        }))
    }

    fn take_all(&self) -> Vec<ClosingCallback> {
        let taken: Vec<(u64, ClosingCallback)> = std::mem::take(&mut *self.entries.borrow_mut());
        taken.into_iter().map(|(_, callback)| callback).collect()
    }
}

/// The state that `HelpBubble` keeps for every bubble.
pub struct HelpBubbleBase {
    on_closing_callbacks: ClosingCallbackList,
    /// `None` once the bubble is closing: then `is_closed()` holds.
    on_closed_callbacks: Option<OnceCallbackList<CloseReason>>,
    liveness: Rc<()>,
}

impl Default for HelpBubbleBase {
    fn default() -> Self {
        Self {
            on_closing_callbacks: ClosingCallbackList::default(),
            on_closed_callbacks: Some(OnceCallbackList::new()),
            liveness: Rc::new(()),
        }
    }
}

impl Drop for HelpBubbleBase {
    /// The bubble must be closed before it is destroyed.
    ///
    /// # Panics
    ///
    /// Panics if the bubble is still open, as the C++ `CHECK` does.
    fn drop(&mut self) {
        assert!(
            self.on_closed_callbacks.is_none(),
            "a help bubble must be closed before it is destroyed"
        );
    }
}

/// `user_education::HelpBubble`: a bubble that points at an anchor element.
pub trait HelpBubble {
    /// The state of the base class.
    fn base(&self) -> &HelpBubbleBase;

    /// The state of the base class, for changes.
    fn base_mut(&mut self) -> &mut HelpBubbleBase;

    /// Moves focus into the bubble, or back, for accessibility. Returns
    /// whether the focus was moved.
    fn toggle_focus_for_accessibility(&mut self) -> bool;

    /// Closes the bubble for `close_reason`. Returns whether it was closed.
    fn close(&mut self, close_reason: CloseReason) -> bool;

    /// `HelpBubble::OnAnchorBoundsChanged()`. Does nothing by default.
    fn on_anchor_bounds_changed(&mut self) {}

    /// `HelpBubble::GetBoundsInScreen()`. The empty rectangle by default.
    fn get_bounds_in_screen(&self) -> Rect {
        Rect::default()
    }

    /// The context of the bubble's elements.
    fn get_context(&self) -> ElementContext;

    /// `HelpBubble::AddOnClosingCallback()`.
    ///
    /// # Panics
    ///
    /// Panics if the bubble is closed, as the C++ `NOTREACHED` does.
    fn add_on_closing_callback(&self, callback: ClosingCallback) -> CallbackListSubscription {
        assert!(self.is_open(), "callback added to a closed help bubble");
        self.base().on_closing_callbacks.add(callback)
    }

    /// `HelpBubble::AddOnClosedCallback()`.
    ///
    /// # Panics
    ///
    /// Panics if the bubble is closed, as the C++ `NOTREACHED` does.
    fn add_on_closed_callback(&self, callback: ClosedCallback) -> CallbackListSubscription {
        assert!(self.is_open(), "callback added to a closed help bubble");
        match self.base().on_closed_callbacks.as_ref() {
            Some(list) => list.add(callback),
            None => unreachable!("an open bubble has its closed callbacks"),
        }
    }

    /// `HelpBubble::is_open()`.
    fn is_open(&self) -> bool {
        !self.is_closed()
    }

    /// `HelpBubble::is_closed()`.
    fn is_closed(&self) -> bool {
        self.base().on_closed_callbacks.is_none()
    }

    /// `HelpBubble::GetWeakPtr()`.
    fn get_weak_ptr(&self) -> HelpBubbleWeakPtr {
        HelpBubbleWeakPtr(Rc::downgrade(&self.base().liveness))
    }

    /// `HelpBubble::BeginClose()`: runs the closing callbacks with the bubble,
    /// and returns the guard that runs the closed callbacks when it is dropped.
    fn begin_close(&mut self, reason: CloseReason) -> ScopedNotifyOnClosed
    where
        Self: Sized,
    {
        let on_closed = self.base_mut().on_closed_callbacks.take();
        let closing = self.base().on_closing_callbacks.take_all();
        for callback in closing {
            callback(self, reason);
        }
        ScopedNotifyOnClosed::new(reason, on_closed)
    }
}
