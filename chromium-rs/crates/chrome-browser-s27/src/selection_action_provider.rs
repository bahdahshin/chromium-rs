// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/text_selection/browser/selection_action_provider.{h,cc}`.
//!
//! The provider turns a classified selection into a user-facing action. The
//! tab and the frame of the C++ are other crates' types. This slice only passes
//! them on, so the traits [`TabInterface`] and [`RenderFrameHost`] have no
//! methods here.
//!
//! The C++ methods are not `const`, but the Rust methods take `&self`: an action
//! keeps a reference to its provider, and a provider that needs to change state
//! does so through its own interior mutability.

use std::collections::BTreeSet;

use chrome_browser_s18::text_selection_selection_classifier::{
    ClassifiedSelection, SelectionCategory,
};

/// `tabs::TabInterface`. Not ported by any crate; passed on unchanged.
pub trait TabInterface {}

/// `content::RenderFrameHost`. Not ported by any crate; passed on unchanged.
pub trait RenderFrameHost {}

/// A user-facing action built for a classified text selection.
pub struct SelectionAction<'a> {
    /// Compact text shown on the floating selection pill, for example
    /// "6:00 AM PST · Copy". UTF-16 code units, as `std::u16string` holds them.
    pub pill_label: Vec<u16>,
    /// Text shown in the right-click context menu, for example "Copy 6:00 AM PST".
    pub menu_label: Vec<u16>,
    /// Accessible button label for assistive technologies.
    pub accessible_name: Vec<u16>,
    /// The provider that built this action. It dispatches `execute_action`
    /// unambiguously when several providers support the same category.
    pub provider: &'a dyn SelectionActionProvider,
}

impl<'a> SelectionAction<'a> {
    pub fn new(
        pill_label: Vec<u16>,
        menu_label: Vec<u16>,
        accessible_name: Vec<u16>,
        provider: &'a dyn SelectionActionProvider,
    ) -> Self {
        Self {
            pill_label,
            menu_label,
            accessible_name,
            provider,
        }
    }
}

impl Clone for SelectionAction<'_> {
    fn clone(&self) -> Self {
        Self {
            pill_label: self.pill_label.clone(),
            menu_label: self.menu_label.clone(),
            accessible_name: self.accessible_name.clone(),
            provider: self.provider,
        }
    }
}

/// A browser-layer handler that turns a `ClassifiedSelection` into an executable
/// UI action for eligible tabs.
pub trait SelectionActionProvider {
    /// Returns the categories this provider can currently handle on `source_tab`,
    /// with both feature flags and tab and profile eligibility taken into account.
    fn get_eligible_categories(&self, source_tab: &dyn TabInterface)
        -> BTreeSet<SelectionCategory>;

    /// Builds a user-facing action for `selection`, or returns `None` if the
    /// selection cannot be handled or formatted. Callers check
    /// `get_eligible_categories` for the tab before they call this.
    fn build_action(
        &self,
        source_tab: &dyn TabInterface,
        selection: &ClassifiedSelection,
    ) -> Option<SelectionAction<'_>>;

    /// Executes the action for `selection` on `source_tab`, which came from
    /// `source_frame`. The tab and the frame are passed mutably, as the C++
    /// references are not const.
    fn execute_action(
        &self,
        source_tab: &mut dyn TabInterface,
        source_frame: &mut dyn RenderFrameHost,
        selection: &ClassifiedSelection,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Tab;
    impl TabInterface for Tab {}

    struct Frame;
    impl RenderFrameHost for Frame {}

    /// Handles no category and builds no action.
    struct NoopProvider;

    impl SelectionActionProvider for NoopProvider {
        fn get_eligible_categories(
            &self,
            _source_tab: &dyn TabInterface,
        ) -> BTreeSet<SelectionCategory> {
            BTreeSet::new()
        }
        fn build_action(
            &self,
            _source_tab: &dyn TabInterface,
            _selection: &ClassifiedSelection,
        ) -> Option<SelectionAction<'_>> {
            None
        }
        fn execute_action(
            &self,
            _source_tab: &mut dyn TabInterface,
            _source_frame: &mut dyn RenderFrameHost,
            _selection: &ClassifiedSelection,
        ) {
        }
    }

    #[test]
    fn action_keeps_its_labels_and_provider() {
        let provider = NoopProvider;
        let action = SelectionAction::new(
            "Copy".encode_utf16().collect(),
            "Copy it".encode_utf16().collect(),
            "Copy button".encode_utf16().collect(),
            &provider,
        );
        let copy = action.clone();
        assert_eq!(action.pill_label, copy.pill_label);
        assert_eq!(action.menu_label, copy.menu_label);
        assert_eq!(action.accessible_name, copy.accessible_name);
        assert!(std::ptr::addr_eq(action.provider, copy.provider));
        assert!(provider.get_eligible_categories(&Tab).is_empty());
        let _ = &Frame;
    }
}
