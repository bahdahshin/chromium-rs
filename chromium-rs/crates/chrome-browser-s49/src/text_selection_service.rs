// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/text_selection/browser/text_selection_service.{h,cc}`.
//!
//! The service owns the classifier and the ordered providers of one profile. The
//! `KeyedService` base and the profile factory are not ported here.
//!
//! The C++ `CHECK`s on the classifier and the providers hold by construction in
//! Rust: the classifier is a `Box` and the provider list holds boxes.

use std::collections::BTreeSet;

use chrome_browser_s18::text_selection_selection_classifier::{
    ClassifiedSelection, SelectionCategory, SelectionClassifier,
};
use chrome_browser_s27::selection_action_provider::{
    SelectionAction, SelectionActionProvider, TabInterface,
};

/// `text_selection::TextSelectionService`.
pub struct TextSelectionService {
    classifier: Box<dyn SelectionClassifier>,
    providers: Vec<Box<dyn SelectionActionProvider>>,
}

impl TextSelectionService {
    /// `TextSelectionService(classifier, providers)`.
    pub fn new(
        classifier: Box<dyn SelectionClassifier>,
        providers: Vec<Box<dyn SelectionActionProvider>>,
    ) -> Self {
        Self {
            classifier,
            providers,
        }
    }

    /// `classifier()`.
    pub fn classifier(&mut self) -> &mut dyn SelectionClassifier {
        &mut *self.classifier
    }

    /// `GetEligibleCategories(source_tab)`: the union of the categories that the
    /// enabled providers support on `source_tab`.
    pub fn get_eligible_categories(
        &self,
        source_tab: &dyn TabInterface,
    ) -> BTreeSet<SelectionCategory> {
        let mut eligible = BTreeSet::new();
        for provider in &self.providers {
            eligible.extend(provider.get_eligible_categories(source_tab));
        }
        eligible
    }

    /// `BuildActions(source_tab, selection)`: the actions of all the enabled providers
    /// that match the category of `selection`, in provider order.
    pub fn build_actions<'a>(
        &'a self,
        source_tab: &dyn TabInterface,
        selection: &ClassifiedSelection,
    ) -> Vec<SelectionAction<'a>> {
        let mut actions = Vec::new();
        for provider in &self.providers {
            if !provider
                .get_eligible_categories(source_tab)
                .contains(&selection.category())
            {
                continue;
            }
            if let Some(action) = provider.build_action(source_tab, selection) {
                actions.push(action);
            }
        }
        actions
    }

    /// `BuildPrimaryAction(source_tab, selection)`: the action of the first enabled
    /// provider that builds one for the category of `selection`.
    pub fn build_primary_action<'a>(
        &'a self,
        source_tab: &dyn TabInterface,
        selection: &ClassifiedSelection,
    ) -> Option<SelectionAction<'a>> {
        for provider in &self.providers {
            if !provider
                .get_eligible_categories(source_tab)
                .contains(&selection.category())
            {
                continue;
            }
            if let Some(action) = provider.build_action(source_tab, selection) {
                return Some(action);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use chrome_browser_s18::text_selection_selection_classifier::{
        ClassifyCallback, ForeignTimezoneData, MeasurementUnitData, SelectionPayload,
    };
    use chrome_browser_s27::selection_action_provider::RenderFrameHost;
    use chromium_base::time::Time;
    use ui_gfx_s1::range::Range;

    fn u16s(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    struct FakeTab;

    impl TabInterface for FakeTab {}

    struct FakeFrame;

    impl RenderFrameHost for FakeFrame {}

    /// A classifier that never classifies anything.
    struct FakeClassifier;

    impl SelectionClassifier for FakeClassifier {
        fn classify_selection(
            &mut self,
            _surrounding_text: &[u16],
            _selection_range: Range,
            _eligible_categories: &BTreeSet<SelectionCategory>,
            _default_region_code: &str,
            callback: ClassifyCallback,
        ) {
            callback(None);
        }
    }

    /// `FakeActionProvider`: counts the builds, and logs the executions.
    struct FakeActionProvider {
        categories: BTreeSet<SelectionCategory>,
        enabled: bool,
        label: Option<Vec<u16>>,
        executed_log: Rc<RefCell<Vec<Vec<u16>>>>,
        build_calls: Rc<Cell<usize>>,
    }

    impl FakeActionProvider {
        fn boxed(
            categories: &[SelectionCategory],
            enabled: bool,
            label: Option<&str>,
            executed_log: &Rc<RefCell<Vec<Vec<u16>>>>,
            build_calls: &Rc<Cell<usize>>,
        ) -> Box<dyn SelectionActionProvider> {
            Box::new(Self {
                categories: categories.iter().copied().collect(),
                enabled,
                label: label.map(u16s),
                executed_log: Rc::clone(executed_log),
                build_calls: Rc::clone(build_calls),
            })
        }
    }

    impl SelectionActionProvider for FakeActionProvider {
        fn get_eligible_categories(
            &self,
            _source_tab: &dyn TabInterface,
        ) -> BTreeSet<SelectionCategory> {
            if self.enabled {
                self.categories.clone()
            } else {
                BTreeSet::new()
            }
        }

        fn build_action(
            &self,
            _source_tab: &dyn TabInterface,
            _selection: &ClassifiedSelection,
        ) -> Option<SelectionAction<'_>> {
            self.build_calls.set(self.build_calls.get() + 1);
            let label = self.label.clone()?;
            Some(SelectionAction::new(
                label.clone(),
                label.clone(),
                label,
                self,
            ))
        }

        fn execute_action(
            &self,
            _source_tab: &mut dyn TabInterface,
            _source_frame: &mut dyn RenderFrameHost,
            selection: &ClassifiedSelection,
        ) {
            let mut entry = selection.matched_text.clone();
            let suffix = if self.label.is_some() {
                ":labeled"
            } else {
                ":unlabeled"
            };
            entry.extend(u16s(suffix));
            self.executed_log.borrow_mut().push(entry);
        }
    }

    fn timezone_selection() -> ClassifiedSelection {
        ClassifiedSelection::new(
            u16s("3:00 PM CET"),
            SelectionPayload::ForeignTimezone(ForeignTimezoneData {
                utc_time: Time::from_time_t(1768485600),
                local_day_offset: 0,
            }),
        )
    }

    #[test]
    fn get_eligible_categories_aggregates_only_enabled_providers() {
        let executed = Rc::new(RefCell::new(Vec::new()));
        let calls = Rc::new(Cell::new(0));
        let providers = vec![
            FakeActionProvider::boxed(
                &[SelectionCategory::ForeignTimezone],
                true,
                Some("Timezone Action"),
                &executed,
                &calls,
            ),
            FakeActionProvider::boxed(
                &[SelectionCategory::StreetAddress],
                false,
                Some("Disabled Maps Action"),
                &executed,
                &calls,
            ),
            FakeActionProvider::boxed(
                &[SelectionCategory::MeasurementUnit],
                true,
                Some("Unit Action"),
                &executed,
                &calls,
            ),
        ];
        let service = TextSelectionService::new(Box::new(FakeClassifier), providers);

        assert_eq!(
            service.get_eligible_categories(&FakeTab),
            BTreeSet::from([
                SelectionCategory::ForeignTimezone,
                SelectionCategory::MeasurementUnit,
            ])
        );
    }

    #[test]
    fn build_actions_preserves_order_filters_disabled_and_dispatches_to_owning_provider() {
        let first_executed = Rc::new(RefCell::new(Vec::new()));
        let second_executed = Rc::new(RefCell::new(Vec::new()));
        let disabled_calls = Rc::new(Cell::new(0));
        let wrong_category_calls = Rc::new(Cell::new(0));
        let nullopt_calls = Rc::new(Cell::new(0));
        let secondary_calls = Rc::new(Cell::new(0));

        // Leading disabled, wrong-category, and nullopt-returning providers ensure
        // `BuildPrimaryAction` exercises fallthrough before finding the primary hit.
        let providers = vec![
            FakeActionProvider::boxed(
                &[SelectionCategory::ForeignTimezone],
                false,
                Some("Disabled Action"),
                &first_executed,
                &disabled_calls,
            ),
            FakeActionProvider::boxed(
                &[SelectionCategory::StreetAddress],
                true,
                Some("Maps Action"),
                &first_executed,
                &wrong_category_calls,
            ),
            FakeActionProvider::boxed(
                &[SelectionCategory::ForeignTimezone],
                true,
                None,
                &first_executed,
                &nullopt_calls,
            ),
            FakeActionProvider::boxed(
                &[SelectionCategory::ForeignTimezone],
                true,
                Some("Primary Action"),
                &first_executed,
                &Rc::new(Cell::new(0)),
            ),
            // The second enabled matching provider preserves the order of the
            // actions, and `BuildPrimaryAction` short-circuits before calling it.
            FakeActionProvider::boxed(
                &[SelectionCategory::ForeignTimezone],
                true,
                Some("Secondary Action"),
                &second_executed,
                &secondary_calls,
            ),
        ];
        let service = TextSelectionService::new(Box::new(FakeClassifier), providers);
        let tab = FakeTab;
        let selection = timezone_selection();

        let primary = service.build_primary_action(&tab, &selection);
        let Some(primary) = primary else {
            panic!("the primary action is built");
        };
        assert_eq!(primary.pill_label, u16s("Primary Action"));
        assert_eq!(disabled_calls.get(), 0);
        assert_eq!(wrong_category_calls.get(), 0);
        assert_eq!(nullopt_calls.get(), 1);
        assert_eq!(secondary_calls.get(), 0);

        let actions = service.build_actions(&tab, &selection);
        let [first, second] = actions.as_slice() else {
            panic!("two actions are built");
        };
        assert_eq!(first.pill_label, u16s("Primary Action"));
        assert_eq!(second.pill_label, u16s("Secondary Action"));
        assert_eq!(disabled_calls.get(), 0);
        assert_eq!(wrong_category_calls.get(), 0);
        assert_eq!(nullopt_calls.get(), 2);
        assert_eq!(secondary_calls.get(), 1);

        let unmatched = ClassifiedSelection::new(
            u16s("180°C"),
            SelectionPayload::MeasurementUnit(MeasurementUnitData {
                converted_display_text: u16s("356°F"),
            }),
        );
        assert!(service.build_primary_action(&tab, &unmatched).is_none());
        assert!(service.build_actions(&tab, &unmatched).is_empty());

        let mut tab = FakeTab;
        let mut frame = FakeFrame;
        second
            .provider
            .execute_action(&mut tab, &mut frame, &selection);
        assert!(first_executed.borrow().is_empty());
        assert_eq!(*second_executed.borrow(), vec![u16s("3:00 PM CET:labeled")]);
    }
}
