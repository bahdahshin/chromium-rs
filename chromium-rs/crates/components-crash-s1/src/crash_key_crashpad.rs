// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/crash/core/common/crash_key_crashpad.cc`.
//!
//! The C++ uses Crashpad's `AnnotationList`, which is third-party code. Here the
//! list is the trait `AnnotationList`, which the embedder supplies. Like the
//! other global state of this port, it is per thread, so tests can run in
//! parallel.

use std::cell::RefCell;
use std::rc::Rc;

use crate::crash_key::Annotation;
use crate::crash_key_base_support::initialize_crash_key_base_support;

/// The list of crash keys that the crash report includes. This is
/// `crashpad::AnnotationList`.
pub trait AnnotationList {
    /// Creates the list if it does not exist yet (`AnnotationList::Register()`).
    fn register(&self);
    /// Returns the annotations in the list, or None if the list was not created
    /// (`AnnotationList::Get()`).
    fn get(&self) -> Option<Vec<&'static dyn Annotation>>;
    /// Adds `annotation` to the list.
    fn add(&self, annotation: &'static dyn Annotation);
}

thread_local! {
    static ANNOTATION_LIST: RefCell<Option<Rc<dyn AnnotationList>>> =
        const { RefCell::new(None) };
}

/// Installs the annotation list of this thread, or removes it with `None`. The
/// previous list is dropped after the slot is released.
pub fn install_annotation_list(list: Option<Box<dyn AnnotationList>>) {
    let list: Option<Rc<dyn AnnotationList>> = list.map(Rc::from);
    let previous = ANNOTATION_LIST.with(|slot| slot.replace(list));
    drop(previous);
}

/// Runs `f` with the annotation list of this thread, or returns None if none is
/// installed.
///
/// The slot is not borrowed while `f` runs, so the list may install another
/// list, or remove itself, from inside `f`.
pub(crate) fn with_annotation_list<R>(f: impl FnOnce(&dyn AnnotationList) -> R) -> Option<R> {
    let list = ANNOTATION_LIST.with(|slot| slot.borrow().clone())?;
    Some(f(list.as_ref()))
}

/// Returns the annotations of the list, or None if there is no list.
pub(crate) fn annotations() -> Option<Vec<&'static dyn Annotation>> {
    with_annotation_list(|list| list.get()).flatten()
}

/// Initializes the crash key subsystem. Calling it several times is safe.
pub fn initialize_crash_keys() {
    with_annotation_list(|list| list.register());
    initialize_crash_key_base_support();
}

/// Returns the value of the first crash key named `key_name`, or an empty value
/// if there is none.
pub fn get_crash_key_value(key_name: &str) -> Vec<u8> {
    annotations()
        .and_then(|all| {
            all.into_iter()
                .find(|annotation| annotation.name() == key_name)
        })
        .map(|annotation| annotation.value())
        .unwrap_or_default()
}

/// Initializes the crash key subsystem for tests.
pub fn initialize_crash_keys_for_testing() {
    initialize_crash_keys();
}

/// Clears every crash key of the list, and removes the base crash key support.
/// The list itself is not deleted, because the annotations refer to it.
pub fn reset_crash_keys_for_testing() {
    if let Some(all) = annotations() {
        for annotation in all {
            annotation.clear();
        }
    }
    crate::crash_key_base_support::set_crash_key_implementation(None);
}

#[cfg(test)]
pub(crate) mod test_support {
    use super::*;
    use std::sync::{Arc, Mutex};

    /// An annotation list kept in memory, for tests.
    #[derive(Default, Clone)]
    pub struct FakeList {
        pub entries: Arc<Mutex<Option<Vec<&'static dyn Annotation>>>>,
    }

    impl AnnotationList for FakeList {
        fn register(&self) {
            if let Ok(mut entries) = self.entries.lock() {
                if entries.is_none() {
                    *entries = Some(Vec::new());
                }
            }
        }

        fn get(&self) -> Option<Vec<&'static dyn Annotation>> {
            self.entries.lock().ok().and_then(|entries| entries.clone())
        }

        fn add(&self, annotation: &'static dyn Annotation) {
            if let Ok(mut entries) = self.entries.lock() {
                if let Some(entries) = entries.as_mut() {
                    entries.push(annotation);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crash_key::CrashKeyString;
    use crate::crash_key_rust_shim::register_annotation;
    use test_support::FakeList;

    #[test]
    fn get_crash_key_value_returns_first_match() {
        let fake = FakeList::default();
        install_annotation_list(Some(Box::new(fake.clone())));
        let key: &'static CrashKeyString<16> = Box::leak(Box::new(CrashKeyString::new("alpha")));
        let other: &'static CrashKeyString<16> = Box::leak(Box::new(CrashKeyString::new("beta")));
        initialize_crash_keys_for_testing();
        register_annotation(key);
        register_annotation(other);
        key.set(b"one");
        other.set(b"two");
        assert_eq!(get_crash_key_value("alpha"), b"one".to_vec());
        assert_eq!(get_crash_key_value("beta"), b"two".to_vec());
        assert!(get_crash_key_value("missing").is_empty());
        reset_crash_keys_for_testing();
        assert!(!key.is_set());
        assert!(!other.is_set());
        install_annotation_list(None);
    }

    #[test]
    fn no_list_gives_empty_value() {
        install_annotation_list(None);
        assert!(get_crash_key_value("anything").is_empty());
        // Nothing to clear, and no panic.
        reset_crash_keys_for_testing();
    }

    /// A list that removes itself while `add` runs, as a list may do.
    struct RemovesItselfOnAdd;

    impl AnnotationList for RemovesItselfOnAdd {
        fn register(&self) {}

        fn get(&self) -> Option<Vec<&'static dyn Annotation>> {
            Some(Vec::new())
        }

        fn add(&self, _annotation: &'static dyn Annotation) {
            // This used to panic: the slot was borrowed while `add` ran.
            install_annotation_list(None);
        }
    }

    #[test]
    fn list_may_remove_itself_while_it_runs() {
        install_annotation_list(Some(Box::new(RemovesItselfOnAdd)));
        let key: &'static CrashKeyString<16> = Box::leak(Box::new(CrashKeyString::new("self")));
        register_annotation(key);
        // The list was removed by `add`, so nothing is listed now.
        assert!(get_crash_key_value("self").is_empty());
        assert!(annotations().is_none());
    }

    #[test]
    fn register_creates_the_list_once() {
        let fake = FakeList::default();
        install_annotation_list(Some(Box::new(fake.clone())));
        assert!(fake.get().is_none());
        initialize_crash_keys();
        assert_eq!(fake.get().map(|all| all.len()), Some(0));
        install_annotation_list(None);
    }
}
