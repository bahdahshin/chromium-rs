// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/model_execution/configs/manifest_builder.h`
//! and `manifest_builder.cc`.
//!
//! Helpers that build the protocol buffers of an on-device model manifest, and
//! [`ManifestBuilder`], which collects them into a `Manifest`.
//!
//! Differences from the C++:
//! - The C++ overloads of `Add` and `OnDemandComponent` are separate methods
//!   and functions with the names of what they add.
//! - Optional arguments with defaults are separate functions, or take the
//!   C++ default value explicitly.
//! - The C++ `DeviceCategory` is [`DeviceCategory`] from `components-optimization-guide-s4`,
//!   and `base::ToString` of it is its `Display`.

use components_optimization_guide_s4::manifest::{DeviceCategory, K_MANIFEST_ASSET_NAME};

use chromium_proto::components::optimization_guide::proto::common_types::Any;
use chromium_proto::components::optimization_guide::proto::manifest::{
    AdaptationRecipe, Assets, BaseModelRecipe, BaseModelRecipe_BackendType,
    BaseModelRecipe_ModelInterface, BaseModelRecipe_PerformanceHint, DeviceCategoryConfig,
    FileReference, Manifest as ProtoManifest, ModelCategory, ModelId, ModelUiMetadata,
    OnDemandComponent, PostprocessedModelRecipe, PromptTemplateOverride, Recipes, SolutionRecipe,
    SolutionRecipe_ServingPolicy, ValidationTask,
};

/// The use case of the language model.
pub const K_LANGUAGE_MODEL_USE_CASE: &str = "language_model";
/// The use case of the proofreader.
pub const K_PROOFREADER_USE_CASE: &str = "proofreader";
/// The use case of the summarizer.
pub const K_SUMMARIZER_USE_CASE: &str = "summarizer";
/// The use case of the writer.
pub const K_WRITER_USE_CASE: &str = "writer";

/// `ModelUiMetadata(category, display_name)`.
pub fn model_ui_metadata(category: ModelCategory, display_name: &str) -> ModelUiMetadata {
    ModelUiMetadata {
        category,
        display_name: display_name.to_string(),
        ..Default::default()
    }
}

/// `OnDemandComponent(public_key, target_version)`.
pub fn on_demand_component(public_key: &str, target_version: &str) -> OnDemandComponent {
    OnDemandComponent {
        public_key: public_key.to_string(),
        target_version: target_version.to_string(),
        ..Default::default()
    }
}

/// `OnDemandComponent(public_key, target_version, model_id, ui_metadata)`.
pub fn on_demand_component_with_model(
    public_key: &str,
    target_version: &str,
    model_id: ModelId,
    ui_metadata: Option<ModelUiMetadata>,
) -> OnDemandComponent {
    let mut component = on_demand_component(public_key, target_version);
    component.model_id = model_id;
    if let Some(metadata) = ui_metadata {
        component.ui_metadata = Some(metadata);
    }
    component
}

/// `FileReference(asset_id, relative_path)`.
pub fn file_reference(asset_id: &str, relative_path: &str) -> FileReference {
    FileReference {
        asset_id: asset_id.to_string(),
        relative_path: relative_path.to_string(),
        ..Default::default()
    }
}

/// `ManifestFileReference(relative_path)`: a file of the manifest asset.
pub fn manifest_file_reference(relative_path: &str) -> FileReference {
    file_reference(K_MANIFEST_ASSET_NAME, relative_path)
}

/// `PromptTemplateOverride(file, template_id, min_chrome_version,
/// max_chrome_version)`. An empty `max_chrome_version` is not set, as in C++.
pub fn prompt_template_override(
    file: FileReference,
    template_id: &str,
    min_chrome_version: &str,
    max_chrome_version: &str,
) -> PromptTemplateOverride {
    let mut prompt_template_override = PromptTemplateOverride {
        file: Some(file),
        template_id: template_id.to_string(),
        min_chrome_version: min_chrome_version.to_string(),
        ..Default::default()
    };
    if !max_chrome_version.is_empty() {
        prompt_template_override.max_chrome_version = max_chrome_version.to_string();
    }
    prompt_template_override
}

/// `BaseModelRecipeArgs`: the arguments of [`base_model_recipe`]. The C++
/// defaults of the two lists are empty lists.
#[derive(Clone, Debug, PartialEq)]
pub struct BaseModelRecipeArgs {
    /// The backend type.
    pub backend_type: BaseModelRecipe_BackendType,
    /// The performance hint.
    pub performance_hint: BaseModelRecipe_PerformanceHint,
    /// The adaptation ranks that the model supports.
    pub supported_ranks: Vec<i32>,
    /// The maximum number of tokens.
    pub max_tokens: i32,
    /// The interfaces of the model.
    pub model_interfaces: Vec<BaseModelRecipe_ModelInterface>,
    /// The prompt template overrides.
    pub prompt_template_overrides: Vec<PromptTemplateOverride>,
}

impl BaseModelRecipeArgs {
    /// The constructor with the two lists empty.
    pub fn new(
        backend_type: BaseModelRecipe_BackendType,
        performance_hint: BaseModelRecipe_PerformanceHint,
        supported_ranks: Vec<i32>,
        max_tokens: i32,
    ) -> Self {
        Self {
            backend_type,
            performance_hint,
            supported_ranks,
            max_tokens,
            model_interfaces: Vec::new(),
            prompt_template_overrides: Vec::new(),
        }
    }
}

/// `BaseModelRecipe(weights_file, args)`.
pub fn base_model_recipe(
    weights_file: FileReference,
    args: BaseModelRecipeArgs,
) -> BaseModelRecipe {
    BaseModelRecipe {
        weights_file: Some(weights_file),
        backend_type: args.backend_type,
        performance_hint: args.performance_hint,
        supported_adaptation_ranks: args.supported_ranks,
        max_tokens: args.max_tokens,
        model_interfaces: args.model_interfaces,
        prompt_template_overrides: args.prompt_template_overrides,
        ..Default::default()
    }
}

/// `AdaptationRecipe(base_model_id, weights_file)`.
pub fn adaptation_recipe(base_model_id: &str, weights_file: FileReference) -> AdaptationRecipe {
    AdaptationRecipe {
        base_model_recipe_id: base_model_id.to_string(),
        weights_file: Some(weights_file),
        ..Default::default()
    }
}

/// `PostprocessedModelRecipe(base_model_id, postprocessor_model_id)`.
pub fn postprocessed_model_recipe(
    base_model_id: &str,
    postprocessor_model_id: &str,
) -> PostprocessedModelRecipe {
    PostprocessedModelRecipe {
        base_model_recipe_id: base_model_id.to_string(),
        postprocessor_model_recipe_id: postprocessor_model_id.to_string(),
        ..Default::default()
    }
}

/// `SolutionRecipe(model_recipe_id, config_file)`: the serving policy is not
/// specified.
pub fn solution_recipe(model_recipe_id: &str, config_file: FileReference) -> SolutionRecipe {
    solution_recipe_with_policy(
        model_recipe_id,
        config_file,
        SolutionRecipe_ServingPolicy::SERVING_POLICY_UNSPECIFIED,
    )
}

/// `SolutionRecipe(model_recipe_id, config_file, serving_policy)`. The policy
/// is set only if it is not unspecified, as in C++.
pub fn solution_recipe_with_policy(
    model_recipe_id: &str,
    config_file: FileReference,
    serving_policy: SolutionRecipe_ServingPolicy,
) -> SolutionRecipe {
    SolutionRecipe {
        model_recipe_id: model_recipe_id.to_string(),
        config_file: Some(config_file),
        serving_policy,
        ..Default::default()
    }
}

/// `DeviceUseCase`: a device category and a use case of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceUseCase {
    /// The device category.
    pub device: DeviceCategory,
    /// The use case, such as [`K_SUMMARIZER_USE_CASE`].
    pub use_case: String,
}

/// `ManifestBuilder`: collects the assets, recipes and device configs of a
/// manifest.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ManifestBuilder {
    manifest: ProtoManifest,
}

impl ManifestBuilder {
    /// The constructor of an empty builder.
    pub fn new() -> Self {
        Self::default()
    }

    fn assets_mut(&mut self) -> &mut Assets {
        self.manifest.assets.get_or_insert_with(Default::default)
    }

    fn recipes_mut(&mut self) -> &mut Recipes {
        self.manifest.recipes.get_or_insert_with(Default::default)
    }

    fn category_config_mut(&mut self, device: DeviceCategory) -> &mut DeviceCategoryConfig {
        self.manifest
            .category_configs
            .entry(device.to_string())
            .or_default()
    }

    /// Adds an on-demand component under `name`.
    pub fn add_on_demand_component(
        &mut self,
        name: &str,
        component: OnDemandComponent,
    ) -> &mut Self {
        self.assets_mut()
            .on_demand_components
            .insert(name.to_string(), component);
        self
    }

    /// Adds a base model recipe under `name`.
    pub fn add_base_model_recipe(&mut self, name: &str, recipe: BaseModelRecipe) -> &mut Self {
        self.recipes_mut()
            .base_models
            .insert(name.to_string(), recipe);
        self
    }

    /// Adds an adaptation recipe under `name`.
    pub fn add_adaptation_recipe(&mut self, name: &str, recipe: AdaptationRecipe) -> &mut Self {
        self.recipes_mut()
            .adaptations
            .insert(name.to_string(), recipe);
        self
    }

    /// Adds a postprocessed model recipe under `name`.
    pub fn add_postprocessed_model_recipe(
        &mut self,
        name: &str,
        recipe: PostprocessedModelRecipe,
    ) -> &mut Self {
        self.recipes_mut()
            .postprocessed_models
            .insert(name.to_string(), recipe);
        self
    }

    /// Adds a solution recipe under `name`.
    pub fn add_solution_recipe(&mut self, name: &str, recipe: SolutionRecipe) -> &mut Self {
        self.recipes_mut()
            .solutions
            .insert(name.to_string(), recipe);
        self
    }

    /// Makes the solution `solution_recipe_id` serve a device use case.
    pub fn add_device_use_case(
        &mut self,
        device_use_case: &DeviceUseCase,
        solution_recipe_id: &str,
    ) -> &mut Self {
        self.category_config_mut(device_use_case.device)
            .use_cases
            .entry(device_use_case.use_case.clone())
            .or_default()
            .solution_recipe_id = solution_recipe_id.to_string();
        self
    }

    /// Declares a solution recipe, and the device use cases that it serves.
    pub fn add_solution_recipe_with_use_cases(
        &mut self,
        name: &str,
        recipe: SolutionRecipe,
        device_use_cases: &[DeviceUseCase],
    ) -> &mut Self {
        self.add_solution_recipe(name, recipe);
        for device_use_case in device_use_cases {
            self.add_device_use_case(device_use_case, name);
        }
        self
    }

    /// Declares a device-specific use case with its own solution recipe, named
    /// `<device>_<use case>_solution`.
    pub fn add_device_use_case_solution(
        &mut self,
        use_case: &DeviceUseCase,
        recipe: SolutionRecipe,
    ) -> &mut Self {
        let recipe_id = format!("{}_{}_solution", use_case.device, use_case.use_case);
        self.add_solution_recipe(&recipe_id, recipe);
        self.add_device_use_case(use_case, &recipe_id);
        self
    }

    /// Sets a feature config of the device category.
    pub fn set_feature_config(
        &mut self,
        device: DeviceCategory,
        name: &str,
        config: Any,
    ) -> &mut Self {
        self.category_config_mut(device)
            .feature_configs
            .insert(name.to_string(), config);
        self
    }

    /// Sets the validation task of the device category.
    pub fn set_validation_task(
        &mut self,
        device: DeviceCategory,
        task: ValidationTask,
    ) -> &mut Self {
        self.category_config_mut(device).validations = Some(task);
        self
    }

    /// Returns the manifest built so far.
    pub fn build(&self) -> ProtoManifest {
        self.manifest.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_file_reference_uses_the_manifest_asset() {
        let file = manifest_file_reference("config.binarypb");
        assert_eq!(file.asset_id, K_MANIFEST_ASSET_NAME);
        assert_eq!(file.relative_path, "config.binarypb");
    }

    #[test]
    fn empty_max_chrome_version_is_not_set() {
        let file = file_reference("a", "b");
        let p = prompt_template_override(file, "t", "100", "");
        assert_eq!(p.max_chrome_version, "");
        let p = prompt_template_override(file_reference("a", "b"), "t", "100", "200");
        assert_eq!(p.max_chrome_version, "200");
    }

    #[test]
    fn solution_for_device_use_case_is_named_and_linked() {
        let mut builder = ManifestBuilder::new();
        let use_case = DeviceUseCase {
            device: DeviceCategory::Cpu,
            use_case: K_SUMMARIZER_USE_CASE.to_string(),
        };
        let recipe = solution_recipe("m", file_reference("a", "c"));
        builder.add_device_use_case_solution(&use_case, recipe);
        let manifest = builder.build();
        let config = manifest.category_configs.get("cpu").expect("cpu config");
        let linked = config.use_cases.get("summarizer").expect("use case");
        assert_eq!(linked.solution_recipe_id, "cpu_summarizer_solution");
        assert!(manifest
            .recipes
            .expect("recipes")
            .solutions
            .contains_key("cpu_summarizer_solution"));
    }
}
