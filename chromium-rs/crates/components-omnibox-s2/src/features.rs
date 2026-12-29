// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The feature list that this crate reads, per thread.
//!
//! C++ reads one global `base::FeatureList`. `chromium-base` passes the list
//! explicitly, so this module keeps the list of the current thread. It starts
//! with every feature in its default state, which is the state of a build
//! without any command-line or field-trial override. Tests change it with
//! [`ScopedFeatureList`]. Each thread has its own list, because tests run on
//! several threads.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::feature::{Feature, FeatureList};

thread_local! {
    static CURRENT: RefCell<Rc<FeatureList>> = RefCell::new(Rc::new(FeatureList::default()));
}

/// `base::FeatureList::GetInstance()` of this thread. The result is a snapshot:
/// a later change of the list does not change it.
pub fn current() -> Rc<FeatureList> {
    CURRENT.with(|current| current.borrow().clone())
}

/// Sets the list of this thread, and returns the list that it replaces.
fn replace(list: Rc<FeatureList>) -> Rc<FeatureList> {
    CURRENT.with(|current| std::mem::replace(&mut *current.borrow_mut(), list))
}

/// `base::test::ScopedFeatureList`: overrides for the features of this thread,
/// which end when the value is dropped. The list starts with every feature in
/// its default state.
pub struct ScopedFeatureList {
    previous: Rc<FeatureList>,
}

impl ScopedFeatureList {
    /// Starts an override scope with no overrides.
    pub fn new() -> Self {
        Self {
            previous: replace(Rc::new(FeatureList::default())),
        }
    }

    /// `InitAndEnableFeature`.
    pub fn enable(&self, feature: &Feature) {
        self.update(|list| list.set_enabled(feature, true));
    }

    /// `InitAndDisableFeature`.
    pub fn disable(&self, feature: &Feature) {
        self.update(|list| list.set_enabled(feature, false));
    }

    /// `InitAndEnableFeatureWithParameters`.
    pub fn enable_with_parameters(&self, feature: &Feature, params: &[(&str, &str)]) {
        self.update(|list| {
            list.set_enabled(feature, true);
            for (name, value) in params {
                list.set_param(feature, name, value);
            }
        });
    }

    /// `InitWithFeaturesAndParameters`: the features in `enabled` are enabled
    /// with their parameters, and those in `disabled` are disabled.
    pub fn init_with_features_and_parameters(
        &self,
        enabled: &[(&Feature, &[(&str, &str)])],
        disabled: &[&Feature],
    ) {
        for (feature, params) in enabled {
            self.enable_with_parameters(feature, params);
        }
        for feature in disabled {
            self.disable(feature);
        }
    }

    fn update(&self, change: impl FnOnce(&mut FeatureList)) {
        let mut list = (*current()).clone();
        change(&mut list);
        replace(Rc::new(list));
    }
}

impl Default for ScopedFeatureList {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for ScopedFeatureList {
    fn drop(&mut self) {
        replace(self.previous.clone());
    }
}
