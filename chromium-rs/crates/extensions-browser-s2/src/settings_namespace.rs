// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `extensions/browser/api/storage/settings_namespace.h` and `.cc`: the
//! namespaces of the settings storage areas.

/// `settings_namespace::Namespace`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Namespace {
    /// "local", i.e. chrome.storage.local.
    Local,
    /// "sync", i.e. chrome.storage.sync.
    Sync,
    /// "managed", i.e. chrome.storage.managed.
    Managed,
    /// No namespace.
    Invalid,
}

/// `settings_namespace::ToString`.
///
/// # Panics
///
/// Panics for [`Namespace::Invalid`], as the C++ `NOTREACHED()` does.
pub fn to_string(settings_namespace: Namespace) -> String {
    match settings_namespace {
        Namespace::Local => "local".to_owned(),
        Namespace::Sync => "sync".to_owned(),
        Namespace::Managed => "managed".to_owned(),
        Namespace::Invalid => unreachable!("NOTREACHED: invalid settings namespace"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(to_string(Namespace::Local), "local");
        assert_eq!(to_string(Namespace::Sync), "sync");
        assert_eq!(to_string(Namespace::Managed), "managed");
    }

    #[test]
    #[should_panic]
    fn invalid_is_not_reached() {
        let _ = to_string(Namespace::Invalid);
    }
}
