// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/accessibility/screen_ai/screen_ai_library_provider.h`
//! and `.cc`.
//!
//! The provider is an interface. The getter that returns it for a browser
//! context is kept per thread, as a thread-local, and is set once with
//! [`set_library_provider_getter`].

use std::any::Any;
use std::cell::Cell;
use std::path::PathBuf;

use content_public_s3::base_stand_ins::CallbackListSubscription;

/// The library of Screen AI, as the C++ `screen_ai::ScreenAILibraryProvider`.
pub trait ScreenAiLibraryProvider {
    /// Returns the path of the library binary.
    fn get_binary_path(&self) -> PathBuf;

    /// Records that the library was used.
    fn record_usage(&self);

    /// Calls `callback` with true when the library is available, or with false
    /// if it is not. The subscription keeps the callback in the list while it
    /// lives.
    fn ensure_library_available(&self, callback: Box<dyn FnOnce(bool)>)
        -> CallbackListSubscription;
}

/// Returns the provider for a browser context, or `None` if there is none.
///
/// The context is passed as `&dyn Any`. The C++ `content::BrowserContext` has
/// associated types that a function pointer cannot name, and a getter only
/// passes the context on.
pub type LibraryProviderGetter = for<'a> fn(&'a dyn Any) -> Option<&'a dyn ScreenAiLibraryProvider>;

thread_local! {
    static LIBRARY_PROVIDER_GETTER: Cell<Option<LibraryProviderGetter>> = const { Cell::new(None) };
}

/// Returns the provider for `context`.
///
/// # Panics
///
/// Panics if [`set_library_provider_getter`] has not been called on this
/// thread.
pub fn get_library_provider_for_browser_context(
    context: &dyn Any,
) -> Option<&dyn ScreenAiLibraryProvider> {
    let getter = LIBRARY_PROVIDER_GETTER.with(Cell::get);
    let Some(getter) = getter else {
        panic!("set_library_provider_getter() was not called.");
    };
    getter(context)
}

/// Sets the getter. Setting the same getter again does nothing.
///
/// # Panics
///
/// Panics if another getter is already set.
pub fn set_library_provider_getter(getter: LibraryProviderGetter) {
    LIBRARY_PROVIDER_GETTER.with(|current| match current.get() {
        Some(existing) => assert!(
            std::ptr::fn_addr_eq(existing, getter),
            "a different library provider getter is already set"
        ),
        None => current.set(Some(getter)),
    });
}

/// Sets a getter for the lifetime of this value, and restores the previous one
/// when it is dropped. For tests only.
pub struct ScopedLibraryProviderGetterForTesting {
    getter: LibraryProviderGetter,
    previous_getter: Option<LibraryProviderGetter>,
}

impl ScopedLibraryProviderGetterForTesting {
    /// Sets `getter`. `is_test` is the C++ `CHECK_IS_TEST()`: it must be true.
    ///
    /// # Panics
    ///
    /// Panics if `is_test` is false.
    pub fn new(getter: LibraryProviderGetter, is_test: bool) -> Self {
        assert!(
            is_test,
            "ScopedLibraryProviderGetterForTesting is for tests only"
        );
        let previous_getter = LIBRARY_PROVIDER_GETTER.with(|current| {
            let previous = current.get();
            current.set(Some(getter));
            previous
        });
        Self {
            getter,
            previous_getter,
        }
    }
}

impl Drop for ScopedLibraryProviderGetterForTesting {
    fn drop(&mut self) {
        LIBRARY_PROVIDER_GETTER.with(|current| {
            let is_current = current
                .get()
                .is_some_and(|set| std::ptr::fn_addr_eq(set, self.getter));
            assert!(is_current, "the scoped getter is not the current getter");
            current.set(self.previous_getter);
        });
    }
}

#[cfg(test)]
mod tests {
    use std::panic::{catch_unwind, AssertUnwindSafe};

    use super::*;

    fn get_no_library_provider(_context: &dyn Any) -> Option<&dyn ScreenAiLibraryProvider> {
        None
    }

    fn get_other_library_provider(_context: &dyn Any) -> Option<&dyn ScreenAiLibraryProvider> {
        unreachable!("the other getter is never called")
    }

    #[test]
    fn same_getter_can_be_set_again() {
        let _getter = ScopedLibraryProviderGetterForTesting::new(get_no_library_provider, true);
        set_library_provider_getter(get_no_library_provider);
    }

    #[test]
    fn another_getter_cannot_replace_the_getter() {
        let _getter = ScopedLibraryProviderGetterForTesting::new(get_no_library_provider, true);
        let result = catch_unwind(|| set_library_provider_getter(get_other_library_provider));
        assert!(result.is_err());
    }

    #[test]
    fn scoped_getters_are_destroyed_in_reverse_order() {
        let first = ScopedLibraryProviderGetterForTesting::new(get_no_library_provider, true);
        let second = ScopedLibraryProviderGetterForTesting::new(get_other_library_provider, true);
        let result = catch_unwind(AssertUnwindSafe(move || drop(first)));
        assert!(result.is_err());
        drop(second);
    }
}
