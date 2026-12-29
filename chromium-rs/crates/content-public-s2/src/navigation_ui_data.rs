// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/public/browser/navigation_ui_data.h` and `.cc`: data that the
//! embedder attaches to a navigation.

use crate::navigation_handle::NavigationHandle;

/// `content::NavigationUIData`. The embedder subclasses it. Subclasses must be
/// able to be cloned, which is what [`CloneableNavigationUIDataPtr`] needs.
pub trait NavigationUIData {
    /// `Clone()`: a copy of this data. Pure virtual in C++.
    fn clone_ui_data(&self) -> Box<dyn NavigationUIData>;

    /// `MaybeCreateForRedispatchedNavigation()`: the data for a navigation
    /// that is dispatched again. The default is `nullptr`, which is `None`.
    fn maybe_create_for_redispatched_navigation(&self) -> Option<Box<dyn NavigationUIData>> {
        None
    }

    /// `PopulateFromNavigationHandle()`: the default does nothing.
    fn populate_from_navigation_handle(&mut self, _navigation_handle: &dyn NavigationHandle) {}
}

/// `content::CloneableNavigationUIDataPtr`: an optional, owned
/// `NavigationUIData` that can be cloned.
#[derive(Default)]
pub struct CloneableNavigationUIDataPtr {
    ptr: Option<Box<dyn NavigationUIData>>,
}

impl CloneableNavigationUIDataPtr {
    /// `CloneableNavigationUIDataPtr()`: an empty pointer.
    pub fn new() -> Self {
        Self { ptr: None }
    }

    /// `CloneableNavigationUIDataPtr(std::nullptr_t)`: an empty pointer.
    pub fn from_null() -> Self {
        Self { ptr: None }
    }

    /// `CloneableNavigationUIDataPtr(std::unique_ptr<NavigationUIData>)`.
    pub fn from_box(ptr: Option<Box<dyn NavigationUIData>>) -> Self {
        Self { ptr }
    }

    /// `get()`: the data, if there is any.
    pub fn get(&self) -> Option<&dyn NavigationUIData> {
        self.ptr.as_deref()
    }

    /// `get()` for mutation, which the C++ `operator->` also allows.
    pub fn get_mut(&mut self) -> Option<&mut (dyn NavigationUIData + 'static)> {
        self.ptr.as_deref_mut()
    }

    /// `operator==(const CloneableNavigationUIDataPtr&, std::nullptr_t)`: whether
    /// the pointer is empty.
    pub fn is_null(&self) -> bool {
        self.ptr.is_none()
    }

    /// `explicit operator bool()`: whether there is data.
    pub fn is_some(&self) -> bool {
        self.ptr.is_some()
    }

    /// `Clone()`: a copy of the data, or `None` when this pointer is empty.
    pub fn clone_data(&self) -> Option<Box<dyn NavigationUIData>> {
        self.ptr.as_ref().map(|data| data.clone_ui_data())
    }
}

impl Clone for CloneableNavigationUIDataPtr {
    /// The copy constructor: `ptr_(other.Clone())`.
    fn clone(&self) -> Self {
        Self {
            ptr: self.clone_data(),
        }
    }
}

impl From<Box<dyn NavigationUIData>> for CloneableNavigationUIDataPtr {
    fn from(ptr: Box<dyn NavigationUIData>) -> Self {
        Self { ptr: Some(ptr) }
    }
}
