// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/side_panel/side_panel_entry_scope.h` and `.cc`.
//!
//! The C++ class is a base with pure virtual accessors. Here the data is
//! [`SidePanelEntryScope`], and the accessors are the trait
//! [`SidePanelEntryScopeAccess`], whose implementations are in other crates.

/// `SidePanelEntryScope::ScopeType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScopeType {
    Browser,
    Tab,
}

/// `SidePanelEntryScope`: the scope type of an entry, which never changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SidePanelEntryScope {
    scope_type: ScopeType,
}

impl SidePanelEntryScope {
    /// `SidePanelEntryScope(scope_type)`.
    pub fn new(scope_type: ScopeType) -> Self {
        Self { scope_type }
    }

    /// `get_scope_type()`.
    pub fn get_scope_type(&self) -> ScopeType {
        self.scope_type
    }
}

/// The virtual accessors of `SidePanelEntryScope`.
pub trait SidePanelEntryScopeAccess {
    /// `tabs::TabInterface`.
    type TabInterface;
    /// `BrowserWindowInterface`.
    type BrowserWindowInterface;

    /// `GetTabInterface()`: valid for tab scoped entries only. The C++ CHECKs
    /// it, so an implementation must panic for a browser scoped entry.
    fn get_tab_interface(&self) -> &Self::TabInterface;

    /// `GetBrowserWindowInterface()`: valid for browser and tab scoped entries.
    fn get_browser_window_interface(&self) -> &Self::BrowserWindowInterface;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_scope_type() {
        assert_eq!(
            SidePanelEntryScope::new(ScopeType::Tab).get_scope_type(),
            ScopeType::Tab
        );
        assert_eq!(
            SidePanelEntryScope::new(ScopeType::Browser).get_scope_type(),
            ScopeType::Browser
        );
    }
}
