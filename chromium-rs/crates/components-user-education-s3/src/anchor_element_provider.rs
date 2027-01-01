// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/user_education/common/anchor_element_provider.h` and
//! `anchor_element_provider.cc`.
//!
//! An [`AnchorElementProvider`] finds the element that a promo is anchored to.
//! [`AnchorElementProviderCommon`] finds it by its element identifier in the
//! element tracker.
//!
//! ## Differences from the C++
//!
//! - `AnchorElementFilter` is an optional shared closure. `None` is the null
//!   callback of the C++.
//! - `GetAnchorElement` takes the element tracker from
//!   `ElementTracker::get_element_tracker()`.
//! - The moves of the C++ are moves of Rust values.

use std::rc::Rc;

use ui_base_s3::element_identifier::{ElementContext, ElementIdentifier};
use ui_base_s3::element_tracker::{ElementList, ElementTracker, TrackedElement};

/// `AnchorElementFilter`: chooses the anchor element among the matching
/// elements. `None` means that the first matching element is used.
pub type AnchorElementFilter = Option<Rc<dyn Fn(&ElementList) -> Option<Rc<dyn TrackedElement>>>>;

/// `user_education::AnchorElementProvider`: finds the target element of a promo.
pub trait AnchorElementProvider {
    /// Returns the target element, using `default_context`. For rotating promos,
    /// `index` is given.
    fn get_anchor_element(
        &self,
        default_context: ElementContext,
        default_filter: AnchorElementFilter,
        index: Option<i32>,
    ) -> Option<Rc<dyn TrackedElement>>;

    /// Gets the next valid index for a rotating promo.
    fn get_next_valid_index(&self, starting_index: i32) -> i32;
}

/// `AnchorElementProviderCommon`: finds the anchor by element identifier.
#[derive(Default)]
pub struct AnchorElementProviderCommon {
    // The element identifier of the anchor element. Null by default.
    anchor_element_id: ElementIdentifier,
    // Whether the anchor may be searched for in any context.
    in_any_context: bool,
    // The filter to use if there is more than one matching element, or more
    // processing is needed. By default the first matching element is used.
    anchor_element_filter: AnchorElementFilter,
}

impl AnchorElementProviderCommon {
    /// `AnchorElementProviderCommon()`: a provider with no identifier. It cannot
    /// find an element.
    pub fn new() -> Self {
        Self::default()
    }

    /// `AnchorElementProviderCommon(anchor_element_id)`.
    pub fn with_anchor_element_id(anchor_element_id: ElementIdentifier) -> Self {
        Self {
            anchor_element_id,
            ..Self::default()
        }
    }

    /// `anchor_element_id()`.
    pub fn anchor_element_id(&self) -> ElementIdentifier {
        self.anchor_element_id
    }

    /// `in_any_context()`.
    pub fn in_any_context(&self) -> bool {
        self.in_any_context
    }

    /// `anchor_element_filter()`.
    pub fn anchor_element_filter(&self) -> &AnchorElementFilter {
        &self.anchor_element_filter
    }

    /// `set_in_any_context(in_any_context)`.
    pub fn set_in_any_context(&mut self, in_any_context: bool) {
        self.in_any_context = in_any_context;
    }

    /// `set_anchor_element_filter(anchor_element_filter)`.
    pub fn set_anchor_element_filter(&mut self, anchor_element_filter: AnchorElementFilter) {
        self.anchor_element_filter = anchor_element_filter;
    }
}

impl AnchorElementProvider for AnchorElementProviderCommon {
    /// `GetAnchorElement`.
    ///
    /// # Panics
    ///
    /// Panics if the provider has no identifier, or if `index` is given. These
    /// are the C++ `CHECK`s.
    fn get_anchor_element(
        &self,
        default_context: ElementContext,
        default_filter: AnchorElementFilter,
        index: Option<i32>,
    ) -> Option<Rc<dyn TrackedElement>> {
        assert!(
            self.anchor_element_id.is_set(),
            "Cannot call GetAnchorElement on default-constructed object."
        );
        assert!(
            index.is_none(),
            "Cannot specify an index for a default anchor element provider."
        );
        let filter = self.anchor_element_filter.clone().or(default_filter);
        let element_tracker = ElementTracker::get_element_tracker();
        match filter {
            Some(filter) => {
                let elements = if self.in_any_context {
                    element_tracker.get_all_matching_elements_in_any_context(self.anchor_element_id)
                } else {
                    element_tracker
                        .get_all_matching_elements(self.anchor_element_id, default_context)
                };
                filter(&elements)
            }
            None if self.in_any_context => {
                element_tracker.get_element_in_any_context(self.anchor_element_id)
            }
            None => {
                element_tracker.get_first_matching_element(self.anchor_element_id, default_context)
            }
        }
    }

    /// `GetNextValidIndex`: a default anchor provider never has an index.
    ///
    /// # Panics
    ///
    /// Always panics, as the C++ `NOTREACHED()` does.
    fn get_next_valid_index(&self, _starting_index: i32) -> i32 {
        panic!("Should never call on default anchor element provider.");
    }
}

#[cfg(test)]
#[path = "anchor_element_provider_unittest.rs"]
mod unittest;
