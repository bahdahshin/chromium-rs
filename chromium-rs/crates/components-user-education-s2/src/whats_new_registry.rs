// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/user_education/webui/whats_new_registry.h` and `.cc`.
//!
//! The C++ checks the enabled state of a feature against the global
//! `base::FeatureList`. Here every method that needs it takes the
//! `FeatureList` as a parameter, as `chromium-base` does everywhere.

use crate::browser_command::Command;
use crate::whats_new_storage_service::WhatsNewStorageService;
use chromium_base::feature::{Feature, FeatureList};
use chromium_base::value::{List, Value};
use std::collections::{BTreeMap, BTreeSet};

/// `whats_new::BrowserCommand`.
pub type BrowserCommand = Command;

/// `whats_new::kCustomizationParam`: a parameter of a feature that provides
/// additional customization to the rendered page.
pub const K_CUSTOMIZATION_PARAM: &str = "whats_new_customization";

/// `whats_new::kSurveyParam`: a parameter of an edition's feature that
/// overrides the default survey.
pub const K_SURVEY_PARAM: &str = "whats_new_survey_id";

/// The number of feature names that are sent to the server in one request.
const K_REQUEST_ENTROPY_LIMIT: usize = 15;

/// The names of the modules or editions of a stored list. Entries that are
/// not strings are skipped.
fn stored_names(list: &List) -> impl Iterator<Item = &str> {
    list.iter().filter_map(Value::as_str)
}

/// `WhatsNewModule`: a section of content on the What's New page.
///
/// A module tied to a feature is enabled when the feature is. A module with no
/// feature is enabled by default.
#[derive(Clone, Debug, PartialEq)]
pub struct WhatsNewModule {
    feature: Option<&'static Feature>,
    unique_name: String,
    browser_command: Option<BrowserCommand>,
}

impl WhatsNewModule {
    /// `WhatsNewModule(const base::Feature&, std::string owner,
    /// std::optional<BrowserCommand>)`. The owner is not stored, as in C++.
    pub fn new(
        feature: &'static Feature,
        _owner: &str,
        browser_command: Option<BrowserCommand>,
    ) -> Self {
        Self {
            feature: Some(feature),
            unique_name: feature.name.to_owned(),
            browser_command,
        }
    }

    /// `WhatsNewModule(std::string metric_name, std::string owner,
    /// std::optional<BrowserCommand>)`: a default-enabled module. The owner is
    /// not stored, as in C++.
    pub fn new_default_enabled(
        metric_name: &str,
        _owner: &str,
        browser_command: Option<BrowserCommand>,
    ) -> Self {
        Self {
            feature: None,
            unique_name: metric_name.to_owned(),
            browser_command,
        }
    }

    /// `WhatsNewModule::browser_command()`.
    pub fn browser_command(&self) -> Option<BrowserCommand> {
        self.browser_command
    }

    /// `WhatsNewModule::HasFeature()`: whether the module is not
    /// default-enabled.
    pub fn has_feature(&self) -> bool {
        self.feature.is_some()
    }

    /// `WhatsNewModule::HasActiveFeature()`: the feature is enabled, but not
    /// by default. This means the feature is rolling out.
    pub fn has_active_feature(&self, features: &FeatureList) -> bool {
        match self.feature {
            None => false,
            Some(feature) => features.is_enabled(feature) && !feature.enabled_by_default,
        }
    }

    /// `WhatsNewModule::HasRolledFeature()`: the feature is enabled by default.
    /// This means it has recently rolled out to all users.
    pub fn has_rolled_feature(&self) -> bool {
        self.feature
            .is_some_and(|feature| feature.enabled_by_default)
    }

    /// `WhatsNewModule::unique_name()`: the key in the registry, and the name
    /// for metrics.
    pub fn unique_name(&self) -> &str {
        &self.unique_name
    }

    /// `WhatsNewModule::IsFeatureEnabled()`.
    ///
    /// # Panics
    ///
    /// Panics if the module has no feature, as the C++ `CHECK` does.
    pub fn is_feature_enabled(&self, features: &FeatureList) -> bool {
        match self.feature {
            Some(feature) => features.is_enabled(feature),
            None => panic!("WhatsNewModule::IsFeatureEnabled called without a feature"),
        }
    }

    /// `WhatsNewModule::GetFeatureName()`.
    ///
    /// # Panics
    ///
    /// Panics if the module has no feature, as the C++ `CHECK` does.
    pub fn get_feature_name(&self) -> &'static str {
        match self.feature {
            Some(feature) => feature.name,
            None => panic!("WhatsNewModule::GetFeatureName called without a feature"),
        }
    }

    /// `WhatsNewModule::GetCustomization()`: the customization parameter of
    /// the feature, or an empty string when there is none or no feature.
    pub fn get_customization(&self, features: &FeatureList) -> String {
        match self.feature {
            Some(feature) => features
                .param(feature, K_CUSTOMIZATION_PARAM)
                .unwrap_or("")
                .to_owned(),
            None => String::new(),
        }
    }
}

/// `WhatsNewEdition`: a whole What's New page with content for one feature or
/// set of features. An edition is always tied to a feature.
#[derive(Clone, Debug, PartialEq)]
pub struct WhatsNewEdition {
    feature: &'static Feature,
    unique_name: String,
    browser_commands: Vec<BrowserCommand>,
}

impl WhatsNewEdition {
    /// `WhatsNewEdition(const base::Feature&, std::string owner,
    /// std::vector<BrowserCommand>)`. The owner is not stored, as in C++.
    pub fn new(
        feature: &'static Feature,
        _owner: &str,
        browser_commands: Vec<BrowserCommand>,
    ) -> Self {
        Self {
            feature,
            unique_name: feature.name.to_owned(),
            browser_commands,
        }
    }

    /// `WhatsNewEdition::browser_commands()`.
    pub fn browser_commands(&self) -> &[BrowserCommand] {
        &self.browser_commands
    }

    /// `WhatsNewEdition::IsFeatureEnabled()`.
    pub fn is_feature_enabled(&self, features: &FeatureList) -> bool {
        features.is_enabled(self.feature)
    }

    /// `WhatsNewEdition::GetFeatureName()`.
    pub fn get_feature_name(&self) -> &'static str {
        self.feature.name
    }

    /// `WhatsNewEdition::unique_name()`.
    pub fn unique_name(&self) -> &str {
        &self.unique_name
    }

    /// `WhatsNewEdition::GetCustomization()`.
    pub fn get_customization(&self, features: &FeatureList) -> String {
        features
            .param(self.feature, K_CUSTOMIZATION_PARAM)
            .unwrap_or("")
            .to_owned()
    }

    /// `WhatsNewEdition::GetSurvey()`: the survey override, or `None` when the
    /// parameter is empty or not set.
    pub fn get_survey(&self, features: &FeatureList) -> Option<String> {
        match features.param(self.feature, K_SURVEY_PARAM) {
            None | Some("") => None,
            Some(survey) => Some(survey.to_owned()),
        }
    }
}

/// `WhatsNewRegistry`: the modules and editions that the What's New page
/// shows, customized to the features that the user has enabled.
///
/// The methods that change the stored data take `&mut self`, because the
/// registry owns its storage service.
pub struct WhatsNewRegistry {
    storage_service: Box<dyn WhatsNewStorageService>,
    modules: BTreeMap<String, WhatsNewModule>,
    editions: BTreeMap<String, WhatsNewEdition>,
    version_override: Option<i32>,
}

impl WhatsNewRegistry {
    /// `WhatsNewRegistry(std::unique_ptr<WhatsNewStorageService>)`.
    pub fn new(storage_service: Box<dyn WhatsNewStorageService>) -> Self {
        Self {
            storage_service,
            modules: BTreeMap::new(),
            editions: BTreeMap::new(),
            version_override: None,
        }
    }

    /// `WhatsNewRegistry::RegisterModule()`. A module with an enabled feature
    /// is added to the storage's ordered list of enabled modules.
    ///
    /// # Panics
    ///
    /// Panics if a module with the same unique name is already registered.
    pub fn register_module(&mut self, module: WhatsNewModule, features: &FeatureList) {
        assert!(
            !self.modules.contains_key(module.unique_name()),
            "module registered twice"
        );
        if module.has_feature() && module.is_feature_enabled(features) {
            self.storage_service
                .set_module_enabled(module.get_feature_name());
        }
        self.modules.insert(module.unique_name().to_owned(), module);
    }

    /// `WhatsNewRegistry::RegisterEdition()`.
    ///
    /// # Panics
    ///
    /// Panics if an edition with the same unique name is already registered.
    pub fn register_edition(&mut self, edition: WhatsNewEdition) {
        assert!(
            !self.editions.contains_key(edition.unique_name()),
            "edition registered twice"
        );
        self.editions
            .insert(edition.unique_name().to_owned(), edition);
    }

    /// `WhatsNewRegistry::GetActiveCommands()`: the commands of the active
    /// modules, then those of the enabled editions.
    pub fn get_active_commands(&self, features: &FeatureList) -> Vec<BrowserCommand> {
        let mut commands = Vec::new();
        for module in self.modules.values() {
            if let Some(command) = module.browser_command() {
                // Modules without a feature are default-enabled.
                let module_is_default_enabled = !module.has_feature();
                // If the module is tied to a feature, ensure the feature is
                // available.
                let module_is_available =
                    module.has_active_feature(features) || module.has_rolled_feature();
                if module_is_default_enabled || module_is_available {
                    commands.push(command);
                }
            }
        }
        for edition in self.editions.values() {
            // The only requirement for an edition to show is that it is enabled.
            if edition.is_feature_enabled(features) {
                commands.extend_from_slice(edition.browser_commands());
            }
        }
        commands
    }

    /// `WhatsNewRegistry::GetActiveFeatureNames()`: the features to send to
    /// the server-side router. Editions come first, then the active modules in
    /// their stored order. At most 15 names are returned.
    pub fn get_active_feature_names(&self, features: &FeatureList) -> Vec<&str> {
        let mut feature_names: Vec<&str> = Vec::new();

        // Check if the current version is used for an edition.
        if let Some(current_edition_name) = self.storage_service.find_edition_for_current_version()
        {
            // An edition is tied to this milestone. Request this edition again.
            feature_names.push(current_edition_name);
        } else if !self
            .storage_service
            .was_version_page_used_for_current_milestone()
        {
            // Only request other unused editions if no other page was shown
            // during this milestone (version page or other edition page).
            for edition in self.editions.values() {
                if edition.is_feature_enabled(features)
                    && feature_names.len() < K_REQUEST_ENTROPY_LIMIT
                    && !self
                        .storage_service
                        .is_used_edition(edition.get_feature_name())
                {
                    feature_names.push(edition.get_feature_name());
                }
            }
        }

        // Add modules based on the ordered list.
        for module_name in stored_names(self.storage_service.read_module_data()) {
            if feature_names.len() >= K_REQUEST_ENTROPY_LIMIT {
                break;
            }
            if let Some(module) = self.modules.get(module_name) {
                if module.has_active_feature(features) {
                    feature_names.push(module.get_feature_name());
                }
            }
        }

        feature_names
    }

    /// `WhatsNewRegistry::GetRolledFeatureNames()`: the modules whose feature
    /// is enabled by default, in their stored order. At most 15 names.
    pub fn get_rolled_feature_names(&self) -> Vec<&str> {
        let mut feature_names: Vec<&str> = Vec::new();
        for module_name in stored_names(self.storage_service.read_module_data()) {
            if feature_names.len() >= K_REQUEST_ENTROPY_LIMIT {
                break;
            }
            if let Some(module) = self.modules.get(module_name) {
                if module.has_rolled_feature() {
                    feature_names.push(module.get_feature_name());
                }
            }
        }
        feature_names
    }

    /// `WhatsNewRegistry::GetCustomizations()`: the non-empty customizations
    /// of the available modules, then those of the enabled editions.
    pub fn get_customizations(&self, features: &FeatureList) -> Vec<String> {
        let mut customizations = Vec::new();
        for module_name in stored_names(self.storage_service.read_module_data()) {
            if let Some(module) = self.modules.get(module_name) {
                // Modules without a feature are default-enabled.
                let module_is_default_enabled = !module.has_feature();
                // If the module is tied to a feature, ensure the feature is
                // available.
                let module_is_available =
                    module.has_active_feature(features) || module.has_rolled_feature();
                if module_is_default_enabled || module_is_available {
                    let customization = module.get_customization(features);
                    if !customization.is_empty() {
                        customizations.push(customization);
                    }
                }
            }
        }
        for edition in self.editions.values() {
            // The only requirement for an edition to show is that it is enabled.
            if edition.is_feature_enabled(features) {
                let customization = edition.get_customization(features);
                if !customization.is_empty() {
                    customizations.push(customization);
                }
            }
        }
        customizations
    }

    /// `WhatsNewRegistry::GetActiveEditionSurvey()`: the survey of the edition
    /// for the current version. Otherwise the survey of the first enabled edition
    /// that is not used yet and has one.
    pub fn get_active_edition_survey(&self, features: &FeatureList) -> Option<String> {
        // Check if the current version is used for an edition.
        if let Some(current_edition_name) = self.storage_service.find_edition_for_current_version()
        {
            return self
                .editions
                .get(current_edition_name)
                .and_then(|edition| edition.get_survey(features));
        }
        // Only request other unused editions if there was not one shown during
        // this version.
        for edition in self.editions.values() {
            if edition.is_feature_enabled(features)
                && !self
                    .storage_service
                    .is_used_edition(edition.get_feature_name())
            {
                if let Some(survey) = edition.get_survey(features) {
                    return Some(survey);
                }
            }
        }
        None
    }

    /// `WhatsNewRegistry::SetEditionUsed()`. Does nothing for an edition that
    /// is not registered.
    pub fn set_edition_used(&mut self, edition_name: &str) {
        if self.editions.contains_key(edition_name) {
            self.storage_service.set_edition_used(edition_name);
        }
    }

    /// `WhatsNewRegistry::SetVersionUsed()`.
    pub fn set_version_used(&mut self) {
        self.storage_service.set_version_used();
    }

    /// `WhatsNewRegistry::ClearUnregisteredModules()`: clears the stored
    /// modules that are not registered.
    pub fn clear_unregistered_modules(&mut self) {
        let modules_to_clear: BTreeSet<String> =
            stored_names(self.storage_service.read_module_data())
                .filter(|name| !self.modules.contains_key(*name))
                .map(str::to_owned)
                .collect();
        self.storage_service.clear_modules(modules_to_clear);
    }

    /// `WhatsNewRegistry::ClearUnregisteredEditions()`: clears the stored
    /// editions that are not registered.
    pub fn clear_unregistered_editions(&mut self) {
        let editions_to_clear: BTreeSet<String> = self
            .storage_service
            .read_edition_data()
            .keys()
            .filter(|name| !self.editions.contains_key(name.as_str()))
            .cloned()
            .collect();
        self.storage_service.clear_editions(editions_to_clear);
    }

    /// `WhatsNewRegistry::ResetData()`: resets all stored data, for manual
    /// testing.
    pub fn reset_data(&mut self) {
        self.storage_service.reset();
    }

    /// `WhatsNewRegistry::ClearModuleData()`.
    pub fn clear_module_data(&mut self, module_name: &str) {
        self.storage_service
            .clear_modules(BTreeSet::from([module_name.to_owned()]));
    }

    /// `WhatsNewRegistry::ClearEditionData()`.
    pub fn clear_edition_data(&mut self, edition_name: &str) {
        self.storage_service
            .clear_editions(BTreeSet::from([edition_name.to_owned()]));
    }

    /// `WhatsNewRegistry::version_override()`: the version of the page to
    /// request, if it is overridden.
    pub fn version_override(&self) -> Option<i32> {
        self.version_override
    }

    /// `WhatsNewRegistry::set_version_override()`.
    pub fn set_version_override(&mut self, version: i32) {
        self.version_override = Some(version);
    }

    /// `WhatsNewRegistry::storage_service()`.
    pub fn storage_service(&self) -> &dyn WhatsNewStorageService {
        self.storage_service.as_ref()
    }

    /// `WhatsNewRegistry::modules()`, in order of unique name.
    pub fn modules(&self) -> &BTreeMap<String, WhatsNewModule> {
        &self.modules
    }

    /// `WhatsNewRegistry::editions()`, in order of unique name.
    pub fn editions(&self) -> &BTreeMap<String, WhatsNewEdition> {
        &self.editions
    }

    /// `WhatsNewRegistry::GetMutableStorageServiceForTesting()`.
    pub fn get_mutable_storage_service_for_testing(&mut self) -> &mut dyn WhatsNewStorageService {
        self.storage_service.as_mut()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::whats_new_storage_service::WhatsNewStorageService;
    use chromium_base::value::Dict;
    use std::cell::RefCell;
    use std::rc::Rc;

    // Modules.
    // Enabled through the feature list.
    static K_TEST_MODULE_ENABLED: Feature = Feature {
        name: "TestModuleEnabled",
        enabled_by_default: false,
    };
    // Disabled through the feature list.
    static K_TEST_MODULE_DISABLED: Feature = Feature {
        name: "TestModuleDisabled",
        enabled_by_default: false,
    };
    // Enabled by default.
    static K_TEST_MODULE_ENABLED_BY_DEFAULT: Feature = Feature {
        name: "TestModuleEnabledByDefault",
        enabled_by_default: true,
    };
    // Disabled by default.
    static K_TEST_MODULE_DISABLED_BY_DEFAULT: Feature = Feature {
        name: "TestModuleDisabledByDefault",
        enabled_by_default: false,
    };

    // Editions.
    // Enabled through the feature list.
    static K_TEST_EDITION_ENABLED1: Feature = Feature {
        name: "TestEditionEnabled1",
        enabled_by_default: false,
    };
    // Enabled through the feature list.
    static K_TEST_EDITION_ENABLED2: Feature = Feature {
        name: "TestEditionEnabled2",
        enabled_by_default: false,
    };
    // Enabled by default.
    static K_TEST_EDITION_ENABLED_BY_DEFAULT: Feature = Feature {
        name: "TestEditionEnabledByDefault",
        enabled_by_default: true,
    };
    // Disabled by default.
    static K_TEST_EDITION_DISABLED: Feature = Feature {
        name: "TestEditionDisabled",
        enabled_by_default: false,
    };

    /// What the fake storage was asked to do, and how often it was read.
    #[derive(Default)]
    struct Log {
        enabled_modules: Vec<String>,
        used_editions: Vec<String>,
        cleared_modules: Vec<BTreeSet<String>>,
        cleared_editions: Vec<BTreeSet<String>>,
        resets: usize,
        module_reads: usize,
        edition_reads: usize,
        find_edition_calls: usize,
    }

    /// A storage service with fixed answers, which records its mutations.
    struct FakeStorage {
        log: Rc<RefCell<Log>>,
        module_data: List,
        edition_data: Dict,
        edition_for_version: Option<String>,
        version_page_used: bool,
        is_used_edition: bool,
    }

    impl FakeStorage {
        fn new(log: Rc<RefCell<Log>>, module_data: List, edition_data: Dict) -> Self {
            Self {
                log,
                module_data,
                edition_data,
                edition_for_version: None,
                version_page_used: false,
                is_used_edition: false,
            }
        }
    }

    impl WhatsNewStorageService for FakeStorage {
        fn read_module_data(&self) -> &List {
            self.log.borrow_mut().module_reads += 1;
            &self.module_data
        }
        fn read_edition_data(&self) -> &Dict {
            self.log.borrow_mut().edition_reads += 1;
            &self.edition_data
        }
        fn read_version_data(&self) -> Option<i32> {
            None
        }
        fn get_used_version(&self, _edition_name: &str) -> Option<i32> {
            None
        }
        fn find_edition_for_current_version(&self) -> Option<&str> {
            self.log.borrow_mut().find_edition_calls += 1;
            self.edition_for_version.as_deref()
        }
        fn get_module_queue_position(&self, _module_name: &str) -> i32 {
            -1
        }
        fn is_used_edition(&self, _edition_name: &str) -> bool {
            self.is_used_edition
        }
        fn was_version_page_used_for_current_milestone(&self) -> bool {
            self.version_page_used
        }
        fn set_module_enabled(&mut self, module_name: &str) {
            self.log
                .borrow_mut()
                .enabled_modules
                .push(module_name.to_owned());
        }
        fn set_edition_used(&mut self, edition_name: &str) {
            self.log
                .borrow_mut()
                .used_editions
                .push(edition_name.to_owned());
        }
        fn set_version_used(&mut self) {}
        fn clear_modules(&mut self, modules_to_clear: BTreeSet<String>) {
            self.log.borrow_mut().cleared_modules.push(modules_to_clear);
        }
        fn clear_editions(&mut self, editions_to_clear: BTreeSet<String>) {
            self.log
                .borrow_mut()
                .cleared_editions
                .push(editions_to_clear);
        }
        fn reset(&mut self) {
            self.log.borrow_mut().resets += 1;
        }
    }

    /// `SetUp()` of the fixture: these features are enabled through the list,
    /// and one is disabled.
    fn test_features() -> FeatureList {
        let mut features = FeatureList::default();
        features.set_enabled(&K_TEST_MODULE_ENABLED, true);
        features.set_enabled(&K_TEST_EDITION_ENABLED1, true);
        features.set_enabled(&K_TEST_EDITION_ENABLED2, true);
        features.set_enabled(&K_TEST_MODULE_DISABLED, false);
        features
    }

    /// `stored_enabled_modules_` of the fixture, in the order that the modules
    /// are registered.
    fn stored_enabled_modules() -> List {
        vec![
            Value::from("TestModuleEnabled"),
            Value::from("TestModuleEnabledByDefault"),
        ]
    }

    /// `stored_used_editions_` of the fixture.
    fn stored_used_editions() -> Dict {
        Dict::from([("TestOldUnregisteredEdition".to_owned(), Value::Int(100))])
    }

    struct Fixture {
        features: FeatureList,
        registry: WhatsNewRegistry,
    }

    /// `CreateRegistry` and `RegisterModules`: the storage is created with the
    /// fixture data, and the five modules are registered.
    fn create_with_modules(storage: FakeStorage, log: Rc<RefCell<Log>>) -> Fixture {
        let features = test_features();
        let mut registry = WhatsNewRegistry::new(Box::new(storage));
        registry.register_module(
            WhatsNewModule::new(
                &K_TEST_MODULE_ENABLED,
                "",
                Some(BrowserCommand::NoOpCommand),
            ),
            &features,
        );
        registry.register_module(
            WhatsNewModule::new(&K_TEST_MODULE_DISABLED, "", Some(BrowserCommand::MIN_VALUE)),
            &features,
        );
        registry.register_module(
            WhatsNewModule::new(&K_TEST_MODULE_ENABLED_BY_DEFAULT, "", None),
            &features,
        );
        registry.register_module(
            WhatsNewModule::new(&K_TEST_MODULE_DISABLED_BY_DEFAULT, "", None),
            &features,
        );
        registry.register_module(
            WhatsNewModule::new_default_enabled("", "", Some(BrowserCommand::UnknownCommand)),
            &features,
        );
        // Each module with an enabled feature is stored once, in order.
        assert_eq!(
            log.borrow().enabled_modules,
            vec![
                "TestModuleEnabled".to_owned(),
                "TestModuleEnabledByDefault".to_owned()
            ]
        );
        Fixture { features, registry }
    }

    /// `RegisterModulesAndEditions`.
    fn create_with_modules_and_editions(storage: FakeStorage, log: Rc<RefCell<Log>>) -> Fixture {
        let mut fixture = create_with_modules(storage, log);
        let registry = &mut fixture.registry;
        registry.register_edition(WhatsNewEdition::new(
            &K_TEST_EDITION_ENABLED1,
            "",
            vec![
                BrowserCommand::OpenAiSettings,
                BrowserCommand::OpenSafetyCheck,
            ],
        ));
        registry.register_edition(WhatsNewEdition::new(&K_TEST_EDITION_ENABLED2, "", vec![]));
        registry.register_edition(WhatsNewEdition::new(
            &K_TEST_EDITION_ENABLED_BY_DEFAULT,
            "",
            vec![],
        ));
        registry.register_edition(WhatsNewEdition::new(&K_TEST_EDITION_DISABLED, "", vec![]));
        fixture
    }

    fn storage(log: &Rc<RefCell<Log>>, module_data: List) -> FakeStorage {
        FakeStorage::new(Rc::clone(log), module_data, Dict::new())
    }

    #[test]
    fn commands_are_active_for_enabled_features() {
        let log = Rc::new(RefCell::new(Log::default()));
        let fixture = create_with_modules(storage(&log, stored_enabled_modules()), log);

        let active_commands = fixture.registry.get_active_commands(&fixture.features);
        assert_eq!(active_commands.len(), 2);
        assert!(active_commands.contains(&BrowserCommand::NoOpCommand));
        assert!(active_commands.contains(&BrowserCommand::UnknownCommand));
    }

    #[test]
    fn commands_are_active_for_enabled_modules_and_editions() {
        let log = Rc::new(RefCell::new(Log::default()));
        let fixture =
            create_with_modules_and_editions(storage(&log, stored_enabled_modules()), log);

        let active_commands = fixture.registry.get_active_commands(&fixture.features);
        assert_eq!(active_commands.len(), 4);
        assert!(active_commands.contains(&BrowserCommand::NoOpCommand));
        assert!(active_commands.contains(&BrowserCommand::UnknownCommand));
        assert!(active_commands.contains(&BrowserCommand::OpenAiSettings));
        assert!(active_commands.contains(&BrowserCommand::OpenSafetyCheck));
    }

    #[test]
    fn find_modules_for_active_features() {
        let log = Rc::new(RefCell::new(Log::default()));
        let fixture = create_with_modules(storage(&log, stored_enabled_modules()), Rc::clone(&log));

        let active_features = fixture.registry.get_active_feature_names(&fixture.features);
        assert_eq!(active_features, vec!["TestModuleEnabled"]);
        assert_eq!(log.borrow().find_edition_calls, 1);
        assert_eq!(log.borrow().module_reads, 1);
    }

    #[test]
    fn find_modules_for_active_features_with_editions() {
        let log = Rc::new(RefCell::new(Log::default()));
        let fixture = create_with_modules_and_editions(
            storage(&log, stored_enabled_modules()),
            Rc::clone(&log),
        );

        let active_features = fixture.registry.get_active_feature_names(&fixture.features);
        // Editions appear first, in order of their names.
        assert_eq!(
            active_features,
            vec![
                "TestEditionEnabled1",
                "TestEditionEnabled2",
                "TestEditionEnabledByDefault",
                // Modules appear last.
                "TestModuleEnabled",
            ]
        );
    }

    #[test]
    fn ignores_editions_when_version_was_used() {
        let log = Rc::new(RefCell::new(Log::default()));
        let mut storage = storage(&log, stored_enabled_modules());
        // The version page is marked as used for this milestone.
        storage.version_page_used = true;
        let fixture = create_with_modules_and_editions(storage, log);

        let active_features = fixture.registry.get_active_feature_names(&fixture.features);
        // Only modules appear.
        assert_eq!(active_features, vec!["TestModuleEnabled"]);
    }

    #[test]
    fn find_modules_for_active_features_with_used_edition() {
        let log = Rc::new(RefCell::new(Log::default()));
        let mut storage = storage(&log, stored_enabled_modules());
        // Used for the current version.
        storage.edition_for_version = Some("TestEditionEnabled1".to_owned());
        let fixture = create_with_modules_and_editions(storage, Rc::clone(&log));

        let active_features = fixture.registry.get_active_feature_names(&fixture.features);
        // The used edition appears first, and no other editions are added.
        assert_eq!(
            active_features,
            vec!["TestEditionEnabled1", "TestModuleEnabled"]
        );
        assert_eq!(log.borrow().find_edition_calls, 1);
        assert_eq!(log.borrow().module_reads, 1);
    }

    #[test]
    fn find_modules_for_rolled_features() {
        let log = Rc::new(RefCell::new(Log::default()));
        let fixture = create_with_modules(storage(&log, stored_enabled_modules()), Rc::clone(&log));

        let rolled_features = fixture.registry.get_rolled_feature_names();
        assert_eq!(rolled_features, vec!["TestModuleEnabledByDefault"]);
        assert_eq!(log.borrow().module_reads, 1);
    }

    #[test]
    fn set_edition_used() {
        let log = Rc::new(RefCell::new(Log::default()));
        let mut fixture = create_with_modules_and_editions(
            storage(&log, stored_enabled_modules()),
            Rc::clone(&log),
        );

        fixture.registry.set_edition_used("TestEditionEnabled1");
        assert_eq!(log.borrow().used_editions, vec!["TestEditionEnabled1"]);
    }

    #[test]
    fn set_edition_used_ignores_unregistered_edition() {
        let log = Rc::new(RefCell::new(Log::default()));
        let mut fixture = create_with_modules_and_editions(
            storage(&log, stored_enabled_modules()),
            Rc::clone(&log),
        );

        fixture.registry.set_edition_used("TestEditionDoesNotExist");
        assert!(log.borrow().used_editions.is_empty());
    }

    #[test]
    fn clear_unregistered_modules() {
        let log = Rc::new(RefCell::new(Log::default()));
        // Add an unregistered module to the stored data.
        let mut modules = stored_enabled_modules();
        modules.push(Value::from("TestModuleDoesNotExist"));
        let mut fixture = create_with_modules(storage(&log, modules), Rc::clone(&log));

        fixture.registry.clear_unregistered_modules();
        assert_eq!(
            log.borrow().cleared_modules,
            vec![BTreeSet::from(["TestModuleDoesNotExist".to_owned()])]
        );
        assert_eq!(log.borrow().module_reads, 1);
    }

    #[test]
    fn clear_unregistered_editions() {
        let log = Rc::new(RefCell::new(Log::default()));
        let storage = FakeStorage::new(
            Rc::clone(&log),
            stored_enabled_modules(),
            stored_used_editions(),
        );
        let mut fixture = create_with_modules(storage, Rc::clone(&log));

        fixture.registry.clear_unregistered_editions();
        assert_eq!(
            log.borrow().cleared_editions,
            vec![BTreeSet::from(["TestOldUnregisteredEdition".to_owned()])]
        );
        assert_eq!(log.borrow().edition_reads, 1);
    }

    #[test]
    fn reset_storage_service() {
        let log = Rc::new(RefCell::new(Log::default()));
        let mut fixture =
            create_with_modules(storage(&log, stored_enabled_modules()), Rc::clone(&log));

        fixture.registry.reset_data();
        assert_eq!(log.borrow().resets, 1);
    }

    #[test]
    fn clear_module_data() {
        let log = Rc::new(RefCell::new(Log::default()));
        let mut fixture =
            create_with_modules(storage(&log, stored_enabled_modules()), Rc::clone(&log));

        fixture.registry.clear_module_data("TestModule");
        assert_eq!(
            log.borrow().cleared_modules,
            vec![BTreeSet::from(["TestModule".to_owned()])]
        );
    }

    #[test]
    fn clear_edition_data() {
        let log = Rc::new(RefCell::new(Log::default()));
        let mut fixture =
            create_with_modules(storage(&log, stored_enabled_modules()), Rc::clone(&log));

        fixture.registry.clear_edition_data("TestEdition");
        assert_eq!(
            log.borrow().cleared_editions,
            vec![BTreeSet::from(["TestEdition".to_owned()])]
        );
    }

    #[test]
    fn version_override() {
        let log = Rc::new(RefCell::new(Log::default()));
        let mut fixture = create_with_modules(storage(&log, stored_enabled_modules()), log);

        assert_eq!(fixture.registry.version_override(), None);

        let value = 100;
        fixture.registry.set_version_override(value);
        assert_eq!(fixture.registry.version_override(), Some(value));
    }

    // Features of the feature-parameter tests.
    // Enabled through the feature list.
    static K_TEST_MODULE_ENABLED1: Feature = Feature {
        name: "TestModuleEnabled1",
        enabled_by_default: false,
    };
    // Enabled through the feature list.
    static K_TEST_MODULE_ENABLED2: Feature = Feature {
        name: "TestModuleEnabled2",
        enabled_by_default: false,
    };
    // Disabled by default.
    static K_TEST_EDITION_ENABLED: Feature = Feature {
        name: "TestEditionEnabled",
        enabled_by_default: false,
    };
    // Enabled by default.
    static K_TEST_MODULE_ENABLED3: Feature = Feature {
        name: "TestModuleEnabled3",
        enabled_by_default: true,
    };

    /// `base::GetFieldTrialParamValueByFeature(feature, kCustomizationParam)`.
    fn customization_of(features: &FeatureList, feature: &'static Feature) -> String {
        WhatsNewModule::new(feature, "", None).get_customization(features)
    }

    /// `CreateRegistry()` of the feature-parameter fixture: registers three
    /// modules and one edition, and checks that the three modules whose features
    /// are enabled are stored.
    fn create_feature_param_registry(features: &FeatureList) -> WhatsNewRegistry {
        let log = Rc::new(RefCell::new(Log::default()));
        let module_data = vec![
            Value::from("TestModuleEnabled1"),
            Value::from("TestModuleEnabled2"),
            Value::from("TestModuleEnabled3"),
        ];
        let storage = FakeStorage::new(Rc::clone(&log), module_data, Dict::new());
        let mut registry = WhatsNewRegistry::new(Box::new(storage));
        registry.register_module(
            WhatsNewModule::new(&K_TEST_MODULE_ENABLED1, "", None),
            features,
        );
        registry.register_module(
            WhatsNewModule::new(&K_TEST_MODULE_ENABLED2, "", None),
            features,
        );
        registry.register_module(
            WhatsNewModule::new(&K_TEST_MODULE_ENABLED3, "", None),
            features,
        );
        registry.register_edition(WhatsNewEdition::new(&K_TEST_EDITION_ENABLED, "", vec![]));
        assert_eq!(log.borrow().enabled_modules.len(), 3);
        registry
    }

    #[test]
    fn feature_without_customization() {
        let mut features = FeatureList::default();
        features.set_enabled(&K_TEST_MODULE_ENABLED1, true);
        features.set_enabled(&K_TEST_MODULE_ENABLED2, true);
        let registry = create_feature_param_registry(&features);

        assert_eq!(customization_of(&features, &K_TEST_MODULE_ENABLED1), "");
        assert_eq!(customization_of(&features, &K_TEST_MODULE_ENABLED2), "");
        assert!(registry.get_customizations(&features).is_empty());
    }

    #[test]
    fn feature_with_customization() {
        let mut features = FeatureList::default();
        features.set_enabled(&K_TEST_MODULE_ENABLED1, true);
        features.set_param(&K_TEST_MODULE_ENABLED1, K_CUSTOMIZATION_PARAM, "hello");
        features.set_enabled(&K_TEST_MODULE_ENABLED2, true);
        let registry = create_feature_param_registry(&features);

        assert_eq!(
            customization_of(&features, &K_TEST_MODULE_ENABLED1),
            "hello"
        );
        assert_eq!(customization_of(&features, &K_TEST_MODULE_ENABLED2), "");
        assert_eq!(
            registry.get_customizations(&features),
            vec!["hello".to_owned()]
        );
    }

    #[test]
    fn multiple_features_with_customizations() {
        let mut features = FeatureList::default();
        features.set_enabled(&K_TEST_MODULE_ENABLED1, true);
        features.set_param(&K_TEST_MODULE_ENABLED1, K_CUSTOMIZATION_PARAM, "hello");
        features.set_enabled(&K_TEST_MODULE_ENABLED2, true);
        features.set_param(&K_TEST_MODULE_ENABLED2, K_CUSTOMIZATION_PARAM, "goodbye");
        let registry = create_feature_param_registry(&features);

        assert_eq!(
            customization_of(&features, &K_TEST_MODULE_ENABLED1),
            "hello"
        );
        assert_eq!(
            customization_of(&features, &K_TEST_MODULE_ENABLED2),
            "goodbye"
        );
        assert_eq!(
            registry.get_customizations(&features),
            vec!["hello".to_owned(), "goodbye".to_owned()]
        );
    }

    #[test]
    fn feature_without_survey() {
        let mut features = FeatureList::default();
        features.set_enabled(&K_TEST_MODULE_ENABLED1, true);
        features.set_enabled(&K_TEST_MODULE_ENABLED2, true);
        let registry = create_feature_param_registry(&features);

        let edition = registry.editions().get("TestEditionEnabled");
        assert!(edition.is_some());
        let survey_param = edition.and_then(|edition| edition.get_survey(&features));
        assert_eq!(survey_param, None);
        assert_eq!(registry.get_active_edition_survey(&features), None);
    }

    #[test]
    fn feature_with_survey() {
        let mut features = FeatureList::default();
        features.set_enabled(&K_TEST_MODULE_ENABLED1, true);
        features.set_enabled(&K_TEST_MODULE_ENABLED2, true);
        features.set_enabled(&K_TEST_EDITION_ENABLED, true);
        features.set_param(&K_TEST_EDITION_ENABLED, K_SURVEY_PARAM, "hello");
        let registry = create_feature_param_registry(&features);

        let edition = registry.editions().get("TestEditionEnabled");
        let survey_param = edition.and_then(|edition| edition.get_survey(&features));
        assert_eq!(survey_param.as_deref(), Some("hello"));
        assert_eq!(
            registry.get_active_edition_survey(&features).as_deref(),
            Some("hello")
        );
    }
}
