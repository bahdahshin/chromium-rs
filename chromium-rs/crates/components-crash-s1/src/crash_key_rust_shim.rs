// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/crash/core/common/crash_key_rust_shim.h` and `.cc`.
//!
//! The C++ shim adds a `crashpad::Annotation` to Crashpad's list. Here the
//! annotation is a `&'static dyn Annotation` (a crash key from `crash_key`), and
//! the list is the one that `crash_key_crashpad` installs for this thread.
//!
//! The C++ `static_assert`s on the layout of `crashpad::Annotation` are not
//! ported: the Rust crash keys do not share that layout.

use std::ptr;

use crate::crash_key::Annotation;
use crate::crash_key_crashpad::with_annotation_list;

/// Adds `annotation` to the list, so that it is included in crash reports. Does
/// nothing if it was already added. Nothing happens if no list is installed.
pub fn register_annotation(annotation: &'static dyn Annotation) {
    // Register rather than get, in case the crash key system has not been
    // initialized yet.
    with_annotation_list(|list| {
        list.register();
        let already_added = list
            .get()
            .is_some_and(|all| all.iter().any(|entry| ptr::addr_eq(*entry, annotation)));
        if !already_added {
            list.add(annotation);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crash_key::CrashKeyString;
    use crate::crash_key_crashpad::{
        install_annotation_list, test_support::FakeList, AnnotationList,
    };

    #[test]
    fn registering_twice_adds_once() {
        let fake = FakeList::default();
        install_annotation_list(Some(Box::new(fake.clone())));
        let key: &'static CrashKeyString<8> = Box::leak(Box::new(CrashKeyString::new("shim")));
        register_annotation(key);
        register_annotation(key);
        let entries = fake.get();
        assert_eq!(entries.map(|all| all.len()), Some(1));
        install_annotation_list(None);
    }

    #[test]
    fn registering_without_a_list_does_nothing() {
        install_annotation_list(None);
        let key: &'static CrashKeyString<8> = Box::leak(Box::new(CrashKeyString::new("none")));
        register_annotation(key);
    }
}
