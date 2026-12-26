// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/model_execution/manifest_broker/manifest.h`
//! and `.cc`.
//!
//! Differences from the C++:
//! - The process-wide `base::FeatureList` is passed in as `features`, and the
//!   histograms as `histograms`. The Chrome version, which C++ reads from
//!   `version_info::GetVersion()`, is the `chrome_version` argument of
//!   [`Manifest::create`].
//! - The overloads of `GetRequiredAssets` are two methods:
//!   [`Manifest::get_required_assets`] for one use case, and
//!   [`Manifest::get_required_assets_for_use_cases`] for several.
//! - [`Manifest::load`] runs its read and its reply on the given [`TaskQueue`].
//!   The reply runs as a task of that queue, which stands for the calling
//!   sequence.
//! - The `Asset` and `Recipe` ids are `String`s, which hold the bytes of the
//!   protocol buffer strings. The proto is decoded as UTF-8, so an id that is
//!   not UTF-8 is a parse error.
//! - `base::ToString(DeviceCategory)` is [`std::fmt::Display`].

use crate::version_wildcard::{compare_to_wildcard_string, is_valid_wildcard_string};
use chromium_base::feature::{Feature, FeatureList, FeatureParam};
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_proto::components::optimization_guide::proto::manifest as pb;
use chromium_proto::wire::Message;
use components_optimization_guide_s1::on_device_model_names::{
    convert_component_key_to_enum, OnDeviceBaseModel, OnDeviceModelCategory,
};
use components_update_client_s1::version::Version;
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// `kOnDeviceWebSpeechPolisherModel`. The feature name is the identifier
/// without its `k`, as `BASE_FEATURE` gives it.
pub static ON_DEVICE_WEB_SPEECH_POLISHER_MODEL: Feature = Feature {
    name: "OnDeviceWebSpeechPolisherModel",
    enabled_by_default: false,
};

/// `kOnDeviceModelQuarantine`.
pub static ON_DEVICE_MODEL_QUARANTINE: Feature = Feature {
    name: "OnDeviceModelQuarantine",
    enabled_by_default: false,
};

/// `kOnDeviceModelQuarantineSolutionRecipeIds`, the `solution_recipe_ids`
/// parameter of the quarantine feature.
static ON_DEVICE_MODEL_QUARANTINE_SOLUTION_RECIPE_IDS: FeatureParam<&'static str> = FeatureParam {
    feature: &ON_DEVICE_MODEL_QUARANTINE,
    name: "solution_recipe_ids",
    default: "",
};

/// `kManifestAssetName`: the asset that holds the manifest and its configs.
pub const K_MANIFEST_ASSET_NAME: &str = "manifest";

/// `kManifestFileName`.
pub const K_MANIFEST_FILE_NAME: &str = "manifest.binarypb";

/// The histogram of the reasons a prompt template override is skipped.
const PROMPT_TEMPLATE_OVERRIDE_SKIP_REASON_HISTOGRAM: &str =
    "OnDeviceModel.PromptTemplate.ManifestOverrideSkipReason";

/// `optimization_guide::DeviceCategory`. The numbers are the C++ values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DeviceCategory {
    GpuHighTier = 1,
    GpuLowTier = 2,
    Cpu = 3,
}

impl fmt::Display for DeviceCategory {
    /// `operator<<(std::ostream&, DeviceCategory)`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            DeviceCategory::GpuHighTier => "gpu_high_tier",
            DeviceCategory::GpuLowTier => "gpu_low_tier",
            DeviceCategory::Cpu => "cpu",
        })
    }
}

/// `Manifest::ParseError`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ParseError {
    FileNotFound,
    ProtoParseError,
    DuplicateIdentifier,
    MissingIdentifier,
    ConflictingComponent,
    InvalidUiMetadata,
    InvalidTargetVersion,
}

/// `Manifest::UninstallReason`. The numbers are the C++ values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum UninstallReason {
    Unknown = 0,
    InsufficientDisk = 1,
    DisallowedByPolicy = 2,
    DeviceNotCapable = 3,
    // 4 is obsolete: load errors no longer uninstall assets.
    DisallowedByUser = 5,
    Obsolete = 6,
    Evicted = 7,
    UserRequested = 8,
    InterruptedUninstallOrInvalidDir = 9,
    TargetVersionChanged = 10,
    IncompleteDownload = 11,
}

impl UninstallReason {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::IncompleteDownload;
}

/// `Manifest::PromptTemplateOverrideSkipReason`. The numbers are the C++ values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum PromptTemplateOverrideSkipReason {
    MissingMinVersion = 0,
    MalformedBounds = 1,
    InvertedBounds = 2,
    EmptyTemplateId = 3,
    InvalidRelativePath = 4,
    UnsupportedAssetId = 5,
}

impl PromptTemplateOverrideSkipReason {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::UnsupportedAssetId;
}

/// `optimization_guide::ManifestUiMetadata`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManifestUiMetadata {
    pub category: OnDeviceModelCategory,
    pub display_name: String,
}

/// `optimization_guide::Manifest`.
#[derive(Clone, Debug)]
pub struct Manifest {
    directory: PathBuf,
    /// The manifest content narrowed down to what is relevant for the device
    /// category.
    device_category_config: pb::DeviceCategoryConfig,
    recipes: pb::Recipes,
    assets: pb::Assets,
    /// From the public key of an asset to its id.
    asset_id_by_public_key: HashMap<String, String>,
    /// The required assets of each solution in `recipes`.
    required_assets_by_solution: HashMap<String, HashSet<String>>,
    /// The reason to give for uninstalling an asset not listed in this manifest.
    uninstall_reason: UninstallReason,
}

impl Manifest {
    /// `Manifest::Create`. `chrome_version` is what `version_info::GetVersion()`
    /// gives in C++.
    pub fn create(
        directory: &Path,
        manifest: pb::Manifest,
        device_category: DeviceCategory,
        chrome_version: &Version,
        features: &FeatureList,
        histograms: &Histograms,
    ) -> Result<Manifest, ParseError> {
        create_internal(
            directory,
            manifest,
            device_category,
            chrome_version,
            features,
            histograms,
        )
    }

    /// `Manifest::CreateForTesting`. Same as [`Manifest::create`], with the version
    /// given by the test.
    pub fn create_for_testing(
        directory: &Path,
        manifest: pb::Manifest,
        device_category: DeviceCategory,
        chrome_version: &Version,
        features: &FeatureList,
        histograms: &Histograms,
    ) -> Result<Manifest, ParseError> {
        create_internal(
            directory,
            manifest,
            device_category,
            chrome_version,
            features,
            histograms,
        )
    }

    /// `Manifest::Load`. Reads and parses the manifest file of `directory` on
    /// `task_runner`, and then calls `callback` with the result, as a task of
    /// the same queue.
    pub fn load(
        task_runner: &TaskQueue,
        directory: PathBuf,
        device_category: DeviceCategory,
        chrome_version: Version,
        features: Rc<FeatureList>,
        histograms: Histograms,
        callback: Box<dyn FnOnce(Result<Manifest, ParseError>)>,
    ) {
        let reply_queue = task_runner.clone();
        task_runner.post(move || {
            let result = read_manifest_file(
                &directory,
                device_category,
                &chrome_version,
                &features,
                &histograms,
            );
            reply_queue.post(move || callback(result));
        });
    }

    /// The constructor of an empty manifest, which says that no recipe is
    /// supported and that every asset should be uninstalled for
    /// `uninstall_reason`.
    pub fn new(uninstall_reason: UninstallReason) -> Self {
        Self {
            directory: PathBuf::new(),
            device_category_config: pb::DeviceCategoryConfig::default(),
            recipes: pb::Recipes::default(),
            assets: pb::Assets::default(),
            asset_id_by_public_key: HashMap::new(),
            required_assets_by_solution: HashMap::new(),
            uninstall_reason,
        }
    }

    /// The constructor from the narrowed manifest, which computes the two maps.
    fn from_parts(
        directory: PathBuf,
        device_category_config: pb::DeviceCategoryConfig,
        recipes: pb::Recipes,
        assets: pb::Assets,
    ) -> Self {
        let asset_id_by_public_key = compute_asset_id_by_public_key(&assets);
        let required_assets_by_solution = compute_required_assets_by_solution(&recipes);
        Self {
            directory,
            device_category_config,
            recipes,
            assets,
            asset_id_by_public_key,
            required_assets_by_solution,
            uninstall_reason: UninstallReason::Obsolete,
        }
    }

    /// `HasAssets`: true if the manifest defines any assets.
    pub fn has_assets(&self) -> bool {
        !self.assets.on_demand_components.is_empty()
    }

    /// `uninstall_reason()`.
    pub fn uninstall_reason(&self) -> UninstallReason {
        self.uninstall_reason
    }

    /// `GetAssetById`: the component of the asset, if it is in the manifest.
    pub fn get_asset_by_id(&self, asset_id: &str) -> Option<&pb::OnDemandComponent> {
        self.assets.on_demand_components.get(asset_id)
    }

    /// `GetAssetByPublicKey`: the component with this public key, if any.
    pub fn get_asset_by_public_key(&self, public_key: &str) -> Option<&pb::OnDemandComponent> {
        let asset_id = self.asset_id_by_public_key.get(public_key)?;
        self.assets.on_demand_components.get(asset_id)
    }

    /// `GetUseCasesRequiringAsset`: the use cases of the device category that
    /// need `asset_id`.
    pub fn get_use_cases_requiring_asset(&self, asset_id: &str) -> Vec<String> {
        let mut use_cases = Vec::new();
        for (use_case_name, use_case_config) in &self.device_category_config.use_cases {
            let required = self
                .required_assets_by_solution
                .get(&use_case_config.solution_recipe_id);
            if required.is_some_and(|assets| assets.contains(asset_id)) {
                use_cases.push(use_case_name.clone());
            }
        }
        use_cases
    }

    /// `IsSolutionQuarantined`: true if the manifest quarantines the solution, or
    /// the quarantine feature does, through [`apply_quarantine_overrides`].
    pub fn is_solution_quarantined(&self, solution_id: &str) -> bool {
        self.recipes
            .solutions
            .get(solution_id)
            .is_some_and(|solution| {
                solution.serving_policy
                    == pb::SolutionRecipe_ServingPolicy::SERVING_POLICY_QUARANTINED
            })
    }

    /// `GetRequiredAssetsForSolution`: the assets of the solution, or `None` if
    /// the narrowed manifest does not define it.
    pub fn get_required_assets_for_solution(&self, solution_id: &str) -> Option<&HashSet<String>> {
        self.required_assets_by_solution.get(solution_id)
    }

    /// `GetRequiredAssets(use_case)`: the assets of the solution of a use case,
    /// or `None` if the use case is not in the manifest.
    pub fn get_required_assets(&self, use_case: &str) -> Option<&HashSet<String>> {
        let use_case_config = self.device_category_config.use_cases.get(use_case)?;
        self.get_required_assets_for_solution(&use_case_config.solution_recipe_id)
    }

    /// `GetRequiredAssets(use_cases)`: the assets of all the use cases.
    /// A use case that is not in the manifest is ignored.
    pub fn get_required_assets_for_use_cases(&self, use_cases: &[String]) -> HashSet<String> {
        let mut assets = HashSet::new();
        for use_case in use_cases {
            if let Some(required) = self.get_required_assets(use_case) {
                assets.extend(required.iter().cloned());
            }
        }
        assets
    }

    /// `GetDeviceCategoryConfig`.
    pub fn get_device_category_config(&self) -> &pb::DeviceCategoryConfig {
        &self.device_category_config
    }

    /// `GetRecipes`.
    pub fn get_recipes(&self) -> &pb::Recipes {
        &self.recipes
    }

    /// `GetAssets`.
    pub fn get_assets(&self) -> &pb::Assets {
        &self.assets
    }

    /// `GetDirectory`.
    pub fn get_directory(&self) -> &Path {
        &self.directory
    }

    /// `GetPromptTemplateOverride`: the override of the base model that matches
    /// the running Chrome version, or `None`.
    pub fn get_prompt_template_override(
        &self,
        base_model_id: &str,
    ) -> Option<&pb::PromptTemplateOverride> {
        let base_model = self.recipes.base_models.get(base_model_id)?;
        base_model.prompt_template_overrides.first()
    }
}

/// The public key and id maps, computed from the assets.
fn compute_asset_id_by_public_key(assets: &pb::Assets) -> HashMap<String, String> {
    let mut asset_id_by_public_key = HashMap::new();
    for (id, component) in &assets.on_demand_components {
        asset_id_by_public_key.insert(component.public_key.clone(), id.clone());
    }
    asset_id_by_public_key
}

/// `SelectDeviceCategoryConfig`.
fn select_device_category_config(
    manifest: &pb::Manifest,
    device_category: DeviceCategory,
) -> pb::DeviceCategoryConfig {
    manifest
        .category_configs
        .get(&device_category.to_string())
        .cloned()
        .unwrap_or_default()
}

/// `CheckUniqueIdentifiers`: no two assets, and no two model recipes, share an id.
fn check_unique_identifiers(manifest: &pb::Manifest) -> Option<ParseError> {
    let assets = manifest.assets();
    let recipes = manifest.recipes();
    let mut asset_identifiers: HashSet<&str> = HashSet::new();
    asset_identifiers.insert(K_MANIFEST_ASSET_NAME);
    for id in assets.on_demand_components.keys() {
        if !asset_identifiers.insert(id) {
            return Some(ParseError::DuplicateIdentifier);
        }
    }
    let mut model_identifiers: HashSet<&str> = HashSet::new();
    for id in recipes.adaptations.keys() {
        if !model_identifiers.insert(id) {
            return Some(ParseError::DuplicateIdentifier);
        }
    }
    for id in recipes.postprocessed_models.keys() {
        if !model_identifiers.insert(id) {
            return Some(ParseError::DuplicateIdentifier);
        }
    }
    for id in recipes.base_models.keys() {
        if !model_identifiers.insert(id) {
            return Some(ParseError::DuplicateIdentifier);
        }
    }
    None
}

/// `ValidateReferences`: every reference names a recipe or asset that exists.
fn validate_references(manifest: &pb::Manifest) -> Option<ParseError> {
    let recipes = manifest.recipes();
    let on_demand_components = &manifest.assets().on_demand_components;
    for solution in recipes.solutions.values() {
        let model_id = solution.model_recipe_id.as_str();
        if !recipes.adaptations.contains_key(model_id)
            && !recipes.postprocessed_models.contains_key(model_id)
            && !recipes.base_models.contains_key(model_id)
        {
            return Some(ParseError::MissingIdentifier);
        }
        if solution.config_file().asset_id != K_MANIFEST_ASSET_NAME {
            return Some(ParseError::MissingIdentifier);
        }
    }
    for adaptation in recipes.adaptations.values() {
        if !recipes
            .base_models
            .contains_key(&adaptation.base_model_recipe_id)
        {
            return Some(ParseError::MissingIdentifier);
        }
        if !on_demand_components.contains_key(&adaptation.weights_file().asset_id) {
            return Some(ParseError::MissingIdentifier);
        }
    }
    for postprocessed_model in recipes.postprocessed_models.values() {
        if !recipes
            .base_models
            .contains_key(&postprocessed_model.base_model_recipe_id)
        {
            return Some(ParseError::MissingIdentifier);
        }
        if !recipes
            .base_models
            .contains_key(&postprocessed_model.postprocessor_model_recipe_id)
        {
            return Some(ParseError::MissingIdentifier);
        }
    }
    for base_model in recipes.base_models.values() {
        if !on_demand_components.contains_key(&base_model.weights_file().asset_id) {
            return Some(ParseError::MissingIdentifier);
        }
    }
    for config in manifest.category_configs.values() {
        for use_case_config in config.use_cases.values() {
            if !recipes
                .solutions
                .contains_key(&use_case_config.solution_recipe_id)
            {
                return Some(ParseError::MissingIdentifier);
            }
        }
    }
    None
}

/// `RecordPromptTemplateOverrideSkipReason`.
fn record_prompt_template_override_skip_reason(
    histograms: &Histograms,
    reason: PromptTemplateOverrideSkipReason,
) {
    histograms.record(
        PROMPT_TEMPLATE_OVERRIDE_SKIP_REASON_HISTOGRAM,
        i64::from(reason as i32),
    );
}

/// `IsValidRelativePath`: a relative path that is ASCII, has no `\` or `:`,
/// and does not go to a parent directory.
fn is_valid_relative_path(relative_path: &str) -> bool {
    if relative_path.is_empty()
        || !relative_path.is_ascii()
        || relative_path.starts_with('/')
        || relative_path.contains('\0')
        || relative_path.contains(['\\', ':'])
    {
        return false;
    }
    !relative_path.split('/').any(|component| component == "..")
}

/// `StripWildcardSuffix`.
fn strip_wildcard_suffix(wildcard_string: &str) -> &str {
    wildcard_string
        .strip_suffix(".*")
        .unwrap_or(wildcard_string)
}

/// `ResolvePromptTemplateOverrides`. Each base model keeps only the first
/// override that is valid and matches `chrome_version`. The skipped entries are
/// recorded in `histograms`.
fn resolve_prompt_template_overrides(
    recipes: &mut pb::Recipes,
    chrome_version: &Version,
    histograms: &Histograms,
) {
    // CHECK(chrome_version.IsValid()).
    assert!(chrome_version.is_valid());
    for base_model in recipes.base_models.values_mut() {
        if base_model.prompt_template_overrides.is_empty() {
            continue;
        }
        let mut selected: Option<pb::PromptTemplateOverride> = None;
        for entry in &base_model.prompt_template_overrides {
            if entry.template_id.is_empty() {
                record_prompt_template_override_skip_reason(
                    histograms,
                    PromptTemplateOverrideSkipReason::EmptyTemplateId,
                );
                continue;
            }
            if entry.file().asset_id != K_MANIFEST_ASSET_NAME {
                record_prompt_template_override_skip_reason(
                    histograms,
                    PromptTemplateOverrideSkipReason::UnsupportedAssetId,
                );
                continue;
            }
            if !is_valid_relative_path(&entry.file().relative_path) {
                record_prompt_template_override_skip_reason(
                    histograms,
                    PromptTemplateOverrideSkipReason::InvalidRelativePath,
                );
                continue;
            }
            let min_version = entry.min_chrome_version.as_str();
            let max_version = entry.max_chrome_version.as_str();
            if min_version.is_empty() {
                record_prompt_template_override_skip_reason(
                    histograms,
                    PromptTemplateOverrideSkipReason::MissingMinVersion,
                );
                continue;
            }
            if !is_valid_wildcard_string(min_version)
                || (!max_version.is_empty() && !is_valid_wildcard_string(max_version))
            {
                record_prompt_template_override_skip_reason(
                    histograms,
                    PromptTemplateOverrideSkipReason::MalformedBounds,
                );
                continue;
            }
            if !max_version.is_empty() {
                let min_lower = Version::parse(strip_wildcard_suffix(min_version));
                if compare_to_wildcard_string(&min_lower, max_version) > 0 {
                    record_prompt_template_override_skip_reason(
                        histograms,
                        PromptTemplateOverrideSkipReason::InvertedBounds,
                    );
                    continue;
                }
            }
            if selected.is_none()
                && compare_to_wildcard_string(chrome_version, min_version) >= 0
                && (max_version.is_empty()
                    || compare_to_wildcard_string(chrome_version, max_version) <= 0)
            {
                selected = Some(entry.clone());
            }
        }
        base_model.prompt_template_overrides.clear();
        if let Some(selected) = selected {
            base_model.prompt_template_overrides.push(selected);
        }
    }
}

/// `DisablePostprocessedModels`: a solution that uses a postprocessed model uses
/// its base model instead, and the postprocessed models are removed.
fn disable_postprocessed_models(recipes: &mut pb::Recipes) {
    for solution in recipes.solutions.values_mut() {
        if let Some(postprocessed) = recipes.postprocessed_models.get(&solution.model_recipe_id) {
            solution.model_recipe_id = postprocessed.base_model_recipe_id.clone();
        }
    }
    recipes.postprocessed_models.clear();
}

/// `ApplyQuarantineOverrides`: the solutions named by the quarantine feature
/// get the quarantined serving policy.
fn apply_quarantine_overrides(recipes: &mut pb::Recipes, features: &FeatureList) {
    if !features.is_enabled(&ON_DEVICE_MODEL_QUARANTINE) {
        return;
    }
    let ids = ON_DEVICE_MODEL_QUARANTINE_SOLUTION_RECIPE_IDS.get_string(features);
    // `TRIM_WHITESPACE` trims the ASCII whitespace of `base`, not the Unicode
    // whitespace that `str::trim` removes.
    let is_ascii_space = |c: char| matches!(c, '\t' | '\x0b' | '\x0c' | ' ' | '\n' | '\r');
    for id in ids
        .split(',')
        .map(|id| id.trim_matches(is_ascii_space))
        .filter(|id| !id.is_empty())
    {
        if let Some(solution) = recipes.solutions.get_mut(id) {
            solution.serving_policy = pb::SolutionRecipe_ServingPolicy::SERVING_POLICY_QUARANTINED;
        }
    }
}

/// `References`: the recipes and assets that the device category needs.
#[derive(Default)]
struct References {
    solutions: HashSet<String>,
    adaptations: HashSet<String>,
    postprocessed_models: HashSet<String>,
    base_models: HashSet<String>,
    assets: HashSet<String>,
}

impl References {
    fn add_all_use_cases(&mut self, config: &pb::DeviceCategoryConfig) {
        for use_case_config in config.use_cases.values() {
            self.solutions
                .insert(use_case_config.solution_recipe_id.clone());
        }
    }

    /// `AddDependencies`. A missing recipe is skipped: `ValidateReferences` has
    /// already checked that every reference exists.
    fn add_dependencies(&mut self, recipes: &pb::Recipes) {
        for id in &self.solutions {
            let Some(solution) = recipes.solutions.get(id) else {
                continue;
            };
            let model_id = solution.model_recipe_id.as_str();
            if recipes.adaptations.contains_key(model_id) {
                self.adaptations.insert(model_id.to_owned());
            } else if recipes.postprocessed_models.contains_key(model_id) {
                self.postprocessed_models.insert(model_id.to_owned());
            } else {
                self.base_models.insert(model_id.to_owned());
            }
            self.assets.insert(solution.config_file().asset_id.clone());
        }
        for id in &self.adaptations {
            let Some(adaptation) = recipes.adaptations.get(id) else {
                continue;
            };
            self.base_models
                .insert(adaptation.base_model_recipe_id.clone());
            self.assets
                .insert(adaptation.weights_file().asset_id.clone());
        }
        for id in &self.postprocessed_models {
            let Some(postprocessed) = recipes.postprocessed_models.get(id) else {
                continue;
            };
            self.base_models
                .insert(postprocessed.base_model_recipe_id.clone());
            self.base_models
                .insert(postprocessed.postprocessor_model_recipe_id.clone());
        }
        for id in &self.base_models {
            let Some(base_model) = recipes.base_models.get(id) else {
                continue;
            };
            self.assets
                .insert(base_model.weights_file().asset_id.clone());
        }
    }

    /// `CopyReferencedRecipes`.
    fn copy_referenced_recipes(&self, original: &pb::Recipes) -> pb::Recipes {
        let mut referenced = pb::Recipes::default();
        for id in &self.solutions {
            if let Some(value) = original.solutions.get(id) {
                referenced.solutions.insert(id.clone(), value.clone());
            }
        }
        for id in &self.adaptations {
            if let Some(value) = original.adaptations.get(id) {
                referenced.adaptations.insert(id.clone(), value.clone());
            }
        }
        for id in &self.postprocessed_models {
            if let Some(value) = original.postprocessed_models.get(id) {
                referenced
                    .postprocessed_models
                    .insert(id.clone(), value.clone());
            }
        }
        for id in &self.base_models {
            if let Some(value) = original.base_models.get(id) {
                referenced.base_models.insert(id.clone(), value.clone());
            }
        }
        referenced
    }

    /// `CopyReferencedAssets`. The manifest asset is not copied.
    fn copy_referenced_assets(&self, original: &pb::Assets) -> pb::Assets {
        let mut referenced = pb::Assets::default();
        for id in &self.assets {
            if id == K_MANIFEST_ASSET_NAME {
                continue;
            }
            if let Some(component) = original.on_demand_components.get(id) {
                referenced
                    .on_demand_components
                    .insert(id.clone(), component.clone());
            }
        }
        referenced
    }
}

/// `ValidateUniqueComponent`: no two components share a public key.
fn validate_unique_component(assets: &pb::Assets) -> Option<ParseError> {
    let mut public_keys: HashSet<&str> = HashSet::new();
    for component in assets.on_demand_components.values() {
        if !public_keys.insert(&component.public_key) {
            return Some(ParseError::ConflictingComponent);
        }
    }
    None
}

/// `ComputeRequiredAssetsBySolution`: for each solution, the assets it needs.
fn compute_required_assets_by_solution(recipes: &pb::Recipes) -> HashMap<String, HashSet<String>> {
    let mut result = HashMap::new();
    for solution_id in recipes.solutions.keys() {
        let mut references = References::default();
        references.solutions.insert(solution_id.clone());
        references.add_dependencies(recipes);
        result.insert(solution_id.clone(), references.assets);
    }
    result
}

/// `ConvertProtoToBaseModel`.
fn convert_proto_to_base_model(model_id: pb::ModelId) -> OnDeviceBaseModel {
    match model_id {
        pb::ModelId::MODEL_ID_V3_NANO_CPU => OnDeviceBaseModel::V3NanoCpu,
        pb::ModelId::MODEL_ID_V3_NANO_GPU => OnDeviceBaseModel::V3NanoGpu,
        pb::ModelId::MODEL_ID_GEMMA_4 => OnDeviceBaseModel::Gemma4,
        pb::ModelId::MODEL_ID_GEMMA_4_4B => OnDeviceBaseModel::Gemma4_4B,
        pb::ModelId::MODEL_ID_GEMMA_4_12B => OnDeviceBaseModel::Gemma4_12B,
        pb::ModelId::MODEL_ID_CLASSIFIER => OnDeviceBaseModel::Classifier,
        pb::ModelId::MODEL_ID_LANGUAGE_DETECTION => OnDeviceBaseModel::LanguageDetection,
        pb::ModelId::MODEL_ID_PROOFREADER_SMALL_EXPERT => OnDeviceBaseModel::ProofreaderSmallExpert,
        pb::ModelId::MODEL_ID_SPEECH_RECOGNITION_SMALL_EXPERT => {
            OnDeviceBaseModel::SpeechRecognitionSmallExpert
        }
        pb::ModelId::MODEL_ID_SPEECH_RECOGNITION_POLISHER => {
            OnDeviceBaseModel::SpeechRecognitionPolisher
        }
        pb::ModelId::MODEL_ID_SUMMARIZER_SMALL_EXPERT => OnDeviceBaseModel::SummarizerSmallExpert,
        pb::ModelId::MODEL_ID_LAYA_EN_WINT8 => OnDeviceBaseModel::LayaEnWint8,
        pb::ModelId::MODEL_ID_LAYA_ML_WINT8 => OnDeviceBaseModel::LayaMlWint8,
        _ => OnDeviceBaseModel::Unknown,
    }
}

/// `ConvertProtoToModelCategory`. An unspecified or unknown category is `None`.
fn convert_proto_to_model_category(
    proto_category: pb::ModelCategory,
) -> Option<OnDeviceModelCategory> {
    match proto_category {
        pb::ModelCategory::MODEL_CATEGORY_GENERAL_PURPOSE => {
            Some(OnDeviceModelCategory::GeneralPurpose)
        }
        pb::ModelCategory::MODEL_CATEGORY_PROOFREADING => Some(OnDeviceModelCategory::Proofreading),
        pb::ModelCategory::MODEL_CATEGORY_SUMMARIZING => Some(OnDeviceModelCategory::Summarizing),
        pb::ModelCategory::MODEL_CATEGORY_SPEECH_RECOGNITION => {
            Some(OnDeviceModelCategory::LiveTranscription)
        }
        _ => None,
    }
}

/// `GetLegacyModelCategory`: the category that a base model had before the
/// categories were in the manifest.
fn get_legacy_model_category(base_model: OnDeviceBaseModel) -> Option<pb::ModelCategory> {
    match base_model {
        OnDeviceBaseModel::Gemma4 | OnDeviceBaseModel::V3NanoGpu | OnDeviceBaseModel::V3NanoCpu => {
            Some(pb::ModelCategory::MODEL_CATEGORY_GENERAL_PURPOSE)
        }
        OnDeviceBaseModel::ProofreaderSmallExpert => {
            Some(pb::ModelCategory::MODEL_CATEGORY_PROOFREADING)
        }
        OnDeviceBaseModel::SummarizerSmallExpert => {
            Some(pb::ModelCategory::MODEL_CATEGORY_SUMMARIZING)
        }
        OnDeviceBaseModel::SpeechRecognitionSmallExpert => {
            Some(pb::ModelCategory::MODEL_CATEGORY_SPEECH_RECOGNITION)
        }
        OnDeviceBaseModel::Unknown
        | OnDeviceBaseModel::Gemma4_4B
        | OnDeviceBaseModel::Gemma4_12B
        | OnDeviceBaseModel::Classifier
        | OnDeviceBaseModel::LanguageDetection
        | OnDeviceBaseModel::SpeechRecognitionPolisher
        | OnDeviceBaseModel::LayaEnWint8
        | OnDeviceBaseModel::LayaMlWint8 => None,
    }
}

/// `GetLegacyModelDisplayName`: the name of a base model before the display
/// names were in the manifest. Empty for a model with no legacy name.
fn get_legacy_model_display_name(base_model: OnDeviceBaseModel) -> &'static str {
    match base_model {
        OnDeviceBaseModel::Gemma4 => "Gemma 4",
        OnDeviceBaseModel::V3NanoGpu | OnDeviceBaseModel::V3NanoCpu => "Gemini Nano",
        OnDeviceBaseModel::ProofreaderSmallExpert | OnDeviceBaseModel::SummarizerSmallExpert => {
            "Gemma 197M"
        }
        OnDeviceBaseModel::SpeechRecognitionSmallExpert => "Gemma 500M",
        OnDeviceBaseModel::Unknown
        | OnDeviceBaseModel::Gemma4_4B
        | OnDeviceBaseModel::Gemma4_12B
        | OnDeviceBaseModel::Classifier
        | OnDeviceBaseModel::LanguageDetection
        | OnDeviceBaseModel::SpeechRecognitionPolisher
        | OnDeviceBaseModel::LayaEnWint8
        | OnDeviceBaseModel::LayaMlWint8 => "",
    }
}

/// `ValidateUiMetadata`: a component with a category has a display name.
fn validate_ui_metadata(assets: &pb::Assets) -> Option<ParseError> {
    for component in assets.on_demand_components.values() {
        let ui_metadata = component.ui_metadata();
        if ui_metadata.category != pb::ModelCategory::MODEL_CATEGORY_UNSPECIFIED
            && ui_metadata.display_name.is_empty()
        {
            return Some(ParseError::InvalidUiMetadata);
        }
    }
    None
}

/// `ValidateTargetVersions`: every target version is a valid version, written in
/// its canonical form, that is not all zeros.
fn validate_target_versions(assets: &pb::Assets) -> Option<ParseError> {
    for component in assets.on_demand_components.values() {
        let version = Version::parse(&component.target_version);
        if !version.is_valid()
            || version.get_string() != component.target_version
            || version.components().iter().all(|&c| c == 0)
        {
            return Some(ParseError::InvalidTargetVersion);
        }
    }
    None
}

/// `PatchLegacyUiMetadata`: a component with no model id and no UI metadata gets
/// the metadata of its legacy base model.
fn patch_legacy_ui_metadata(assets: &mut pb::Assets) {
    for (asset_id, component) in assets.on_demand_components.iter_mut() {
        if component.model_id != pb::ModelId::MODEL_ID_UNSPECIFIED
            || component.ui_metadata().category != pb::ModelCategory::MODEL_CATEGORY_UNSPECIFIED
            || !component.ui_metadata().display_name.is_empty()
        {
            continue;
        }
        let base_model = convert_component_key_to_enum(asset_id.as_bytes());
        let Some(category) = get_legacy_model_category(base_model) else {
            continue;
        };
        let ui_metadata = component.ui_metadata.get_or_insert_with(Default::default);
        ui_metadata.category = category;
        ui_metadata.display_name = get_legacy_model_display_name(base_model).to_owned();
    }
}

/// `Manifest::CreateInternal`.
fn create_internal(
    directory: &Path,
    mut manifest: pb::Manifest,
    device_category: DeviceCategory,
    chrome_version: &Version,
    features: &FeatureList,
    histograms: &Histograms,
) -> Result<Manifest, ParseError> {
    if let Some(error) = check_unique_identifiers(&manifest) {
        return Err(error);
    }
    if let Some(error) = validate_references(&manifest) {
        return Err(error);
    }
    if let Some(error) = validate_ui_metadata(manifest.assets()) {
        return Err(error);
    }
    if let Some(error) = validate_target_versions(manifest.assets()) {
        return Err(error);
    }
    if !features.is_enabled(&ON_DEVICE_WEB_SPEECH_POLISHER_MODEL) {
        disable_postprocessed_models(manifest.recipes.get_or_insert_with(Default::default));
    }
    let device_category_config = select_device_category_config(&manifest, device_category);
    let mut references = References::default();
    references.add_all_use_cases(&device_category_config);
    references.add_dependencies(manifest.recipes());
    let mut recipes = references.copy_referenced_recipes(manifest.recipes());
    apply_quarantine_overrides(&mut recipes, features);
    resolve_prompt_template_overrides(&mut recipes, chrome_version, histograms);
    let mut assets = references.copy_referenced_assets(manifest.assets());
    if let Some(error) = validate_unique_component(&assets) {
        return Err(error);
    }
    patch_legacy_ui_metadata(&mut assets);
    Ok(Manifest::from_parts(
        directory.to_path_buf(),
        device_category_config,
        recipes,
        assets,
    ))
}

/// `ReadManifestFile`. Any read error is `FileNotFound`, as in C++.
fn read_manifest_file(
    directory: &Path,
    device_category: DeviceCategory,
    chrome_version: &Version,
    features: &FeatureList,
    histograms: &Histograms,
) -> Result<Manifest, ParseError> {
    let bytes = std::fs::read(directory.join(K_MANIFEST_FILE_NAME))
        .map_err(|_| ParseError::FileNotFound)?;
    let manifest = pb::Manifest::decode(&bytes).map_err(|_| ParseError::ProtoParseError)?;
    create_internal(
        directory,
        manifest,
        device_category,
        chrome_version,
        features,
        histograms,
    )
}

/// `GetBaseModelForComponent`: the model id of the component, or the model that
/// its asset id names.
pub fn get_base_model_for_component(
    asset_id: &str,
    component: &pb::OnDemandComponent,
) -> OnDeviceBaseModel {
    if component.model_id != pb::ModelId::MODEL_ID_UNSPECIFIED {
        return convert_proto_to_base_model(component.model_id);
    }
    convert_component_key_to_enum(asset_id.as_bytes())
}

/// `GetManifestUiMetadata`. `None` when the category is unknown or the display
/// name is empty.
pub fn get_manifest_ui_metadata(component: &pb::OnDemandComponent) -> Option<ManifestUiMetadata> {
    let ui_metadata = component.ui_metadata();
    let category = convert_proto_to_model_category(ui_metadata.category)?;
    if ui_metadata.display_name.is_empty() {
        return None;
    }
    Some(ManifestUiMetadata {
        category,
        display_name: ui_metadata.display_name.clone(),
    })
}

#[cfg(test)]
mod tests;
