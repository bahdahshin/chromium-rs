// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/preferences/tracked/interceptable_pref_filter.h` and
//! `.cc`: a partial `PrefFilter` whose `FilterOnLoad` may be intercepted by
//! one `FilterOnLoadInterceptor`.
//!
//! The C++ binds the finalize callback to a weak pointer of the filter. Here
//! the filter lives in an `Rc<RefCell<F>>`, and [`filter_on_load_shared`] and
//! the wrapper [`SharedInterceptableFilter`] hold that pointer. A
//! `PrefFilter` can only be used through the wrapper, because the wrapper is
//! the one that owns the shared pointer.

use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use chromium_base::value::Dict;
use components_prefs_s1::pref_filter::{OnWriteCallbackPair, PostFilterOnLoadCallback, PrefFilter};
use components_services_s1::os_crypt_async::common::encryptor::Encryptor;

/// `InterceptablePrefFilter::FinalizeFilterOnLoadCallback`: hands back the
/// preferences that a [`FilterOnLoadInterceptor`] was given, and whether they
/// were changed.
pub type FinalizeFilterOnLoadCallback = Box<dyn FnOnce(Dict, bool)>;

/// `InterceptablePrefFilter::FilterOnLoadInterceptor`: takes the preferences
/// of the next `FilterOnLoad` and hands them back through the finalize
/// callback, possibly changed.
pub type FilterOnLoadInterceptor = Box<dyn FnOnce(FinalizeFilterOnLoadCallback, Dict)>;

/// The interceptor slot of an [`InterceptablePrefFilter`], the
/// `filter_on_load_interceptor_` member of the C++ class.
#[derive(Default)]
pub struct InterceptState {
    interceptor: Option<FilterOnLoadInterceptor>,
}

impl InterceptState {
    /// An empty slot.
    pub fn new() -> Self {
        Self::default()
    }

    /// `InterceptNextFilterOnLoad`: stores the interceptor for the next
    /// `FilterOnLoad`. The C++ checks, with a DCHECK, that no interceptor is
    /// stored yet.
    pub fn intercept_next_filter_on_load(&mut self, interceptor: FilterOnLoadInterceptor) {
        debug_assert!(self.interceptor.is_none());
        self.interceptor = Some(interceptor);
    }

    /// Takes the stored interceptor, which resets the slot.
    pub fn take_interceptor(&mut self) -> Option<FilterOnLoadInterceptor> {
        self.interceptor.take()
    }
}

/// `InterceptablePrefFilter`: a `PrefFilter` whose `FilterOnLoad` is
/// partly implemented here. Implementations override
/// [`InterceptablePrefFilter::finalize_filter_on_load`] and not `FilterOnLoad`.
///
/// The `PrefFilter` methods other than `FilterOnLoad` are methods of this
/// trait. Use the filter through [`SharedInterceptableFilter`], which
/// implements `PrefFilter` and does the interception.
pub trait InterceptablePrefFilter: 'static {
    /// The interceptor slot of this filter.
    fn intercept_state(&mut self) -> &mut InterceptState;

    /// `FinalizeFilterOnLoad`: does the extra filtering the implementation
    /// needs and hands `pref_store_contents` back through `post`.
    /// `prefs_altered` tells whether an interceptor changed them.
    fn finalize_filter_on_load(
        &mut self,
        post_filter_on_load_callback: PostFilterOnLoadCallback,
        pref_store_contents: Dict,
        prefs_altered: bool,
    );

    /// `OnEncryptorReceived`: the encryptor for the OS-encrypted hashes is
    /// available.
    fn on_encryptor_received(&mut self, encryptor: Arc<Encryptor>);

    /// `SetMigratedPaths`: sets the preference paths that were migrated
    /// during interception. Does nothing by default.
    fn set_migrated_paths(&mut self, migrated_paths: &[String]) {
        let _ = migrated_paths;
    }

    /// `InterceptNextFilterOnLoad`.
    fn intercept_next_filter_on_load(&mut self, interceptor: FilterOnLoadInterceptor) {
        self.intercept_state()
            .intercept_next_filter_on_load(interceptor);
    }

    /// `PrefFilter::FilterUpdate`.
    fn filter_update(&mut self, path: &str);

    /// `PrefFilter::FilterSerializeData`.
    fn filter_serialize_data(&mut self, pref_store_contents: &mut Dict) -> OnWriteCallbackPair;

    /// `PrefFilter::OnStoreDeletionFromDisk`. The C++ base class does nothing.
    fn on_store_deletion_from_disk(&mut self) {}

    /// `PrefFilter::SetPrefService`.
    fn set_pref_service(&mut self, pref_service: Option<&dyn Any>);

    /// The callbacks that `finalize_filter_on_load` left for after the filter
    /// is no longer borrowed. They run before the post callback, as the C++
    /// runs its testing callback before it hands back the contents. Empty by
    /// default.
    fn take_callbacks_after_finalize(&mut self) -> Vec<Box<dyn FnOnce()>> {
        Vec::new()
    }
}

/// `InterceptablePrefFilter::FilterOnLoad`, for a filter that is shared.
///
/// Without an interceptor, the contents go to `finalize_filter_on_load` with
/// `prefs_altered` false. With one, the interceptor gets the contents and a
/// finalize callback. The callback holds only a weak pointer to the filter.
/// If the filter is gone when it runs, the callback does nothing, and the
/// post callback is dropped unrun.
///
/// No borrow of the filter is held while the interceptor runs. The post
/// callback runs inside `finalize_filter_on_load`, so the filter is borrowed
/// while it runs, and the callback must not call into the filter.
pub fn filter_on_load_shared<F: InterceptablePrefFilter>(
    filter: &Rc<RefCell<F>>,
    post_filter_on_load_callback: PostFilterOnLoadCallback,
    pref_store_contents: Dict,
) {
    let interceptor = filter.borrow_mut().intercept_state().take_interceptor();
    match interceptor {
        None => {
            finalize_outside_borrow(
                filter,
                post_filter_on_load_callback,
                pref_store_contents,
                false,
            );
        }
        Some(interceptor) => {
            let weak = Rc::downgrade(filter);
            let finalize: FinalizeFilterOnLoadCallback = Box::new(move |prefs, prefs_altered| {
                if let Some(strong) = weak.upgrade() {
                    finalize_outside_borrow(
                        &strong,
                        post_filter_on_load_callback,
                        prefs,
                        prefs_altered,
                    );
                }
            });
            interceptor(finalize, pref_store_contents);
        }
    }
}

/// Runs `finalize_filter_on_load`, and then the post callback, which is the
/// last step of the C++ `FinalizeFilterOnLoad`. The post callback runs after
/// the `RefCell` borrow of the filter has ended, so it may call into the
/// filter.
///
/// The hand-back is normally synchronous, and it is then run after the borrow.
/// A hand-back that comes later is run where it is called.
fn finalize_outside_borrow<F: InterceptablePrefFilter>(
    filter: &Rc<RefCell<F>>,
    post_filter_on_load_callback: PostFilterOnLoadCallback,
    pref_store_contents: Dict,
    prefs_altered: bool,
) {
    let handoff = Rc::new(RefCell::new(Handoff {
        post: Some(post_filter_on_load_callback),
        result: None,
        in_finalize: true,
    }));
    let inner_handoff = Rc::clone(&handoff);
    let post: PostFilterOnLoadCallback = Box::new(move |prefs, altered| {
        let mut state = inner_handoff.borrow_mut();
        if state.in_finalize {
            state.result = Some((prefs, altered));
            return;
        }
        let post = state.post.take();
        drop(state);
        if let Some(post) = post {
            post(prefs, altered);
        }
    });
    filter
        .borrow_mut()
        .finalize_filter_on_load(post, pref_store_contents, prefs_altered);

    let after_finalize = filter.borrow_mut().take_callbacks_after_finalize();
    for callback in after_finalize {
        callback();
    }

    let (post, result) = {
        let mut state = handoff.borrow_mut();
        state.in_finalize = false;
        let result = state.result.take();
        let post = if result.is_some() {
            state.post.take()
        } else {
            None
        };
        (post, result)
    };
    if let (Some(post), Some((prefs, altered))) = (post, result) {
        post(prefs, altered);
    }
}

/// The state shared by [`finalize_outside_borrow`] and its hand-back.
struct Handoff {
    post: Option<PostFilterOnLoadCallback>,
    result: Option<(Dict, bool)>,
    in_finalize: bool,
}

/// An [`InterceptablePrefFilter`] that is shared, and which implements
/// `PrefFilter` so that it can be stored in a `PrefStore`.
pub struct SharedInterceptableFilter<F: InterceptablePrefFilter>(pub Rc<RefCell<F>>);

impl<F: InterceptablePrefFilter> PrefFilter for SharedInterceptableFilter<F> {
    fn filter_on_load(
        &mut self,
        post_filter_on_load_callback: PostFilterOnLoadCallback,
        pref_store_contents: Dict,
    ) {
        filter_on_load_shared(&self.0, post_filter_on_load_callback, pref_store_contents);
    }

    fn filter_update(&mut self, path: &str) {
        self.0.borrow_mut().filter_update(path);
    }

    fn filter_serialize_data(&mut self, pref_store_contents: &mut Dict) -> OnWriteCallbackPair {
        self.0
            .borrow_mut()
            .filter_serialize_data(pref_store_contents)
    }

    fn on_store_deletion_from_disk(&mut self) {
        self.0.borrow_mut().on_store_deletion_from_disk();
    }

    fn set_pref_service(&mut self, pref_service: Option<&dyn Any>) {
        self.0.borrow_mut().set_pref_service(pref_service);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `TestInterceptablePrefFilter`: passes the contents on unchanged.
    #[derive(Default)]
    struct TestInterceptablePrefFilter {
        state: InterceptState,
    }

    impl InterceptablePrefFilter for TestInterceptablePrefFilter {
        fn intercept_state(&mut self) -> &mut InterceptState {
            &mut self.state
        }

        fn finalize_filter_on_load(
            &mut self,
            post_filter_on_load_callback: PostFilterOnLoadCallback,
            pref_store_contents: Dict,
            prefs_altered: bool,
        ) {
            post_filter_on_load_callback(pref_store_contents, prefs_altered);
        }

        fn on_encryptor_received(&mut self, _encryptor: Arc<Encryptor>) {}

        fn filter_update(&mut self, _path: &str) {}

        fn filter_serialize_data(
            &mut self,
            _pref_store_contents: &mut Dict,
        ) -> OnWriteCallbackPair {
            (None, None)
        }

        fn set_pref_service(&mut self, _pref_service: Option<&dyn Any>) {}
    }

    /// `NoOpIntercept`: hands the preferences back unchanged.
    fn no_op_intercept(finalize_filter_on_load: FinalizeFilterOnLoadCallback, prefs: Dict) {
        finalize_filter_on_load(prefs, false);
    }

    #[test]
    fn callback_deletes() {
        // `owner` stands for the C++ unique_ptr. The post callback resets it,
        // as the C++ callback resets its unique_ptr. The call holds its own
        // reference, which ends when the test drops it, so the filter is
        // freed after FilterOnLoad returns.
        let filter = Rc::new(RefCell::new(TestInterceptablePrefFilter::default()));
        let weak = Rc::downgrade(&filter);
        let owner: Rc<RefCell<Option<Rc<RefCell<TestInterceptablePrefFilter>>>>> =
            Rc::new(RefCell::new(Some(filter)));

        let call_filter = owner.borrow().clone().expect("filter must be present");
        call_filter
            .borrow_mut()
            .intercept_next_filter_on_load(Box::new(no_op_intercept));

        let delete_owner = Rc::clone(&owner);
        let post: PostFilterOnLoadCallback = Box::new(move |_prefs, _altered| {
            delete_owner.borrow_mut().take();
        });
        filter_on_load_shared(&call_filter, post, Dict::new());
        assert!(owner.borrow().is_none());
        drop(call_filter);
        assert!(weak.upgrade().is_none());
    }
}

#[cfg(test)]
mod reentrancy_tests {
    use super::*;

    /// A filter that records how many times its finalize step ran.
    #[derive(Default)]
    struct CountingFilter {
        state: InterceptState,
        finalized: usize,
    }

    impl InterceptablePrefFilter for CountingFilter {
        fn intercept_state(&mut self) -> &mut InterceptState {
            &mut self.state
        }

        fn finalize_filter_on_load(
            &mut self,
            post_filter_on_load_callback: PostFilterOnLoadCallback,
            pref_store_contents: Dict,
            prefs_altered: bool,
        ) {
            self.finalized += 1;
            post_filter_on_load_callback(pref_store_contents, prefs_altered);
        }

        fn on_encryptor_received(&mut self, _encryptor: Arc<Encryptor>) {}
        fn filter_update(&mut self, _path: &str) {}
        fn filter_serialize_data(
            &mut self,
            _pref_store_contents: &mut Dict,
        ) -> OnWriteCallbackPair {
            (None, None)
        }
        fn set_pref_service(&mut self, _pref_service: Option<&dyn Any>) {}
    }

    #[test]
    fn post_callback_may_call_back_into_the_filter() {
        let filter = Rc::new(RefCell::new(CountingFilter::default()));
        let inner = Rc::clone(&filter);
        // The post callback borrows the filter. This panics if it runs inside the
        // borrow that finalize_filter_on_load holds.
        let post: PostFilterOnLoadCallback = Box::new(move |_prefs, _altered| {
            inner.borrow_mut().finalized += 10;
        });
        filter_on_load_shared(&filter, post, Dict::new());
        assert_eq!(filter.borrow().finalized, 11);
    }
}
