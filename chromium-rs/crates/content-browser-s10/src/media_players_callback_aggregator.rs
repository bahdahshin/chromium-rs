// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/media/session/media_players_callback_aggregator.{h,cc}`.
//!
//! The aggregator reports once whether any of the players meets the visibility
//! threshold. Each player gets a callback from [`MediaPlayersCallbackAggregator::create_visibility_callback`].
//! The first callback that reports a visible player runs the report with `true`.
//! When the last callback is gone, the report runs with `false` if it has not
//! run yet.

use std::cell::RefCell;
use std::rc::Rc;

/// `VisibilityChangedCB`: `base::OnceCallback<void(bool)>`.
pub type VisibilityChangedCb = Box<dyn FnOnce(bool)>;

/// `MediaPlayersCallbackAggregator`. It is always held by `Rc`, as the C++ class
/// is a `RefCountedThreadSafe`.
pub struct MediaPlayersCallbackAggregator {
    report_continuous_visibility_cb: RefCell<Option<VisibilityChangedCb>>,
}

impl MediaPlayersCallbackAggregator {
    /// The constructor. `report_continuous_visibility_cb` runs once, with the
    /// result.
    pub fn new(report_continuous_visibility_cb: VisibilityChangedCb) -> Rc<Self> {
        Rc::new(Self {
            report_continuous_visibility_cb: RefCell::new(Some(report_continuous_visibility_cb)),
        })
    }

    /// `CreateVisibilityCallback`. The callback holds a strong reference to the
    /// aggregator, so it lives until every callback has run.
    pub fn create_visibility_callback(self: &Rc<Self>) -> VisibilityChangedCb {
        let aggregator = Rc::clone(self);
        Box::new(move |meets_visibility_threshold| {
            aggregator.on_get_visibility(meets_visibility_threshold);
        })
    }

    /// `OnGetVisibility`.
    fn on_get_visibility(&self, meets_visibility_threshold: bool) {
        if !meets_visibility_threshold {
            return;
        }
        // Take the callback out before running it, so that no borrow is held.
        let cb = self.report_continuous_visibility_cb.borrow_mut().take();
        if let Some(cb) = cb {
            cb(true);
        }
    }
}

impl Drop for MediaPlayersCallbackAggregator {
    /// `~MediaPlayersCallbackAggregator`: reports `false` if nothing was
    /// reported yet.
    fn drop(&mut self) {
        let cb = self.report_continuous_visibility_cb.get_mut().take();
        if let Some(cb) = cb {
            cb(false);
        }
    }
}
