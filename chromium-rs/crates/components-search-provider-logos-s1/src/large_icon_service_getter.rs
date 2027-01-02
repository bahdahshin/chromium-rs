// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/favicon/content/large_icon_service_getter.h` and `.cc`: the
//! getter of the `LargeIconService` for a browser context.
//!
//! The C++ keeps one process-wide getter. The browser context and the service
//! types are not in one crate, so [`LargeIconServiceGetterCell`] holds a getter
//! for the types `C` (browser context) and `S` (service) that the owner picks.

use std::rc::Rc;

/// `favicon::LargeIconServiceGetter`: returns the service for a browser
/// context, or `None`.
pub type LargeIconServiceGetter<C, S> = Rc<dyn Fn(&C) -> Option<Rc<S>>>;

/// The slot where the C++ keeps its `GetGetter()` value.
pub struct LargeIconServiceGetterCell<C: ?Sized, S: ?Sized> {
    getter: Option<LargeIconServiceGetter<C, S>>,
}

impl<C: ?Sized, S: ?Sized> Default for LargeIconServiceGetterCell<C, S> {
    fn default() -> Self {
        LargeIconServiceGetterCell { getter: None }
    }
}

impl<C: ?Sized, S: ?Sized> LargeIconServiceGetterCell<C, S> {
    /// `favicon::SetLargeIconServiceGetter`. `None` resets the getter, as
    /// assigning a null callback does.
    pub fn set(&mut self, getter: Option<LargeIconServiceGetter<C, S>>) {
        self.getter = getter;
    }

    /// `favicon::GetLargeIconService`.
    ///
    /// # Panics
    ///
    /// Panics if no getter is set: the C++ runs a null callback, which fails
    /// its check.
    pub fn get_large_icon_service(&self, context: &C) -> Option<Rc<S>> {
        let getter = self
            .getter
            .as_ref()
            .expect("no LargeIconServiceGetter is set");
        getter(context)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Context(u32);
    struct Service(u32);

    #[test]
    fn get_uses_the_set_getter() {
        let mut cell = LargeIconServiceGetterCell::<Context, Service>::default();
        cell.set(Some(Rc::new(|context: &Context| {
            (context.0 == 1).then(|| Rc::new(Service(10)))
        })));
        let service = cell.get_large_icon_service(&Context(1));
        assert_eq!(service.map(|s| s.0), Some(10));
        assert!(cell.get_large_icon_service(&Context(2)).is_none());
    }

    #[test]
    #[should_panic(expected = "no LargeIconServiceGetter is set")]
    fn get_without_getter_panics() {
        let cell = LargeIconServiceGetterCell::<Context, Service>::default();
        let _ = cell.get_large_icon_service(&Context(1));
    }
}
