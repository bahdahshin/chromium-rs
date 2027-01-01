// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/browser_window/public/browser_collection.h`.
//!
//! The header has no `.cc` in the source tree. The pure virtual methods and the
//! `observers()` accessor are the trait [`BrowserCollection`]. The non-virtual
//! methods (`ForEach`, `GetLastActiveBrowser`, `FindBrowserWith*`, `AddObserver`,
//! `RemoveObserver`) have no implementation in the tree, so they are not ported.

/// `BrowserCollection::Order`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    /// The order of creation.
    Creation,
    /// The order of activation.
    Activation,
}

/// `BrowserCollection`: the pure virtual methods.
pub trait BrowserCollection {
    /// `BrowserWindowInterface`.
    type Browser;
    /// The observer list of the collection, which the implementing type keeps.
    /// It is `base::ObserverList<BrowserCollectionObserver>` in C++.
    type Observers;

    /// `observers()`: the protected accessor of the observer list.
    fn observers(&self) -> &Self::Observers;

    /// `IsEmpty()`.
    fn is_empty(&self) -> bool;

    /// `GetSize()`.
    fn get_size(&self) -> usize;

    /// `GetBrowsers()`: the browsers in `order`.
    fn get_browsers(&self, order: Order) -> Vec<Self::Browser>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn order_variants_differ() {
        assert_ne!(Order::Creation, Order::Activation);
    }
}
