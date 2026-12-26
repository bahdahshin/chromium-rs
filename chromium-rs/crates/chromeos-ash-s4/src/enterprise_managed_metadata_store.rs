// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/network/enterprise_managed_metadata_store.h` and `.cc`.

/// Stores whether the device is enterprise managed.
#[derive(Debug, Default)]
pub struct EnterpriseManagedMetadataStore {
    is_enterprise_managed: bool,
}

impl EnterpriseManagedMetadataStore {
    /// The constructor. The device is not enterprise managed at first.
    pub fn new() -> Self {
        Self::default()
    }

    /// `set_is_enterprise_managed()`.
    pub fn set_is_enterprise_managed(&mut self, is_enterprise_managed: bool) {
        self.is_enterprise_managed = is_enterprise_managed;
    }

    /// `is_enterprise_managed()`.
    pub fn is_enterprise_managed(&self) -> bool {
        self.is_enterprise_managed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_unmanaged_and_can_be_set() {
        let mut store = EnterpriseManagedMetadataStore::new();
        assert!(!store.is_enterprise_managed());
        store.set_is_enterprise_managed(true);
        assert!(store.is_enterprise_managed());
    }
}
