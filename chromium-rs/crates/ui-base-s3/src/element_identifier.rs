// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/base/interaction/element_identifier.h` and `.cc`.
//!
//! An [`ElementIdentifier`] names an element of the user interface. An
//! [`ElementContext`] says which window or view the element is in. Other crates
//! declare their identifiers with [`crate::unique_identifier_value!`].

use std::fmt;

crate::unique_identifier_type!(
    /// `ElementIdentifier`: names a user interface element, such as a button.
    pub ElementIdentifier
);

impl ElementIdentifier {
    /// `ClassPropertyCaster<ElementIdentifier>::ToInt64`.
    pub fn to_int64(self) -> i64 {
        self.raw_value() as i64
    }

    /// `ClassPropertyCaster<ElementIdentifier>::FromInt64`.
    ///
    /// # Panics
    ///
    /// Panics if `value` does not name a known identifier, as
    /// [`ElementIdentifier::from_raw_value`] does.
    pub fn from_int64(value: i64) -> Self {
        match isize::try_from(value) {
            Ok(raw) => Self::from_raw_value(raw),
            Err(_) => panic!("checked_cast: the value does not fit in intptr_t"),
        }
    }
}

/// `ui::ElementContext`: the scope in which an element is shown, such as one
/// window. The default value is the null context, which matches any context
/// when it is used as a key.
///
/// The C++ lets only a few framework classes make a context from their address,
/// with `base::PassKey`. This port takes the same choice as a
/// [`ContextAuthority`] argument; see [`ElementContext::from_authority`]. Tests
/// use [`ElementContext::create_fake_context_for_testing`].
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ElementContext {
    value: usize,
}

impl ElementContext {
    /// `CreateFakeContextForTesting(T value)` for integers.
    pub const fn create_fake_context_for_testing(value: usize) -> Self {
        Self { value }
    }

    /// `CreateFakeContextForTesting(T* value)`: the context made from the address
    /// of `value`.
    pub fn create_fake_context_for_testing_ref<T: ?Sized>(value: &T) -> Self {
        Self {
            value: (std::ptr::from_ref(value)).cast::<()>() as usize,
        }
    }

    /// `operator bool`: whether the context is not null.
    pub fn is_set(&self) -> bool {
        self.value != 0
    }

    /// `operator uintptr_t`.
    pub fn as_uintptr(&self) -> usize {
        self.value
    }

    /// `operator intptr_t`.
    pub fn as_intptr(&self) -> isize {
        self.value as isize
    }
}

/// The classes that may make an [`ElementContext`] from their own address. The
/// C++ lists five (`ElementTrackerViews`, `TrackedElementHandler`,
/// `TrackedElementHandlerDocumentSingleton`, `ElementTrackerJniContextFactory`
/// and `PdfHelpBubbleHandlerFactory`). None of them is in this crate, so the
/// framework crates implement this trait.
pub trait ContextAuthority {}

impl ElementContext {
    /// `ElementContext(T* value, base::PassKey<U>)`: the context made from the
    /// address of `value`. A null `value` gives the null context. The `authority`
    /// argument plays the role of the `PassKey`.
    pub fn from_authority<T: ?Sized, U: ContextAuthority>(
        value: Option<&T>,
        _authority: &U,
    ) -> Self {
        Self {
            value: value.map_or(0, |value| std::ptr::from_ref(value).cast::<()>() as usize),
        }
    }
}

impl fmt::Debug for ElementContext {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ElementContext({:#x})", self.value)
    }
}

/// `PrintTo(ElementContext, std::ostream*)`: writes `ElementContext <address>`.
impl fmt::Display for ElementContext {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ElementContext {:#x}", self.value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fake_context_from_integer_is_set_when_nonzero() {
        assert!(!ElementContext::default().is_set());
        let context = ElementContext::create_fake_context_for_testing(1);
        assert!(context.is_set());
        assert_eq!(1, context.as_uintptr());
        assert_eq!(1, context.as_intptr());
    }

    struct TestAuthority;
    impl ContextAuthority for TestAuthority {}

    #[test]
    fn context_from_authority_uses_the_address_or_null() {
        let value = 5_u32;
        let context = ElementContext::from_authority(Some(&value), &TestAuthority);
        assert_eq!(std::ptr::from_ref(&value) as usize, context.as_uintptr());
        assert!(context.is_set());
        let null = ElementContext::from_authority::<u32, _>(None, &TestAuthority);
        assert!(!null.is_set());
        assert_eq!(ElementContext::default(), null);
    }

    #[test]
    fn fake_context_from_reference_uses_its_address() {
        let value = 5_u32;
        let context = ElementContext::create_fake_context_for_testing_ref(&value);
        assert_eq!(std::ptr::from_ref(&value) as usize, context.as_uintptr());
        assert_eq!(
            format!("ElementContext {:#x}", context.as_uintptr()),
            context.to_string()
        );
    }
}
