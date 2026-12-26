// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/crash/core/common/crash_key_base_support.h` and `.cc`.
//!
//! This connects the crash key API of base (`base/debug/crash_logging.h`) to the
//! crash keys of this crate. chromium-base leaves out crash keys, so the base API
//! is defined here: `CrashKeySize`, `BaseCrashKeyString`, the trait
//! `CrashKeyImplementation`, and the functions that call the installed
//! implementation. The implementation is per thread, as the rules of this port
//! require for global state.

use std::cell::RefCell;
use std::rc::Rc;

use crate::crash_key::{Annotation, CrashKeyString};
use crate::crash_key_crashpad::annotations;
use crate::crash_key_rust_shim::register_annotation;

/// The sizes that a base crash key can have: `base::debug::CrashKeySize`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrashKeySize {
    Size32,
    Size64,
    Size256,
    Size1024,
}

impl CrashKeySize {
    /// The number of bytes of the value, which is also the largest value.
    pub fn bytes(self) -> usize {
        match self {
            CrashKeySize::Size32 => 32,
            CrashKeySize::Size64 => 64,
            CrashKeySize::Size256 => 256,
            CrashKeySize::Size1024 => 1024,
        }
    }
}

/// The value of a crash key that was allocated through the base API. Its
/// storage has the size that `size` says.
#[derive(Debug)]
pub struct BaseCrashKeyString {
    name: &'static str,
    size: CrashKeySize,
    storage: BaseCrashKeyStorage,
}

#[derive(Debug)]
enum BaseCrashKeyStorage {
    Size32(CrashKeyString<32>),
    Size64(CrashKeyString<64>),
    Size256(CrashKeyString<256>),
    Size1024(CrashKeyString<1024>),
}

impl BaseCrashKeyString {
    fn new(name: &'static str, size: CrashKeySize) -> Self {
        let storage = match size {
            CrashKeySize::Size32 => BaseCrashKeyStorage::Size32(CrashKeyString::new(name)),
            CrashKeySize::Size64 => BaseCrashKeyStorage::Size64(CrashKeyString::new(name)),
            CrashKeySize::Size256 => BaseCrashKeyStorage::Size256(CrashKeyString::new(name)),
            CrashKeySize::Size1024 => BaseCrashKeyStorage::Size1024(CrashKeyString::new(name)),
        };
        Self {
            name,
            size,
            storage,
        }
    }

    pub fn name(&self) -> &'static str {
        self.name
    }

    pub fn size(&self) -> CrashKeySize {
        self.size
    }

    /// Registers the crash key of this value with the annotation list.
    fn register(&'static self) {
        match &self.storage {
            BaseCrashKeyStorage::Size32(key) => register_annotation(key),
            BaseCrashKeyStorage::Size64(key) => register_annotation(key),
            BaseCrashKeyStorage::Size256(key) => register_annotation(key),
            BaseCrashKeyStorage::Size1024(key) => register_annotation(key),
        }
    }

    fn set(&self, value: &[u8]) {
        match &self.storage {
            BaseCrashKeyStorage::Size32(key) => key.set(value),
            BaseCrashKeyStorage::Size64(key) => key.set(value),
            BaseCrashKeyStorage::Size256(key) => key.set(value),
            BaseCrashKeyStorage::Size1024(key) => key.set(value),
        }
    }

    fn clear(&self) {
        match &self.storage {
            BaseCrashKeyStorage::Size32(key) => key.clear(),
            BaseCrashKeyStorage::Size64(key) => key.clear(),
            BaseCrashKeyStorage::Size256(key) => key.clear(),
            BaseCrashKeyStorage::Size1024(key) => key.clear(),
        }
    }

    /// The current value, empty if the key is not set.
    pub fn value(&self) -> Vec<u8> {
        match &self.storage {
            BaseCrashKeyStorage::Size32(key) => key.value(),
            BaseCrashKeyStorage::Size64(key) => key.value(),
            BaseCrashKeyStorage::Size256(key) => key.value(),
            BaseCrashKeyStorage::Size1024(key) => key.value(),
        }
    }
}

/// The implementation of the base crash key API: `base::debug::CrashKeyImplementation`.
pub trait CrashKeyImplementation {
    /// Allocates a crash key. The result lives until the end of the program,
    /// and is None if the key cannot be allocated.
    fn allocate(
        &self,
        name: &'static str,
        size: CrashKeySize,
    ) -> Option<&'static BaseCrashKeyString>;
    /// Sets the value of `crash_key`. A value longer than the key is truncated.
    fn set(&self, crash_key: &BaseCrashKeyString, value: &[u8]);
    /// Clears the value of `crash_key`.
    fn clear(&self, crash_key: &BaseCrashKeyString);
    /// Writes the crash keys that are set, for a crash report written to text.
    fn output_crash_keys_to_stream(&self, out: &mut Vec<u8>);
}

/// The implementation that `initialize_crash_key_base_support()` installs. It
/// stores the keys with the Crashpad annotations.
struct CrashKeyBaseSupport;

impl CrashKeyImplementation for CrashKeyBaseSupport {
    fn allocate(
        &self,
        name: &'static str,
        size: CrashKeySize,
    ) -> Option<&'static BaseCrashKeyString> {
        let crash_key: &'static BaseCrashKeyString =
            Box::leak(Box::new(BaseCrashKeyString::new(name, size)));
        crash_key.register();
        Some(crash_key)
    }

    fn set(&self, crash_key: &BaseCrashKeyString, value: &[u8]) {
        crash_key.set(value);
    }

    fn clear(&self, crash_key: &BaseCrashKeyString) {
        crash_key.clear();
    }

    fn output_crash_keys_to_stream(&self, out: &mut Vec<u8>) {
        // The C++ official-build branch is not used here: this port is not built
        // as an official build.
        let Some(all) = annotations() else {
            return;
        };
        if all.is_empty() {
            return;
        }

        // Iterating over the list while other threads run is racy in C++ too.
        out.extend_from_slice(b"Crash keys:\n");
        for annotation in all {
            if !annotation.is_set() || !annotation.is_string() {
                continue;
            }
            out.extend_from_slice(b"  \"");
            out.extend_from_slice(annotation.name().as_bytes());
            out.extend_from_slice(b"\" = \"");
            out.extend_from_slice(&annotation.value());
            out.extend_from_slice(b"\"\n");
        }
    }
}

thread_local! {
    static CRASH_KEY_IMPLEMENTATION: RefCell<Option<Rc<dyn CrashKeyImplementation>>> =
        const { RefCell::new(None) };
}

/// The installed implementation, if any. The slot is not borrowed while the
/// implementation runs, so that the implementation may install another one, or
/// call these functions again.
fn installed_implementation() -> Option<Rc<dyn CrashKeyImplementation>> {
    CRASH_KEY_IMPLEMENTATION.with(|slot| slot.borrow().clone())
}

/// Installs the implementation of the base crash key API, or removes it with
/// `None`. The previous one is dropped after the slot is released.
pub fn set_crash_key_implementation(implementation: Option<Box<dyn CrashKeyImplementation>>) {
    let implementation: Option<Rc<dyn CrashKeyImplementation>> = implementation.map(Rc::from);
    let previous = CRASH_KEY_IMPLEMENTATION.with(|slot| slot.replace(implementation));
    drop(previous);
}

/// Allocates a crash key through the installed implementation. Returns None if
/// none is installed. This is `base::debug::AllocateCrashKeyString()`.
pub fn allocate_crash_key_string(
    name: &'static str,
    size: CrashKeySize,
) -> Option<&'static BaseCrashKeyString> {
    installed_implementation().and_then(|imp| imp.allocate(name, size))
}

/// Sets the value of a crash key, if an implementation is installed. This is
/// `base::debug::SetCrashKeyString()`.
pub fn set_crash_key_string(crash_key: &BaseCrashKeyString, value: &[u8]) {
    if let Some(imp) = installed_implementation() {
        imp.set(crash_key, value);
    }
}

/// Clears the value of a crash key, if an implementation is installed. This is
/// `base::debug::ClearCrashKeyString()`.
pub fn clear_crash_key_string(crash_key: &BaseCrashKeyString) {
    if let Some(imp) = installed_implementation() {
        imp.clear(crash_key);
    }
}

/// Makes base use the crash key support of this crate. This is
/// `InitializeCrashKeyBaseSupport()`.
pub fn initialize_crash_key_base_support() {
    set_crash_key_implementation(Some(Box::new(CrashKeyBaseSupport)));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crash_key_crashpad::{
        install_annotation_list, test_support::FakeList, AnnotationList,
    };

    #[test]
    fn base_support_allocates_sets_and_clears() {
        set_crash_key_implementation(None);
        initialize_crash_key_base_support();
        let crash_key =
            allocate_crash_key_string("base-support", CrashKeySize::Size64).expect_none_for_tests();
        set_crash_key_string(crash_key, b"this is a test");
        assert_eq!(crash_key.value(), b"this is a test".to_vec());
        clear_crash_key_string(crash_key);
        assert!(crash_key.value().is_empty());
        set_crash_key_string(crash_key, &[b'b'; 128]);
        assert_eq!(crash_key.value(), vec![b'b'; 64]);
        set_crash_key_string(crash_key, &[b'a'; 64]);
        assert_eq!(crash_key.value(), vec![b'a'; 64]);
        set_crash_key_implementation(None);
    }

    /// An implementation that removes itself from the slot while `set` runs, as
    /// an implementation may do.
    struct RemovesItselfOnSet {
        set_calls: Rc<std::cell::Cell<u32>>,
    }

    impl CrashKeyImplementation for RemovesItselfOnSet {
        fn allocate(
            &self,
            _name: &'static str,
            _size: CrashKeySize,
        ) -> Option<&'static BaseCrashKeyString> {
            None
        }

        fn set(&self, _crash_key: &BaseCrashKeyString, _value: &[u8]) {
            self.set_calls.set(self.set_calls.get() + 1);
            // This used to panic: the slot was borrowed while `set` ran.
            set_crash_key_implementation(None);
            set_crash_key_implementation(None);
        }

        fn clear(&self, _crash_key: &BaseCrashKeyString) {}

        fn output_crash_keys_to_stream(&self, _out: &mut Vec<u8>) {}
    }

    #[test]
    fn implementation_may_replace_itself_while_it_runs() {
        let set_calls = Rc::new(std::cell::Cell::new(0));
        set_crash_key_implementation(Some(Box::new(RemovesItselfOnSet {
            set_calls: Rc::clone(&set_calls),
        })));
        let crash_key = BaseCrashKeyString::new("reentrant", CrashKeySize::Size64);
        set_crash_key_string(&crash_key, b"value");
        assert_eq!(set_calls.get(), 1);
        // The implementation removed itself, so later calls do nothing.
        set_crash_key_string(&crash_key, b"again");
        assert_eq!(set_calls.get(), 1);
    }

    #[test]
    fn allocation_fails_without_implementation() {
        set_crash_key_implementation(None);
        assert!(allocate_crash_key_string("none", CrashKeySize::Size32).is_none());
    }

    #[test]
    fn sizes_have_their_byte_counts() {
        assert_eq!(CrashKeySize::Size32.bytes(), 32);
        assert_eq!(CrashKeySize::Size64.bytes(), 64);
        assert_eq!(CrashKeySize::Size256.bytes(), 256);
        assert_eq!(CrashKeySize::Size1024.bytes(), 1024);
    }

    #[test]
    fn set_on_each_size_is_truncated() {
        set_crash_key_implementation(None);
        initialize_crash_key_base_support();
        let key32 = allocate_crash_key_string("k32", CrashKeySize::Size32).expect_none_for_tests();
        set_crash_key_string(key32, &[b'x'; 100]);
        assert_eq!(key32.value().len(), 32);
        assert_eq!(key32.size(), CrashKeySize::Size32);
        assert_eq!(key32.name(), "k32");
        set_crash_key_implementation(None);
    }

    #[test]
    fn output_lists_set_keys_only() {
        let fake = FakeList::default();
        install_annotation_list(Some(Box::new(fake)));
        set_crash_key_implementation(None);
        initialize_crash_key_base_support();
        let shown =
            allocate_crash_key_string("shown", CrashKeySize::Size32).expect_none_for_tests();
        let _hidden =
            allocate_crash_key_string("hidden", CrashKeySize::Size32).expect_none_for_tests();
        set_crash_key_string(shown, b"yes");

        let mut out = Vec::new();
        let imp = CrashKeyBaseSupport;
        imp.output_crash_keys_to_stream(&mut out);
        assert_eq!(out, b"Crash keys:\n  \"shown\" = \"yes\"\n".to_vec());

        set_crash_key_implementation(None);
        install_annotation_list(None);
    }

    /// A set annotation whose value is not a string. The C++ output skips it.
    struct NumberAnnotation;

    impl Annotation for NumberAnnotation {
        fn name(&self) -> &str {
            "number"
        }

        fn value(&self) -> Vec<u8> {
            b"42".to_vec()
        }

        fn is_set(&self) -> bool {
            true
        }

        fn clear(&self) {}

        fn is_string(&self) -> bool {
            false
        }
    }

    static NUMBER: NumberAnnotation = NumberAnnotation;

    #[test]
    fn output_skips_annotations_that_are_not_strings() {
        let fake = FakeList::default();
        install_annotation_list(Some(Box::new(fake.clone())));
        fake.register();
        fake.add(&NUMBER);

        let mut out = Vec::new();
        CrashKeyBaseSupport.output_crash_keys_to_stream(&mut out);
        // The list is not empty, so the header is written, but the number is not.
        assert_eq!(out, b"Crash keys:\n".to_vec());

        install_annotation_list(None);
    }

    #[test]
    fn output_is_empty_without_list() {
        install_annotation_list(None);
        let mut out = Vec::new();
        CrashKeyBaseSupport.output_crash_keys_to_stream(&mut out);
        assert!(out.is_empty());
    }

    /// Unwraps an allocation in tests, where a failed allocation is a bug.
    trait ExpectForTests {
        fn expect_none_for_tests(self) -> &'static BaseCrashKeyString;
    }

    impl ExpectForTests for Option<&'static BaseCrashKeyString> {
        fn expect_none_for_tests(self) -> &'static BaseCrashKeyString {
            match self {
                Some(key) => key,
                None => panic!("crash key allocation failed in a test"),
            }
        }
    }
}
