// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/browser_apis/ui_controllers/toolbar/icon_handle.{h,cc}`.

use std::rc::Rc;

/// `toolbar_ui_api::IconHandleId`: a `base::IdType` over `uint64_t`. The null
/// ID is 0.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct IconHandleId(u64);

/// `kNullIconHandleId`.
pub const NULL_ICON_HANDLE_ID: u64 = 0;

impl IconHandleId {
    /// Makes an ID from its number.
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    /// `IdType::value()`.
    pub const fn value(self) -> u64 {
        self.0
    }
}

/// `IconHandle::Provider`: implementations create handles to the icons they
/// track.
pub trait IconHandleProvider {
    /// The ID that the handle of this provider sends over mojo.
    fn handle_id(&self) -> IconHandleId;
}

/// `toolbar_ui_api::IconHandle`. The default handle is the empty icon, which is
/// encoded as `NULL_ICON_HANDLE_ID`.
#[derive(Clone, Default)]
pub struct IconHandle {
    provider: Option<Rc<dyn IconHandleProvider>>,
}

impl std::fmt::Debug for IconHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IconHandle")
            .field("is_null", &self.is_null())
            .finish()
    }
}

impl IconHandle {
    /// `IconHandle(scoped_refptr<Provider>)`.
    pub fn new(provider: Rc<dyn IconHandleProvider>) -> Self {
        Self {
            provider: Some(provider),
        }
    }

    /// `is_null()`: true for the empty icon.
    pub fn is_null(&self) -> bool {
        self.provider.is_none()
    }

    /// `HandleId()`: the ID that should be sent over mojo for this handle.
    pub fn handle_id(&self) -> IconHandleId {
        match &self.provider {
            Some(provider) => provider.handle_id(),
            None => IconHandleId::new(NULL_ICON_HANDLE_ID),
        }
    }
}

impl PartialEq for IconHandle {
    /// `operator==` compares the providers, as pointers.
    fn eq(&self, other: &Self) -> bool {
        match (&self.provider, &other.provider) {
            (None, None) => true,
            (Some(a), Some(b)) => Rc::ptr_eq(a, b),
            _ => false,
        }
    }
}

impl Eq for IconHandle {}

#[cfg(test)]
mod tests {
    use super::*;

    struct TestIcon {
        handle_id: u64,
    }

    impl IconHandleProvider for TestIcon {
        fn handle_id(&self) -> IconHandleId {
            IconHandleId::new(self.handle_id)
        }
    }

    fn icon(handle_id: u64) -> IconHandle {
        IconHandle::new(Rc::new(TestIcon { handle_id }))
    }

    #[test]
    fn equality() {
        let null_handle = IconHandle::default();
        let null_handle2 = IconHandle::default();
        let icon1 = icon(1);
        let icon2 = icon(2);
        assert_eq!(null_handle, null_handle);
        assert_eq!(null_handle, null_handle2);
        assert_ne!(null_handle, icon1);
        assert_ne!(null_handle, icon2);
        assert_eq!(null_handle2, null_handle);
        assert_eq!(null_handle2, null_handle2);
        assert_ne!(null_handle2, icon1);
        assert_ne!(null_handle2, icon2);
        assert_ne!(icon1, null_handle);
        assert_ne!(icon1, null_handle2);
        assert_eq!(icon1, icon1);
        assert_ne!(icon1, icon2);
        assert_ne!(icon2, null_handle);
        assert_ne!(icon2, null_handle2);
        assert_ne!(icon2, icon1);
        assert_eq!(icon2, icon2);
    }

    #[test]
    fn getters() {
        let null_handle = IconHandle::default();
        let icon1 = icon(1);
        let icon2 = icon(2);
        assert!(null_handle.is_null());
        assert_eq!(null_handle.handle_id().value(), 0);
        assert!(!icon1.is_null());
        assert_eq!(icon1.handle_id().value(), 1);
        assert!(!icon2.is_null());
        assert_eq!(icon2.handle_id().value(), 2);
    }
}
