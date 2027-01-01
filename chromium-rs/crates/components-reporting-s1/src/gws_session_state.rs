// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/page_load_metrics/google/browser/gws_session_state.h`
//! and `.cc`.
//!
//! The state is stored in the browser context as user data, and it records
//! its page load count into the histograms when it is dropped.
//!
//! Differences from the C++:
//! - `base::SupportsUserData` is the trait [`SupportsUserData`] of this module,
//!   and the state is an `Rc`, which the user data and the caller share.
//! - The setters take `&self`, and the flags are `Cell`s.
//! - `page_load_count_` is a `ClampedNumeric<size_t>`, so it saturates.

use std::any::{Any, TypeId};
use std::cell::Cell;
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use content_public_s2::browser_context::BrowserContext;

/// `base::SupportsUserData`: an object that holds data by key. The key of
/// [`GWSSessionState`] is the `TypeId` of that type.
pub trait SupportsUserData {
    /// Stores `data` under `key`, replacing any data there.
    fn set_user_data(&mut self, key: TypeId, data: Box<dyn Any>);

    /// Returns the data stored under `key`, if any.
    fn get_user_data(&self, key: TypeId) -> Option<&dyn Any>;
}

/// `page_load_metrics::GWSSessionState`: the state of a Google Search session
/// in a browser context.
pub struct GWSSessionState {
    histograms: Histograms,
    is_off_the_record: bool,
    signed_in: Cell<bool>,
    prewarmed: Cell<bool>,
    page_load_count: Cell<usize>,
}

impl GWSSessionState {
    /// Returns the state of `browser_context`, and creates it if there is none.
    pub fn get_or_create_for_browser_context<B>(
        browser_context: &mut B,
        histograms: &Histograms,
    ) -> Rc<GWSSessionState>
    where
        B: BrowserContext + SupportsUserData,
    {
        let key = TypeId::of::<GWSSessionState>();
        if let Some(existing) = browser_context
            .get_user_data(key)
            .and_then(|data| data.downcast_ref::<Rc<GWSSessionState>>())
        {
            return Rc::clone(existing);
        }
        let session_state = Rc::new(GWSSessionState::new(
            browser_context.is_off_the_record(),
            histograms.clone(),
        ));
        browser_context.set_user_data(key, Box::new(Rc::clone(&session_state)));
        session_state
    }

    /// Creates the state of a session, which is off the record or not.
    pub fn new(is_off_the_record: bool, histograms: Histograms) -> Self {
        Self {
            histograms,
            is_off_the_record,
            signed_in: Cell::new(false),
            prewarmed: Cell::new(false),
            page_load_count: Cell::new(0),
        }
    }

    /// Marks the session as signed in.
    pub fn set_signed_in(&self) {
        self.signed_in.set(true);
    }

    /// Marks the session as prewarmed.
    pub fn set_prewarmed(&self) {
        self.prewarmed.set(true);
    }

    /// Returns true if the session is signed in.
    pub fn is_signed_in(&self) -> bool {
        self.signed_in.get()
    }

    /// Returns true if the session is prewarmed.
    pub fn is_prewarmed(&self) -> bool {
        self.prewarmed.get()
    }

    /// Counts one more page load, saturating at the maximum.
    pub fn increase_page_load_count(&self) {
        self.page_load_count
            .set(self.page_load_count.get().saturating_add(1));
    }
}

impl Drop for GWSSessionState {
    fn drop(&mut self) {
        // `saturated_cast<int>` of the count.
        let page_load_count = i64::try_from(self.page_load_count.get())
            .unwrap_or(i64::MAX)
            .min(i64::from(i32::MAX));
        self.histograms.record(
            "PageLoad.Clients.GoogleSearch.GWSSession.PageLoadCount",
            page_load_count,
        );
        let suffix = if self.is_off_the_record {
            "OffTheRecord"
        } else {
            "Regular"
        };
        self.histograms.record(
            &format!("PageLoad.Clients.GoogleSearch.GWSSession.PageLoadCount.{suffix}"),
            page_load_count,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_and_flags() {
        let state = GWSSessionState::new(false, Histograms::default());
        assert!(!state.is_signed_in());
        assert!(!state.is_prewarmed());
        state.set_signed_in();
        state.set_prewarmed();
        state.increase_page_load_count();
        assert!(state.is_signed_in());
        assert!(state.is_prewarmed());
        assert_eq!(state.page_load_count.get(), 1);
    }

    #[test]
    fn page_load_count_saturates() {
        let state = GWSSessionState::new(false, Histograms::default());
        state.page_load_count.set(usize::MAX);
        state.increase_page_load_count();
        assert_eq!(state.page_load_count.get(), usize::MAX);
    }
}
